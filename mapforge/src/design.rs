//! Motor de diseños 3D procedurales a partir de planes estructurados
//! (generados por IA local/remota o escritos a mano). Cada plan describe un
//! tipo de construcción, proporciones, paleta y rasgos; el motor construye
//! un volumen de bloques MineRust real (no una fachada plana), con tejados,
//! torres, volumen interior, cimientos/plataformas y detalles 3D.

use crate::blocks::{self, AIR, LOG};
use crate::json::Value;
use crate::volume::Volume;

pub const DESIGN_KINDS: &[&str] = &[
    "castle", "tower", "lighthouse", "house", "church", "palace", "temple",
    "pyramid", "windmill", "bridge", "ship", "tree", "statue", "robot",
    "arena", "skyscraper", "spaceship", "fountain", "wall", "greenhouse",
    "observatory", "factory", "barn", "civic",
];

const OAK_LEAVES: u8 = 7;
const WATER: u8 = 21;
const GLOWSTONE: u8 = 104;
const FENCE: u8 = 160;
const IRON_BARS: u8 = 161;
const ROSE: u8 = 158;
const DANDELION: u8 = 159;
const RED_WOOL: u8 = 180;
const WHITE_WOOL: u8 = 20;
const GRAY_WOOL: u8 = 173;
const LIGHT_GRAY_WOOL: u8 = 174;
const YELLOW_WOOL: u8 = 170;
const BLUE_WOOL: u8 = 177;
const GREEN_WOOL: u8 = 179;
const BLACK_WOOL: u8 = 181;
const BROWN_WOOL: u8 = 178;
const CYAN_WOOL: u8 = 175;
const ORANGE_WOOL: u8 = 167;
const PINK_WOOL: u8 = 172;

#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub wall: u8,
    pub wall2: u8,
    pub roof: u8,
    pub accent: u8,
    pub trim: u8,
    pub floor: u8,
    pub glass: u8,
    pub light: u8,
    pub wood: u8,
    pub base: u8,
}

#[derive(Clone, Debug)]
pub struct DesignPlan {
    pub name: String,
    pub kind: String,
    pub style: String,
    pub width: usize,
    pub depth: usize,
    pub height: usize,
    pub seed: u32,
    pub palette: Palette,
    pub features: Vec<String>,
}

/// Minúsculas y sin acentos/diacríticos (para español e inglés).
pub fn fold_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        for l in ch.to_lowercase() {
            let mapped = match l {
                'á' | 'à' | 'ä' | 'â' => 'a',
                'é' | 'è' | 'ë' | 'ê' => 'e',
                'í' | 'ì' | 'ï' | 'î' => 'i',
                'ó' | 'ò' | 'ö' | 'ô' => 'o',
                'ú' | 'ù' | 'ü' | 'û' => 'u',
                'ñ' => 'n',
                'ç' => 'c',
                c => c,
            };
            out.push(mapped);
        }
    }
    out
}

#[inline]
fn inset_y_default(y: i32, pedestal: i32) -> i32 {
    if y <= 0 {
        0
    } else if y >= pedestal {
        1.min(pedestal)
    } else {
        1
    }
}

#[inline]
fn iron_or_fence(trim: u8) -> u8 {
    if trim == 181 || trim == 1 || trim == 174 {
        IRON_BARS
    } else {
        FENCE
    }
}

fn block_contrast(a: u8, b: u8) -> i32 {
    let ca = blocks::block_rgb(a);
    let cb = blocks::block_rgb(b);
    let dr = ca[0] as i32 - cb[0] as i32;
    let dg = ca[1] as i32 - cb[1] as i32;
    let db = ca[2] as i32 - cb[2] as i32;
    dr * dr + dg * dg + db * db
}

#[inline]
fn midx_of(a: i32, b: i32) -> i32 {
    (a + b) / 2
}

pub fn canonical_kind(raw: &str) -> Option<&'static str> {
    let k = fold_text(raw)
        .trim()
        .replace([' ', '-'], "_");
    let k = k.trim_matches('_');
    let kind = match k {
        "castle" | "fort" | "fortress" | "fortaleza" | "castillo" | "alcazar"
        | "citadel" | "ciudadela" | "medieval_castle" => "castle",
        "tower" | "torre" | "watchtower" | "torre_vigia" | "atalaya"
        | "bell_tower" | "campanario" | "torre_magica" => "tower",
        "lighthouse" | "faro" => "lighthouse",
        "house" | "casa" | "cabin" | "cabana" | "cottage" | "villa"
        | "chalet" | "hogar" | "building" | "edificio" | "casa_rural" => "house",
        "church" | "iglesia" | "cathedral" | "catedral" | "chapel"
        | "capilla" | "basilica" | "abtei" | "abadia" => "church",
        "palace" | "palacio" | "mansion" | "mansion_victoriana" => "palace",
        "temple" | "templo" | "santuario" | "shrine" => "temple",
        "pyramid" | "piramide" | "zigurat" | "ziggurat" => "pyramid",
        "windmill" | "molino" | "molino_de_viento" => "windmill",
        "bridge" | "puente" | "viaducto" | "viaduct" => "bridge",
        "ship" | "barco" | "galeon" | "galleon" | "boat" | "velero"
        | "embarcacion" | "pirate_ship" | "barco_pirata" => "ship",
        "tree" | "arbol" | "arbol_gigante" | "giant_tree" | "roble" => "tree",
        "statue" | "estatua" | "monument" | "monumento" | "obelisk"
        | "obelisco" | "escultura" => "statue",
        "robot" | "mecha" | "androide" | "android" | "golem" | "automa" => "robot",
        "arena" | "colosseum" | "coliseo" | "anfiteatro" | "amphitheater"
        | "estadio" | "stadium" => "arena",
        "skyscraper" | "rascacielos" | "torre_moderna" | "office"
        | "oficina" | "hotel" => "skyscraper",
        "spaceship" | "spacecraft" | "nave" | "nave_espacial" | "rocket"
        | "cohete" | "lanzadera" | "satellite" | "satelite" => "spaceship",
        "fountain" | "fuente" | "fuente_publica" => "fountain",
        "wall" | "muralla" | "city_wall" | "defensive_wall" | "muro" => "wall",
        "greenhouse" | "invernadero" | "jardin_botanico" | "conservatory" => "greenhouse",
        "observatory" | "observatorio" | "planetario" => "observatory",
        "factory" | "fabrica" | "planta" | "industrial" | "factory_plant" => "factory",
        "barn" | "granero" | "granja" | "establo" | "silo" => "barn",
        "civic" | "school" | "escuela" | "museum" | "museo" | "library"
        | "biblioteca" | "ayuntamiento" | "city_hall" | "university"
        | "universidad" | "town_hall" | "teatro" | "theater" | "capitol"
        | "capitolio" => "civic",
        _ => return None,
    };
    Some(kind)
}

pub fn default_dims(kind: &str) -> (usize, usize, usize) {
    match kind {
        "castle" => (64, 64, 48),
        "tower" => (18, 18, 56),
        "lighthouse" => (18, 18, 48),
        "house" => (28, 22, 20),
        "church" => (28, 48, 52),
        "palace" => (72, 48, 46),
        "temple" => (48, 36, 30),
        "pyramid" => (64, 64, 42),
        "windmill" => (24, 24, 46),
        "bridge" => (80, 14, 26),
        "ship" => (24, 68, 42),
        "tree" => (32, 32, 40),
        "statue" => (24, 24, 44),
        "robot" => (24, 18, 44),
        "arena" => (112, 84, 40),
        "skyscraper" => (32, 32, 96),
        "spaceship" => (28, 28, 56),
        "fountain" => (24, 24, 16),
        "wall" => (64, 12, 22),
        "greenhouse" => (40, 28, 20),
        "observatory" => (36, 36, 34),
        "factory" => (64, 40, 34),
        "barn" => (32, 24, 24),
        "civic" => (56, 36, 32),
        _ => (28, 22, 20),
    }
}

fn default_palette(kind: &str, style: &str) -> Palette {
    let mut p = match kind {
        "castle" => Palette { wall: 109, wall2: 193, roof: 186, accent: RED_WOOL, trim: 1, floor: 4, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "tower" => Palette { wall: 109, wall2: 194, roof: 186, accent: RED_WOOL, trim: 1, floor: 4, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "lighthouse" => Palette { wall: WHITE_WOOL, wall2: 174, roof: 186, accent: RED_WOOL, trim: 181, floor: 4, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "house" => Palette { wall: 5, wall2: 6, roof: 186, accent: BROWN_WOOL, trim: 6, floor: 5, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "church" => Palette { wall: 109, wall2: 194, roof: 186, accent: YELLOW_WOOL, trim: 182, floor: 182, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "palace" => Palette { wall: 182, wall2: 109, roof: 186, accent: YELLOW_WOOL, trim: 109, floor: 182, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "temple" => Palette { wall: 182, wall2: 1, roof: 182, accent: YELLOW_WOOL, trim: 109, floor: 182, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "pyramid" => Palette { wall: 182, wall2: 8, roof: 182, accent: YELLOW_WOOL, trim: 194, floor: 182, glass: 10, light: GLOWSTONE, wood: 5, base: 8 },
        "windmill" => Palette { wall: WHITE_WOOL, wall2: 6, roof: 186, accent: WHITE_WOOL, trim: 6, floor: 5, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "bridge" => Palette { wall: 109, wall2: 4, roof: 5, accent: RED_WOOL, trim: 109, floor: 5, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "ship" => Palette { wall: 5, wall2: 6, roof: WHITE_WOOL, accent: RED_WOOL, trim: 6, floor: 5, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "tree" => Palette { wall: OAK_LEAVES, wall2: GREEN_WOOL, roof: OAK_LEAVES, accent: ROSE, trim: 6, floor: 3, glass: 10, light: GLOWSTONE, wood: 6, base: 3 },
        "statue" => Palette { wall: 109, wall2: 194, roof: 182, accent: YELLOW_WOOL, trim: 1, floor: 109, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "robot" => Palette { wall: LIGHT_GRAY_WOOL, wall2: GRAY_WOOL, roof: GRAY_WOOL, accent: BLUE_WOOL, trim: BLACK_WOOL, floor: 1, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "arena" => Palette { wall: 182, wall2: 109, roof: 186, accent: RED_WOOL, trim: 1, floor: 8, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "skyscraper" => Palette { wall: LIGHT_GRAY_WOOL, wall2: 109, roof: GRAY_WOOL, accent: BLUE_WOOL, trim: 1, floor: 1, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "spaceship" => Palette { wall: WHITE_WOOL, wall2: LIGHT_GRAY_WOOL, roof: RED_WOOL, accent: YELLOW_WOOL, trim: BLACK_WOOL, floor: 1, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "fountain" => Palette { wall: 109, wall2: 182, roof: 182, accent: CYAN_WOOL, trim: 1, floor: 4, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "wall" => Palette { wall: 109, wall2: 193, roof: 186, accent: RED_WOOL, trim: 1, floor: 4, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "greenhouse" => Palette { wall: 10, wall2: 10, roof: 10, accent: 158, trim: 6, floor: 3, glass: 10, light: GLOWSTONE, wood: 5, base: 186 },
        "observatory" => Palette { wall: WHITE_WOOL, wall2: 109, roof: LIGHT_GRAY_WOOL, accent: BLUE_WOOL, trim: 109, floor: 1, glass: 10, light: GLOWSTONE, wood: 6, base: 4 },
        "factory" => Palette { wall: 186, wall2: 194, roof: GRAY_WOOL, accent: BLACK_WOOL, trim: 1, floor: 4, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "barn" => Palette { wall: RED_WOOL, wall2: 186, roof: GRAY_WOOL, accent: WHITE_WOOL, trim: 6, floor: 5, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        "civic" => Palette { wall: 109, wall2: 182, roof: 186, accent: YELLOW_WOOL, trim: 1, floor: 182, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
        _ => Palette { wall: 109, wall2: 194, roof: 186, accent: RED_WOOL, trim: 1, floor: 4, glass: 10, light: GLOWSTONE, wood: 5, base: 4 },
    };
    let modern = style.contains("modern") || style.contains("futur")
        || style.contains("contempor") || style.contains("minimal");
    if modern && matches!(kind, "house" | "palace" | "civic" | "tower" | "factory") {
        p.wall = LIGHT_GRAY_WOOL;
        p.wall2 = 109;
        p.roof = GRAY_WOOL;
        p.accent = BLUE_WOOL;
        p.trim = 1;
        p.floor = 1;
        p.wood = 6;
        p.base = 4;
    }
    let japanese = style.contains("japon") || style.contains("japan")
        || style.contains("oriental") || style.contains("pagoda");
    if japanese && matches!(kind, "house" | "tower" | "castle" | "temple") {
        p.wall = if kind == "house" { 5 } else { 182 };
        p.wall2 = 6;
        p.roof = 33;
        p.trim = 6;
        p.wood = 5;
    }
    let egyptian = style.contains("egip") || style.contains("egypt")
        || style.contains("faraon") || style.contains("pharaoh");
    if egyptian && matches!(kind, "temple" | "pyramid" | "statue" | "civic") {
        p.wall = 182;
        p.wall2 = 8;
        p.roof = 182;
        p.accent = YELLOW_WOOL;
        p.trim = 182;
        p.floor = 182;
        p.base = 8;
    }
    let gothic = style.contains("gotic") || style.contains("gothic");
    if gothic && matches!(kind, "church" | "palace" | "tower" | "civic") {
        p.wall = if kind == "church" { 109 } else { p.wall };
        p.wall2 = 194;
        p.roof = 109;
        p.trim = 182;
    }
    let ruin = style.contains("ruin") || style.contains("abandon")
        || style.contains("antigu") || style.contains("old") || style.contains("ancient");
    if ruin && !matches!(kind, "greenhouse" | "spaceship" | "lighthouse") {
        if matches!(p.wall, 109 | 182 | 186 | 1 | 4) {
            p.wall2 = 193;
        }
        if p.floor == 5 {
            p.floor = 4;
        }
    }
    let ice = style.contains("hielo") || style.contains("ice") || style.contains("gélid")
        || style.contains("gelid") || style.contains("invernal") || style.contains("winter");
    if ice && matches!(kind, "house" | "tower" | "castle" | "palace" | "civic") {
        p.wall = 141; // Snow Block
        p.wall2 = 190; // Ice
        p.roof = 177; // Blue Wool
        p.trim = 141;
        p.floor = 190;
        p.base = 141;
        p.accent = 180;
    }
    p
}

fn resolve_block_value(v: &Value) -> Option<u8> {
    match v {
        Value::Num(n) => {
            let i = *n as i64;
            if (1..=196).contains(&i) {
                Some(i as u8)
            } else {
                None
            }
        }
        Value::Str(s) => {
            let t = s.trim();
            if let Ok(n) = t.parse::<i64>() {
                if (1..=196).contains(&n) {
                    return Some(n as u8);
                }
            }
            if let Ok(id) = blocks::parse_block(t) {
                if id != AIR {
                    return Some(id);
                }
            }
            // Sinónimos de color/estilo habituales en respuestas de IA.
            let k = fold_text(t);
            let alias = match k.trim() {
                "blanco" | "white" | "marfil" | "ivory" => WHITE_WOOL,
                "negro" | "black" | "carbon" | "charcoal" => BLACK_WOOL,
                "rojo" | "red" | "carmesi" | "crimson" => RED_WOOL,
                "azul" | "blue" | "marino" | "navy" => BLUE_WOOL,
                "amarillo" | "yellow" | "dorado" | "oro" | "gold" | "golden" => YELLOW_WOOL,
                "verde" | "green" | "verde_oscuro" | "dark_green" => GREEN_WOOL,
                "gris" | "gray" | "grey" | "plata" | "silver" => GRAY_WOOL,
                "gris_claro" | "light_gray" | "lightgray" | "acero" | "steel" => LIGHT_GRAY_WOOL,
                "naranja" | "orange" | "cobre" | "copper" | "bronce" | "bronze" => ORANGE_WOOL,
                "marron" | "brown" | "cafe" | "cuero" | "leather" => BROWN_WOOL,
                "morado" | "purple" | "violeta" | "violet" => 176,
                "rosa" | "pink" => PINK_WOOL,
                "cian" | "cyan" | "turquesa" | "aqua" => CYAN_WOOL,
                "madera" | "wood" | "madera_oscura" | "spruce" => 5,
                "tronco" | "log" | "bark" => 6,
                "hojas" | "leaves" | "follaje" | "foliage" => OAK_LEAVES,
                "piedra" | "stone" => 109,
                "ladrillo" | "ladrillos" | "brick" | "bricks" | "teja" | "roof_tiles" => 186,
                "arenisca" | "sandstone" | "desierto" | "sand" | "arena" => 182,
                "obsidiana" | "obsidian" | "oscuro" | "dark" => 33,
                "musgo" | "moss" | "mossy" => 193,
                "agrietado" | "cracked" | "ruina" => 194,
                "nieve" | "snow" => 141,
                _ => return None,
            };
            Some(alias)
        }
        _ => None,
    }
}

impl DesignPlan {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        if v.as_obj().is_none() {
            return Err("el plan debe ser un objeto JSON".into());
        }
        let name_raw = v
            .get_any(&["name", "nombre", "title", "titulo"])
            .and_then(Value::as_str)
            .unwrap_or("Diseño IA");
        let name: String = name_raw
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect::<String>()
            .trim()
            .to_string();
        let name = if name.is_empty() { "Diseño IA".to_string() } else { name };

        let kind_raw = v
            .get_any(&["kind", "tipo", "type", "archetype", "estilo_edificio"])
            .and_then(Value::as_str)
            .ok_or_else(|| "el plan necesita un campo 'kind' (tipo de construcción)".to_string())?;
        let kind = canonical_kind(kind_raw)
            .ok_or_else(|| format!("tipo de diseño no soportado: '{}' (usa uno de: {})", kind_raw, DESIGN_KINDS.join(", ")))?
            .to_string();

        let style = v
            .get_any(&["style", "estilo"])
            .and_then(Value::as_str)
            .map(fold_text)
            .unwrap_or_default();

        let (dw, dd, dh) = default_dims(&kind);
        let mut width = v
            .get_any(&["width", "ancho", "w", "sx"])
            .and_then(Value::as_i64)
            .map(|n| n as usize)
            .unwrap_or(dw);
        let mut depth = v
            .get_any(&["depth", "fondo", "profundidad", "d", "length", "largo", "sz"])
            .and_then(Value::as_i64)
            .map(|n| n as usize)
            .unwrap_or(dd);
        let mut height = v
            .get_any(&["height", "alto", "altura", "h", "sy"])
            .and_then(Value::as_i64)
            .map(|n| n as usize)
            .unwrap_or(dh);
        width = width.clamp(9, 176);
        depth = depth.clamp(9, 176);
        height = height.clamp(12, 116);

        let seed = v
            .get("seed")
            .and_then(Value::as_u32)
            .unwrap_or(1337);

        let mut features: Vec<String> = Vec::new();
        if let Some(arr) = v
            .get_any(&["features", "rasgos", "caracteristicas", "details", "detalles"])
            .and_then(Value::as_arr)
        {
            for item in arr {
                if let Some(s) = item.as_str() {
                    let f = fold_text(s).trim().replace([' ', '-'], "_");
                    if !f.is_empty() && features.len() < 48 {
                        features.push(f);
                    }
                }
            }
        }
        if let Some(s) = v
            .get_any(&["feature", "rasgo", "detail"])
            .and_then(Value::as_str)
        {
            let f = fold_text(s).trim().replace([' ', '-'], "_");
            if !f.is_empty() {
                features.push(f);
            }
        }

        let mut palette = default_palette(&kind, &style);
        if let Some(pobj) = v
            .get_any(&["palette", "paleta", "colors", "colores"])
            .and_then(Value::as_obj)
        {
            for (key, val) in pobj {
                let Some(id) = resolve_block_value(val) else { continue };
                let k = fold_text(key).replace([' ', '-'], "_");
                match k.as_str() {
                    "wall" | "pared" | "muro" | "principal" | "primary" | "main" => palette.wall = id,
                    "wall2" | "secondary" | "pared2" | "alternativa" | "accent_wall" => palette.wall2 = id,
                    "roof" | "tejado" | "techo" => palette.roof = id,
                    "accent" | "acento" | "detalle" | "highlight" => palette.accent = id,
                    "trim" | "moldura" | "marco" | "frame" => palette.trim = id,
                    "floor" | "suelo" | "piso" => palette.floor = id,
                    "glass" | "vidrio" | "cristal" | "window" => palette.glass = id,
                    "light" | "luz" | "luces" | "lampara" | "lamp" => palette.light = id,
                    "wood" | "madera" | "maderas" => palette.wood = id,
                    "base" | "cimiento" | "cimiento_base" => palette.base = id,
                    _ => {}
                }
            }
        }
        // Evitar que el vidrio/acento de IA sea un bloque no construible (agua/lava/aire).
        if !is_buildable(palette.glass) {
            palette.glass = 10;
        }
        if !is_buildable(palette.light) {
            palette.light = GLOWSTONE;
        }
        if !is_buildable(palette.accent) {
            palette.accent = RED_WOOL;
        }
        if !is_buildable(palette.trim) {
            palette.trim = 1;
        }
        if !is_buildable(palette.wall) {
            palette.wall = 109;
        }
        if !is_buildable(palette.wall2) {
            palette.wall2 = palette.wall;
        }
        if !is_buildable(palette.roof) {
            palette.roof = 186;
        }
        if !is_buildable(palette.floor) {
            palette.floor = 4;
        }
        if !is_buildable(palette.wood) {
            palette.wood = 5;
        }
        if !is_buildable(palette.base) {
            palette.base = 4;
        }

        Ok(DesignPlan {
            name,
            kind,
            style,
            width,
            depth,
            height,
            seed,
            palette,
            features,
        })
    }
}

fn is_buildable(id: u8) -> bool {
    if id == AIR {
        return false;
    }
    blocks::info(id).map(|b| b.build).unwrap_or(false)
}

pub fn generate(plan: &DesignPlan) -> Result<Volume, String> {
    let bw = plan.width.clamp(9, 176);
    let bd = plan.depth.clamp(9, 176);
    let bh = plan.height.clamp(12, 116);
    let mut builder = Builder {
        vol: Volume::new(bw, bh, bd),
        pal: plan.palette.clone(),
        seed: plan.seed,
        features: plan.features.clone(),
        style: plan.style.clone(),
    };
    match plan.kind.as_str() {
        "castle" => builder.build_castle(),
        "tower" => builder.build_tower(),
        "lighthouse" => builder.build_lighthouse(),
        "house" => builder.build_house(),
        "church" => builder.build_church(),
        "palace" => builder.build_palace(),
        "temple" => builder.build_temple(),
        "pyramid" => builder.build_pyramid(),
        "windmill" => builder.build_windmill(),
        "bridge" => builder.build_bridge(),
        "ship" => builder.build_ship(),
        "tree" => builder.build_tree(),
        "statue" => builder.build_figure(false),
        "robot" => builder.build_figure(true),
        "arena" => builder.build_arena(),
        "skyscraper" => builder.build_skyscraper(),
        "spaceship" => builder.build_spaceship(),
        "fountain" => builder.build_fountain(),
        "wall" => builder.build_wall(),
        "greenhouse" => builder.build_greenhouse(),
        "observatory" => builder.build_observatory(),
        "factory" => builder.build_factory(),
        "barn" => builder.build_barn(),
        "civic" => builder.build_civic(),
        other => return Err(format!("tipo de diseño no soportado: {}", other)),
    }
    if builder.vol.non_air() == 0 {
        return Err("el generador produjo un volumen vacío".into());
    }
    Ok(builder.vol)
}

struct Builder {
    vol: Volume,
    pal: Palette,
    seed: u32,
    features: Vec<String>,
    style: String,
}

impl Builder {
    #[inline]
    fn sx(&self) -> i32 {
        self.vol.sx as i32
    }
    #[inline]
    fn sy(&self) -> i32 {
        self.vol.sy as i32
    }
    #[inline]
    fn sz(&self) -> i32 {
        self.vol.sz as i32
    }
    #[inline]
    fn cx(&self) -> f32 {
        self.vol.sx as f32 * 0.5
    }
    #[inline]
    fn cz(&self) -> f32 {
        self.vol.sz as f32 * 0.5
    }
    #[inline]
    fn cxi(&self) -> i32 {
        (self.vol.sx / 2) as i32
    }
    #[inline]
    fn czi(&self) -> i32 {
        (self.vol.sz / 2) as i32
    }

    fn has(&self, keys: &[&str]) -> bool {
        let style = fold_text(&self.style);
        for key in keys {
            let k = fold_text(key);
            let negative_key = k.starts_with("sin_") || k.starts_with("no_") || k.starts_with("without_");
            if negative_key {
                if style.contains(&k) || self.features.iter().any(|f| fold_text(f).contains(&k)) {
                    return true;
                }
                continue;
            }
            if style.contains(&k) {
                return true;
            }
            for f in &self.features {
                let ff = fold_text(f);
                if ff.starts_with("sin_") || ff.starts_with("no_") || ff.starts_with("without_") {
                    continue;
                }
                if ff == k || ff.starts_with(&k) {
                    return true;
                }
                if ff
                    .split(['_', ' ', '-'])
                    .any(|w| w == k || w.starts_with(&k))
                {
                    return true;
                }
            }
        }
        false
    }

    fn hash(&self, x: i32, y: i32, z: i32, salt: u32) -> u32 {
        let mut h = (x as u32)
            .wrapping_mul(0x9E37_79B1)
            ^ (y as u32).wrapping_mul(0x85EB_CA77)
            ^ (z as u32).wrapping_mul(0xC2B2_AE3D)
            ^ self.seed.wrapping_mul(0x27D4_EB2D)
            ^ salt;
        h ^= h >> 15;
        h = h.wrapping_mul(0x2C1B_3C6D);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297A_2D39);
        h ^ (h >> 15)
    }

    #[allow(dead_code)]
    fn hashf(&self, x: i32, y: i32, z: i32, salt: u32) -> f32 {
        (self.hash(x, y, z, salt) & 0xffff) as f32 / 65535.0
    }

    #[inline]
    fn set(&mut self, x: i32, y: i32, z: i32, b: u8) {
        if x < 0 || y < 0 || z < 0 || x >= self.sx() || y >= self.sy() || z >= self.sz() {
            return;
        }
        self.vol.set(x as usize, y as usize, z as usize, b);
    }

    #[inline]
    fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if x < 0 || y < 0 || z < 0 || x >= self.sx() || y >= self.sy() || z >= self.sz() {
            return AIR;
        }
        self.vol.get(x as usize, y as usize, z as usize)
    }

    fn fill(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, b: u8) {
        let (xa, xb) = (x0.min(x1), x0.max(x1));
        let (ya, yb) = (y0.min(y1), y0.max(y1));
        let (za, zb) = (z0.min(z1), z0.max(z1));
        for y in ya..=yb {
            for z in za..=zb {
                for x in xa..=xb {
                    self.set(x, y, z, b);
                }
            }
        }
    }

    #[allow(dead_code)]
    fn box_walls(&mut self, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32, b: u8) {
        for y in y0..=y1 {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if x == x0 || x == x1 || z == z0 || z == z1 {
                        self.set(x, y, z, b);
                    }
                }
            }
        }
    }

    fn disc(&mut self, cx: f32, cz: f32, r: f32, y: i32, b: u8) {
        if r <= 0.1 {
            return;
        }
        let x0 = (cx - r).floor() as i32;
        let x1 = (cx + r).ceil() as i32;
        let z0 = (cz - r).floor() as i32;
        let z1 = (cz + r).ceil() as i32;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dz = z as f32 + 0.5 - cz;
                if dx * dx + dz * dz <= r * r + 0.25 {
                    self.set(x, y, z, b);
                }
            }
        }
    }

    #[allow(dead_code)]
    fn cylinder(&mut self, cx: f32, cz: f32, r0: f32, r1: f32, y0: i32, y1: i32, block: u8) {
        if y1 < y0 {
            return;
        }
        let steps = (y1 - y0).max(1) as f32;
        for y in y0..=y1 {
            let t = (y - y0) as f32 / steps;
            let r = r0 + (r1 - r0) * t;
            self.disc(cx, cz, r.max(0.5), y, block);
        }
    }

    fn cone(&mut self, cx: f32, cz: f32, r_base: f32, y_base: i32, height: i32, block: u8) {
        if height <= 0 {
            return;
        }
        for k in 0..=height {
            let y = y_base + k;
            let t = k as f32 / height as f32;
            let r = (r_base * (1.0 - t)).max(0.5);
            self.disc(cx, cz, r, y, block);
        }
    }

    fn dome(
        &mut self,
        cx: f32,
        cz: f32,
        r: f32,
        y_base: i32,
        rim: u8,
        block: u8,
        accent: Option<u8>,
    ) {
        if r <= 0.5 {
            return;
        }
        let ri = r.ceil() as i32;
        let xi = cx.floor() as i32;
        let zi = cz.floor() as i32;
        for dy in 0..=ri {
            for dz in -ri..=ri {
                for dx in -ri..=ri {
                    let px = dx as f32 + (xi as f32 + 0.5 - cx);
                    let pz = dz as f32 + (zi as f32 + 0.5 - cz);
                    let d2 = px * px + pz * pz + (dy as f32) * (dy as f32);
                    if dy == 0 {
                        if px * px + pz * pz <= r * r + 0.4 {
                            self.set(xi + dx, y_base, zi + dz, rim);
                        }
                        continue;
                    }
                    // Cáscara de grosor ~1.4 bloques.
                    let outer = r * r;
                    let inner = (r - 1.6).max(0.0).powi(2);
                    if d2 <= outer + 0.3 && d2 >= inner {
                        let b = accent
                            .filter(|_| dy > ri / 2 && ((dx + dz).rem_euclid(6) == 0))
                            .unwrap_or(block);
                        self.set(xi + dx, y_base + dy, zi + dz, b);
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    fn gable_roof(
        &mut self,
        x0: i32,
        z0: i32,
        x1: i32,
        z1: i32,
        y_eave: i32,
        peak_y: i32,
        block: u8,
        trim: u8,
        ridge_along_z: bool,
    ) {
        let steps = (peak_y - y_eave).max(1);
        if ridge_along_z {
            let mid = (x0 + x1) as f32 * 0.5;
            let half = (x1 - x0) as f32 * 0.5;
            for k in 1..=steps {
                let y = y_eave + k;
                let t = (k - 1) as f32 / steps as f32;
                let hw = (half * (1.0 - t)).max(0.0);
                let xa = (mid - hw).round() as i32;
                let xb = (mid + hw).round() as i32;
                for z in z0..=z1 {
                    for x in xa..=xb {
                        self.set(x, y, z, block);
                    }
                }
            }
            let cx = mid.round() as i32;
            for z in z0..=z1 {
                self.set(cx, peak_y, z, trim);
            }
        } else {
            let mid = (z0 + z1) as f32 * 0.5;
            let half = (z1 - z0) as f32 * 0.5;
            for k in 1..=steps {
                let y = y_eave + k;
                let t = (k - 1) as f32 / steps as f32;
                let hw = (half * (1.0 - t)).max(0.0);
                let za = (mid - hw).round() as i32;
                let zb = (mid + hw).round() as i32;
                for x in x0..=x1 {
                    for z in za..=zb {
                        self.set(x, y, z, block);
                    }
                }
            }
            let cz = mid.round() as i32;
            for x in x0..=x1 {
                self.set(x, peak_y, cz, trim);
            }
        }
    }

    /// Variante de tejado a dos aguas con hastiales rellenos de pared.
    fn gable_roof_with_gables(
        &mut self,
        x0: i32,
        z0: i32,
        x1: i32,
        z1: i32,
        y_eave: i32,
        peak_y: i32,
        roof: u8,
        gable: u8,
        ridge_along_z: bool,
    ) {
        let steps = (peak_y - y_eave).max(1);
        if ridge_along_z {
            let mid = (x0 + x1) as f32 * 0.5;
            let half = (x1 - x0) as f32 * 0.5;
            for k in 1..=steps {
                let y = y_eave + k;
                let t = (k - 1) as f32 / steps as f32;
                let hw = (half * (1.0 - t)).max(0.0);
                let xa = (mid - hw).round() as i32;
                let xb = (mid + hw).round() as i32;
                for z in z0..=z1 {
                    for x in xa..=xb {
                        let b = if z == z0 || z == z1 { gable } else { roof };
                        self.set(x, y, z, b);
                    }
                }
                for z in z0..=z1 {
                    self.set(xa, y, z, roof);
                    self.set(xb, y, z, roof);
                }
            }
            let cx = mid.round() as i32;
            for z in z0..=z1 {
                self.set(cx, peak_y, z, roof);
            }
        } else {
            let mid = (z0 + z1) as f32 * 0.5;
            let half = (z1 - z0) as f32 * 0.5;
            for k in 1..=steps {
                let y = y_eave + k;
                let t = (k - 1) as f32 / steps as f32;
                let hw = (half * (1.0 - t)).max(0.0);
                let za = (mid - hw).round() as i32;
                let zb = (mid + hw).round() as i32;
                for x in x0..=x1 {
                    for z in za..=zb {
                        let b = if x == x0 || x == x1 { gable } else { roof };
                        self.set(x, y, z, b);
                    }
                }
                for x in x0..=x1 {
                    self.set(x, y, za, roof);
                    self.set(x, y, zb, roof);
                }
            }
            let cz = mid.round() as i32;
            for x in x0..=x1 {
                self.set(x, peak_y, cz, roof);
            }
        }
    }

    fn hip_roof(
        &mut self,
        cx: f32,
        cz: f32,
        half_x: f32,
        half_z: f32,
        y_base: i32,
        height: i32,
        block: u8,
        trim: u8,
    ) {
        if height <= 0 {
            return;
        }
        for k in 0..height {
            let y = y_base + k;
            let t = k as f32 / height as f32;
            let hx = (half_x * (1.0 - t * 0.92)).max(0.4);
            let hz = (half_z * (1.0 - t * 0.92)).max(0.4);
            let x0 = (cx - hx).floor() as i32;
            let x1 = (cx + hx).ceil() as i32 - 1;
            let z0 = (cz - hz).floor() as i32;
            let z1 = (cz + hz).ceil() as i32 - 1;
            self.fill(x0, y, z0, x1, y, z1, block);
        }
        let top = y_base + height - 1;
        let tx = cx.floor() as i32;
        let tz = cz.floor() as i32;
        self.set(tx, top, tz, trim);
    }

    fn masonry(&self, x: i32, y: i32, z: i32) -> u8 {
        let base = self.pal.wall;
        let alt = self.pal.wall2;
        if alt != base && matches!(base, 109 | 193 | 194 | 182 | 186 | 1 | 4 | 8 | 141) {
            let r = self.hash(x, y, z, 0xA11CE) % 31;
            let ruin = self.has(&["ruin", "abandon", "antigu", "old", "ancient", "desgast"]);
            if r == 0 || (ruin && r < 5) {
                return alt;
            }
            if !ruin && matches!(base, 109 | 193 | 194) && r == 1 {
                return 194;
            }
        }
        base
    }

    #[allow(dead_code)]
    fn window(&mut self, x: i32, y: i32, z: i32, w: i32, h: i32) {
        let g = self.pal.glass;
        for dy in 0..h {
            for dx in 0..w {
                self.set(x + dx, y + dy, z, g);
            }
        }
    }

    fn flag(&mut self, x: i32, y_base: i32, z: i32, pole_h: i32, cloth: u8) {
        let p = self.pal.trim;
        for k in 0..pole_h {
            self.set(x, y_base + k, z, p);
        }
        let top = y_base + pole_h - 1;
        if top < 0 {
            return;
        }
        for dy in 0..2 {
            for dx in 1..=3 {
                if self.hash(x + dx, top - dy, z, 0xF1A6) % 5 != 0 {
                    self.set(x + dx, top - dy, z, cloth);
                }
            }
        }
        self.set(x, y_base + pole_h, z, self.pal.light);
    }

    fn tree_at(&mut self, x: i32, z: i32, y0: i32, trunk_h: i32, leaf_r: i32, leaf: u8, trunk: u8) {
        if trunk_h < 3 || leaf_r < 1 {
            return;
        }
        for k in 0..trunk_h {
            self.set(x, y0 + k, z, trunk);
            if leaf_r >= 4 && k < trunk_h / 3 {
                if self.get(x + 1, y0 + k, z) == AIR && self.get(x + 1, y0 + k, z) != 0 {
                    self.set(x + 1, y0 + k, z, trunk);
                }
            }
        }
        let cy = y0 + trunk_h;
        for dy in -leaf_r..=leaf_r {
            for dz in -leaf_r..=leaf_r {
                for dx in -leaf_r..=leaf_r {
                    let d2 = dx * dx + dy * dy + dz * dz;
                    if d2 <= leaf_r * leaf_r {
                        if d2 >= (leaf_r - 1).max(1).pow(2)
                            && self.hash(x + dx, cy + dy, z + dz, 0x1EAF) % 5 == 0
                        {
                            continue;
                        }
                        if self.get(x + dx, cy + dy, z + dz) == AIR {
                            let alt = if leaf == OAK_LEAVES { GREEN_WOOL } else { leaf };
                            let b = if self.hash(x + dx, cy + dy, z + dz, 0x1EA2) % 7 == 0 {
                                alt
                            } else {
                                leaf
                            };
                            self.set(x + dx, cy + dy, z + dz, b);
                        }
                    }
                }
            }
        }
    }

    fn build_castle(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();

        let margin = if w >= 40 && d >= 40 { 3 } else if w >= 24 && d >= 22 { 2 } else { 1 };
        let x0 = margin;
        let x1 = w - 1 - margin;
        let z0 = margin;
        let z1 = d - 1 - margin;
        let t = ((w.min(d)) / 26).clamp(1, 3);
        let wall_top = ((h as f32 * 0.46) as i32).clamp(3, (h - 5).max(3));
        let gate_half = (w / 10).clamp(2, 5);
        let gate_top = ((wall_top as f32 * 0.62) as i32).clamp(3, (wall_top - 1).max(3));

        // Patio interior llano.
        self.fill(x0 + t, 0, z0 + t, x1 - t, 0, z1 - t, floor);

        // Lienzo de muralla perimetral con puerta al sur (+Z).
        for y in 0..=wall_top {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let ring = x < x0 + t || x > x1 - t || z < z0 + t || z > z1 - t;
                    if !ring {
                        continue;
                    }
                    let gate = z >= z1 - t + 1 && (x - cxi).abs() <= gate_half && y < gate_top;
                    if gate {
                        self.set(x, y, z, AIR);
                    } else if y == 0 {
                        self.set(x, y, z, base);
                    } else {
                        let b = self.masonry(x, y, z);
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Marco y troneras de la muralla.
        let frame = trim.min(196);
        for y in 0..=gate_top + 1 {
            for sx in [-1, 1] {
                let gx = cxi + sx * (gate_half + 1);
                if gx >= x0 && gx <= x1 {
                    self.set(gx, y, z1, if y == gate_top + 1 { accent } else { frame });
                }
            }
        }
        if gate_top + 1 < h {
            for x in (cxi - gate_half - 1)..=(cxi + gate_half + 1) {
                self.set(x, gate_top, z1, frame);
            }
        }
        // Almenas alternas en lo alto del muro.
        if wall_top + 1 < h {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let outer = x == x0 || x == x1 || z == z0 || z == z1;
                    if outer && (x + z) % 2 == 0 {
                        let b = self.masonry(x, wall_top + 1, z);
                        self.set(x, wall_top + 1, z, b);
                    }
                }
            }
        }
        // Saeteras / vidrieras en las caras exteriores.
        let wy1 = (wall_top * 2 / 3).max(3);
        let wy2 = (wall_top / 3).max(2);
        let step = (w / 10).clamp(4, 7);
        for z in (z0 + t + 2..z1 - t - 1).step_by(step as usize) {
            for wy in [wy1, wy2] {
                if wy < wall_top && wy < h {
                    self.set(x0, wy, z, glass);
                    self.set(x1, wy, z, glass);
                }
            }
        }
        for x in (x0 + t + 2..x1 - t - 1).step_by(step as usize) {
            if (x - cxi).abs() <= gate_half + 2 {
                continue;
            }
            for wy in [wy1, wy2] {
                if wy < wall_top && wy < h {
                    self.set(x, wy, z0, glass);
                    self.set(x, wy, z1, glass);
                }
            }
        }

        // Antorcha/luz sobre la puerta y en el patio.
        if gate_top + 2 < h {
            self.set(cxi, gate_top + 2, z1, light);
        }

        // Foso opcional alrededor.
        if self.has(&["moat", "foso"]) && margin >= 2 {
            for z in 0..d {
                for x in 0..w {
                    let outer = x < x0 || x > x1 || z < z0 || z > z1;
                    if outer {
                        let on_bridge = z > z1 && (x - cxi).abs() <= gate_half;
                        if on_bridge {
                            self.set(x, 0, z, if (x + z) % 3 == 0 { trim } else { self.pal.wood });
                        } else {
                            self.set(x, 0, z, WATER);
                        }
                    }
                }
            }
        } else if margin >= 2 {
            // Camino de acceso desde el borde sur.
            for z in z1 + 1..d {
                for x in (cxi - gate_half).max(0)..=(cxi + gate_half).min(w - 1) {
                    self.set(x, 0, z, if (x + z) % 4 == 0 { wall2 } else { wall });
                }
            }
        }

        // Torres circulares en las cuatro esquinas.
        let r = ((w.min(d) as f32 * 0.105).floor() as i32).clamp(2, 8) as f32;
        let tower_top = ((h as f32 * 0.62) as i32).clamp(wall_top + 2, (h - 4).max(wall_top + 2));
        let tower_centers = [
            (x0 as f32 + r * 0.55 + 0.5, z0 as f32 + r * 0.55 + 0.5),
            (x1 as f32 + 0.5 - r * 0.55, z0 as f32 + r * 0.55 + 0.5),
            (x0 as f32 + r * 0.55 + 0.5, z1 as f32 + 0.5 - r * 0.55),
            (x1 as f32 + 0.5 - r * 0.55, z1 as f32 + 0.5 - r * 0.55),
        ];
        let want_flags = self.has(&["flag", "bandera", "estandarte", "banner"])
            || !self.has(&["sin_bandera", "no_flag"]);
        for &(tx, tz) in &tower_centers {
            for y in 0..=tower_top.min(h - 1) {
                let b = if y == 0 || y == 1 {
                    base
                } else if y == tower_top || y == tower_top - 1 || (y % 9 == 0 && y < tower_top - 1) {
                    trim
                } else if y % 9 == 4 {
                    wall2
                } else {
                    wall
                };
                self.disc(tx, tz, r, y, b);
            }
            // Ventanas en los cuatro puntos cardinales.
            let ix = (tx - 0.5).round() as i32;
            let iz = (tz - 0.5).round() as i32;
            let r_off = (r - 0.6).floor() as i32;
            for wy in [((tower_top as f32 * 0.45) as i32).max(3), ((tower_top as f32 * 0.72) as i32).max(4)] {
                if wy + 1 < tower_top {
                    self.set(ix, wy, iz + r_off, glass);
                    self.set(ix, wy + 1, iz + r_off, glass);
                    self.set(ix, wy, iz - r_off, glass);
                    self.set(ix, wy + 1, iz - r_off, glass);
                    self.set(ix + r_off, wy, iz, glass);
                    self.set(ix + r_off, wy + 1, iz, glass);
                    self.set(ix - r_off, wy, iz, glass);
                    self.set(ix - r_off, wy + 1, iz, glass);
                }
            }
            // Cúpula/tejado cónico y bandera.
            let roof_base = (tower_top + 1).min(h - 2);
            let roof_peak = (h - 1 - (if want_flags && h >= 16 { 3 } else { 1 })).max(roof_base);
            let rh = roof_peak - roof_base;
            if rh > 0 {
                self.cone(tx, tz, r * 1.04, roof_base, rh, roof);
                // Aro trim en el alero.
                for x in (tx - r - 1.0).floor() as i32..=(tx + r + 1.0).ceil() as i32 {
                    for z in (tz - r - 1.0).floor() as i32..=(tz + r + 1.0).ceil() as i32 {
                        let dx = x as f32 + 0.5 - tx;
                        let dz = z as f32 + 0.5 - tz;
                        let d2 = dx * dx + dz * dz;
                        if d2 <= (r + 0.6) * (r + 0.6) && d2 >= (r - 0.4) * (r - 0.4) {
                            self.set(x, roof_base, z, trim);
                        }
                    }
                }
            }
            let tip_y = (roof_base + rh).max(0);
            if want_flags && tip_y + 2 < h {
                let fx = (tx - 0.5).round() as i32;
                let fz = (tz - 0.5).round() as i32;
                let pole = (h - 1 - tip_y).clamp(2, 4);
                self.flag(fx, tip_y, fz, pole, accent);
            }
        }

        // Torreón central.
        let keep_w = ((w as f32 * 0.34) as i32).max(7).min(w - 2 * margin - 4);
        let keep_d = ((d as f32 * 0.30) as i32).max(7).min(d - 2 * margin - 4);
        let kx0 = cxi - keep_w / 2;
        let kz0 = czi - keep_d / 2;
        let kx1 = (kx0 + keep_w - 1).min(w - 2).max(2);
        let kz1 = (kz0 + keep_d - 1).min(d - 2).max(2);
        let kx0 = kx0.max(1);
        let kz0 = kz0.max(1);
        let kbt = ((h as f32 * 0.66) as i32).clamp(wall_top + 3, (h - 4).max(wall_top + 3));
        let kt = if (kx1 - kx0) >= 10 && (kz1 - kz0) >= 10 { 2 } else { 1 };
        self.fill(kx0, 0, kz0, kx1, 0, kz1, floor);
        for y in 0..=kbt.min(h - 1) {
            for z in kz0..=kz1 {
                for x in kx0..=kx1 {
                    let ring = x < kx0 + kt || x > kx1 - kt || z < kz0 + kt || z > kz1 - kt;
                    if !ring {
                        continue;
                    }
                    let corner = (x <= kx0 + 1 || x >= kx1 - 1) && (z <= kz0 + 1 || z >= kz1 - 1);
                    let band = y == kbt || y == kbt - 1 || y == 0 || y == 1 || (y > wall_top && y % 8 == 0);
                    if band {
                        self.set(x, y, z, if y <= 1 || y == kbt { trim } else { wall2 });
                    } else if corner {
                        self.set(x, y, z, trim);
                    } else {
                        let b = self.masonry(x, y, z);
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Puerta y ventanas del torreón orientadas al patio sur.
        let door_half = (keep_w / 10).clamp(1, 2);
        let door_top = (kbt / 5).clamp(2, 4);
        for y in 0..=door_top {
            for x in (cxi - door_half)..=(cxi + door_half) {
                self.set(x, y, kz1, if y == door_top { trim } else { AIR });
            }
        }
        self.set(cxi, door_top + 1, kz1, light);
        for wy in [wall_top + 3, kbt - 4, (kbt + wall_top) / 2] {
            if wy > 2 && wy + 1 < kbt {
                for x in (kx0 + 2..kx1 - 1).step_by(4) {
                    if (x - cxi).abs() > door_half + 1 {
                        self.set(x, wy, kz1, glass);
                        self.set(x, wy + 1, kz1, glass);
                    }
                    self.set(x, wy, kz0, glass);
                    self.set(x, wy + 1, kz0, glass);
                }
                for z in (kz0 + 2..kz1 - 1).step_by(4) {
                    self.set(kx0, wy, z, glass);
                    self.set(kx0, wy + 1, z, glass);
                    self.set(kx1, wy, z, glass);
                    self.set(kx1, wy + 1, z, glass);
                }
            }
        }
        // Almenas + tejado a cuatro aguas en el torreón.
        let kr_base = (kbt + 1).min(h - 2);
        let kr_peak = (h - 1 - (if want_flags && h >= 18 { 3 } else { 1 })).max(kr_base);
        let kr_h = (kr_peak - kr_base).max(0).min(10);
        if kr_h > 0 {
            let kcx = (kx0 + kx1 + 1) as f32 * 0.5;
            let kcz = (kz0 + kz1 + 1) as f32 * 0.5;
            let hx = ((kx1 - kx0 + 1) as f32 * 0.5 + 0.4).min(w as f32 * 0.5 - 0.4);
            let hz = ((kz1 - kz0 + 1) as f32 * 0.5 + 0.4).min(d as f32 * 0.5 - 0.4);
            self.hip_roof(kcx, kcz, hx, hz, kr_base, kr_h, roof, trim);
            if want_flags {
                let tip = kr_base + kr_h - 1;
                if tip + 2 < h {
                    let pole = (h - 1 - tip).clamp(2, 5);
                    self.flag(cxi, tip, czi, pole, accent);
                }
            }
        }

        // Detalles opcionales de patio: luces, árboles, jardín.
        let has_garden = self.has(&["jardin", "garden", "parque", "arbol", "tree"]);
        if has_garden && (x1 - x0) > 20 && (z1 - z0) > 20 {
            let lx = (kx0 - 4).max(x0 + t + 2);
            let lz = czi;
            let rx = (kx1 + 4).min(x1 - t - 2);
            if lx < kx0 - 1 {
                self.tree_at(lx, lz, 0, 4, 2, OAK_LEAVES, LOG);
            }
            if rx > kx1 + 1 {
                self.tree_at(rx, lz + 1, 0, 4, 2, OAK_LEAVES, LOG);
            }
        }
        if self.has(&["luz", "luces", "light", "lights", "antorcha"]) {
            for (lx, lz) in [
                (x0 + t + 2, z0 + t + 2),
                (x1 - t - 2, z0 + t + 2),
                (x0 + t + 2, z1 - t - 2),
                (x1 - t - 2, z1 - t - 2),
            ] {
                if lx > x0 && lx < x1 && lz > z0 && lz < z1 && self.get(lx, 1, lz) == AIR {
                    self.set(lx, 0, lz, trim);
                    self.set(lx, 1, lz, trim);
                    self.set(lx, 2, lz, light);
                }
            }
        }
    }

    fn build_tower(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cx = self.cx();
        let cz = self.cz();
        let r0 = (w.min(d) as f32 * 0.5 - 1.6).clamp(1.5, 14.0);
        let r1 = (r0 * 0.74).max(1.2);
        let flat = self.has(&["almena", "battlement", "plataforma", "flat"])
            && !self.has(&["aguja", "spire", "conic"]);
        let want_dome = self.has(&["cupula", "dome"]);
        let spire = self.has(&["aguja", "spire", "gotic", "gothic", "chapitel"]);
        let body_top = if flat {
            (h - 4).max(3)
        } else {
            ((h as f32 * 0.68) as i32).clamp(3, (h - 5).max(3))
        };
        let r_at = |y: i32| -> f32 {
            let t = (y as f32 / body_top.max(1) as f32).clamp(0.0, 1.0);
            r0 + (r1 - r0) * t
        };
        // Zócalo / base de piedra.
        for y in 0..=2.min(body_top) {
            let r = (r0 + 0.45).min(w.min(d) as f32 * 0.5 - 0.15);
            self.disc(cx, cz, r, y, if y == 2 { trim } else { base });
        }
        // Fuste cilíndrico con ligeramente menos radio hacia arriba.
        for y in 3..=body_top {
            let r = r_at(y);
            let b = if y == body_top || y == body_top - 1 || y % 9 == 0 {
                trim
            } else if y % 9 == 4 && wall2 != wall {
                wall2
            } else {
                wall
            };
            self.disc(cx, cz, r, y, b);
        }
        // Puerta en la cara sur (+Z).
        let ix = (cx - 0.5).round() as i32;
        let iz = (cz - 0.5).round() as i32;
        let door_top = ((body_top as f32 * 0.18) as i32).clamp(2, 5);
        let door_w = if r0 >= 4.5 { 2 } else { 1 };
        for y in 2..=door_top + 2 {
            let r = r_at(y) - 0.7;
            let face_z = (cz + r - 0.2).floor() as i32;
            for dx in 0..door_w {
                let x = ix - if door_w == 2 { 1 } else { 0 } + dx;
                self.set(x, y, face_z, if y == door_top + 2 { trim } else { AIR });
                if y < door_top + 2 {
                    self.set(x, y, face_z - 1, AIR);
                }
            }
        }
        // Ventanas en cuatro caras.
        let win_start = (door_top + 5).max(6);
        let win_step = (body_top / 5).clamp(6, 12);
        let mut wy = win_start;
        while wy + 1 < body_top {
            let r = (r_at(wy) - 1.0).max(1.0);
            let off = r.floor() as i32;
            for dy in 0..2 {
                let y = wy + dy;
                if y >= body_top {
                    break;
                }
                self.set(ix, y, iz + off, glass);
                self.set(ix, y, iz - off, glass);
                self.set(ix + off, y, iz, glass);
                self.set(ix - off, y, iz, glass);
            }
            wy += win_step;
        }
        // Balcón opcional.
        if self.has(&["balcon", "balcony", "galeria", "gallery"]) && body_top > 10 {
            let by = (body_top * 2 / 3).max(4);
            let br = r_at(by);
            for x in (cx - br - 1.0).floor() as i32..=(cx + br + 1.0).ceil() as i32 {
                for z in (cz - br - 1.0).floor() as i32..=(cz + br + 1.0).ceil() as i32 {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let d2 = dx * dx + dz * dz;
                    if d2 <= (br + 0.8) * (br + 0.8) && d2 >= (br - 0.2) * (br - 0.2) {
                        self.set(x, by, z, trim);
                        if (x + z) % 2 == 0 {
                            self.set(x, by + 1, z, FENCE);
                        }
                    }
                }
            }
        }
        // Remate: almenas planas, cúpula o tejado cónico/aguja.
        let mut top_y = body_top;
        if flat || body_top + 2 >= h {
            for y in body_top + 1..=body_top.min(h - 1) {
                let _ = y;
                break;
            }
            let r = r_at(body_top);
            for x in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
                for z in (cz - r - 1.0).floor() as i32..=(cz + r + 1.0).ceil() as i32 {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let d2 = dx * dx + dz * dz;
                    if d2 <= (r + 0.7) * (r + 0.7) && d2 >= (r - 0.2) * (r - 0.2) {
                        self.set(x, body_top + 1, z, trim);
                        if (x + z) % 2 == 0 {
                            self.set(x, body_top + 2, z, wall);
                        }
                    }
                }
            }
            top_y = (body_top + 2).min(h - 1);
        } else if want_dome {
            let avail = (h - 2 - body_top).max(1) as f32;
            let dr = (r1 + 0.2).min(avail);
            // Tambor/anillo de cornisa.
            self.disc(cx, cz, r1 + 0.35, body_top + 1, trim);
            let base_y = body_top + 2;
            if base_y + 1 < h {
                self.dome(cx, cz, dr.max(1.0), base_y, trim, roof, Some(accent));
                top_y = (base_y + dr.ceil() as i32).min(h - 1);
            }
        } else {
            // Galería/voladizo y tejado cónico.
            let r_top = r1 + 0.55;
            if body_top + 1 < h {
                self.disc(cx, cz, r_top, body_top + 1, trim);
            }
            let roof_base = (body_top + 2).min(h - 1);
            let remaining = h - 1 - roof_base;
            if remaining > 0 {
                let roof_h = if spire {
                    remaining
                } else {
                    remaining.min((r_top * 2.4).round() as i32).max(3).min(remaining)
                };
                self.cone(cx, cz, r_top, roof_base, roof_h, roof);
                top_y = (roof_base + roof_h).min(h - 1);
                self.set(ix, top_y, iz, accent);
            } else {
                top_y = (body_top + 1).min(h - 1);
            }
        }
        // Bandera y luz en la cima si queda altura.
        let want_flags = self.has(&["flag", "bandera", "estandarte", "banner"])
            || !self.has(&["sin_bandera", "no_flag"]);
        let pole = h - 1 - top_y;
        if want_flags && pole >= 3 {
            let use_pole = pole.min(4);
            self.flag(ix, top_y, iz, use_pole, accent);
        } else if top_y + 1 < h && !flat {
            self.set(ix, top_y + 1, iz, light);
        }
        if self.has(&["luz", "luces", "light", "lights"]) {
            let lx = ix;
            let lz = iz + (r0 - 0.8).floor() as i32;
            self.set(lx - 1, 3, lz, trim);
            self.set(lx + door_w, 3, lz, trim);
            self.set(lx, door_top + 3, lz, light);
        }
    }

    fn build_lighthouse(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let stripe = if wall2 != wall && block_contrast(wall, wall2) > block_contrast(wall, accent) {
            wall2
        } else {
            accent
        };
        let cx = self.cx();
        let cz = self.cz();
        let r0 = (w.min(d) as f32 * 0.5 - 1.4).clamp(1.7, 12.0);
        let r1 = (r0 * 0.52).max(1.5);
        let gallery_y = ((h as f32 * 0.70) as i32).clamp(4, (h - 7).max(4));
        let lantern_h = ((h as f32 * 0.13) as i32).clamp(3, 6).min((h - gallery_y - 3).max(2));
        let ix = (cx - 0.5).round() as i32;
        let iz = (cz - 0.5).round() as i32;
        let r_at = |y: i32| -> f32 {
            let t = (y as f32 / gallery_y.max(1) as f32).clamp(0.0, 1.0);
            r0 + (r1 - r0) * t
        };
        // Rocas / zócalo.
        for y in 0..=1.min(gallery_y) {
            self.disc(cx, cz, (r0 + 0.55).min(w.min(d) as f32 * 0.5 - 0.1), y, base);
        }
        // Torre troncocónica a franjas (blanco/rojo por defecto).
        let stripe_h = (gallery_y / 7).clamp(3, 8);
        for y in 2..=gallery_y {
            let r = r_at(y);
            let b = if y == gallery_y || y == gallery_y - 1 || (y - 2) % (stripe_h * 4) == 0 && y > 4 {
                trim
            } else if ((y - 2) / stripe_h) % 2 == 1 {
                stripe
            } else {
                wall
            };
            self.disc(cx, cz, r, y, b);
        }
        // Puerta sur.
        let door_h = ((gallery_y as f32 * 0.18) as i32).clamp(2, 5);
        let door_w = if r0 >= 4.5 { 2 } else { 1 };
        for y in 2..=door_h + 2 {
            let face_z = (cz + r_at(y.min(gallery_y)) - 0.7).floor() as i32;
            for dx in 0..door_w {
                let x = ix - if door_w == 2 { 1 } else { 0 } + dx;
                self.set(x, y, face_z, if y == door_h + 2 { trim } else { AIR });
                if y < door_h + 2 {
                    self.set(x, y, face_z - 1, AIR);
                }
            }
        }
        // Ventanas en espiral y linterna superior.
        let mut y = door_h + 5;
        let mut side = 0;
        while y + 1 < gallery_y - 1 {
            let off = (r_at(y) - 1.0).floor().max(1.0) as i32;
            let (wx, wz) = match side % 4 {
                0 => (ix + off, iz),
                1 => (ix, iz + off),
                2 => (ix - off, iz),
                _ => (ix, iz - off),
            };
            self.set(wx, y, wz, glass);
            self.set(wx, y + 1, wz, glass);
            y += (gallery_y / 5).clamp(5, 9);
            side += 1;
        }
        // Galería con barandilla.
        let deck_y = (gallery_y + 1).min(h - 2);
        let deck_r = (r1 + 1.05).min(w.min(d) as f32 * 0.5 - 0.1);
        self.disc(cx, cz, deck_r, deck_y, trim);
        if deck_y + 1 < h {
            for x in (cx - deck_r - 1.0).floor() as i32..=(cx + deck_r + 1.0).ceil() as i32 {
                for z in (cz - deck_r - 1.0).floor() as i32..=(cz + deck_r + 1.0).ceil() as i32 {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let d2 = dx * dx + dz * dz;
                    if d2 <= (deck_r + 0.4) * (deck_r + 0.4) && d2 >= (deck_r - 0.55) * (deck_r - 0.55) {
                        self.set(x, deck_y + 1, z, if (x + z) % 3 == 0 { trim } else { FENCE });
                    }
                }
            }
        }
        // Sala de la linterna: armazón + vidrio + núcleo de luz.
        let lb = deck_y + 1;
        let lt = (lb + lantern_h - 1).min(h - 1);
        let rl = (r1 * 0.72).max(1.35);
        for y in lb..=lt {
            for x in (cx - rl - 1.0).floor() as i32..=(cx + rl + 1.0).ceil() as i32 {
                for z in (cz - rl - 1.0).floor() as i32..=(cz + rl + 1.0).ceil() as i32 {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let d2 = dx * dx + dz * dz;
                    if d2 > rl * rl + 0.25 {
                        continue;
                    }
                    let inner = d2 < (rl - 1.0).max(0.35).powi(2);
                    let b = if inner {
                        light
                    } else if dx.abs() < 0.55 || dz.abs() < 0.55 {
                        trim
                    } else {
                        glass
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Anillo/tejadillo cónico con veleta o bandera.
        let roof_base = (lt + 1).min(h - 1);
        let remaining = h - 1 - roof_base;
        if remaining > 0 {
            self.disc(cx, cz, rl + 0.65, roof_base, trim);
            let roof_h = remaining.min(((rl + 0.8) * 2.1).round() as i32).max(2).min(remaining);
            self.cone(cx, cz, rl + 0.9, roof_base, roof_h, roof);
            let top = (roof_base + roof_h).min(h - 1);
            self.set(ix, top, iz, accent);
            if top + 1 < h {
                self.set(ix, top + 1, iz, light);
            }
            if self.has(&["flag", "bandera"]) && top + 3 < h {
                self.flag(ix, top, iz, 3, accent);
            }
        }
        // Farola y banco/detalles en la base.
        if self.has(&["luz", "luces", "light", "lights"]) {
            for sx in [-1, 1] {
                let lx = ix + sx * ((r0 + 0.4) as i32);
                let lz = iz + (r0 * 0.6) as i32;
                self.set(lx, 0, lz, trim);
                self.set(lx, 1, lz, trim);
                self.set(lx, 2, lz, light);
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree"]) && w >= 16 {
            let tx = ix + ((r0 + 0.2) as i32).min(w / 2 - 2);
            self.tree_at(tx, iz - (r0 * 0.4) as i32, 0, 3, 2, OAK_LEAVES, LOG);
        }
        // Piso interior/base de la torre para que no quede hueco al cortar.
        self.disc(cx, cz, r1, gallery_y, floor);
    }

    fn build_house(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let wood = self.pal.wood;
        let cxi = self.cxi();
        let czi = self.czi();
        let modern = self.style.contains("modern")
            || self.style.contains("futur")
            || self.style.contains("contempor")
            || self.style.contains("minimal")
            || self.has(&["moderno", "modern", "techo_plano", "flat_roof"]);
        let margin = if w >= 22 && d >= 18 { 2 } else if w >= 12 && d >= 10 { 1 } else { 0 };
        let x0 = margin;
        let x1 = w - 1 - margin;
        let z0 = margin;
        let z1 = d - 1 - margin;
        if x1 < x0 + 2 || z1 < z0 + 2 {
            return;
        }
        let roof_h = if modern {
            0
        } else {
            ((h as f32 * 0.32) as i32).clamp(2, (h - 4).max(2))
        };
        let wall_top = if modern {
            (h - 3).max(3)
        } else {
            (h - 1 - roof_h).max(3)
        };
        let levels = if wall_top >= 15 { 2 } else { 1 };
        let level_h = ((wall_top - 1) / levels).max(3);
        let timber = !modern
            && (matches!(wall, 5 | 6) || wall == WHITE_WOOL)
            && wall2 != wall;
        let timber_beam = if timber { wall2 } else { trim };

        // Suelo interior y muros perimetrales con zócalo, vigas y ventanas.
        self.fill(x0, 0, z0, x1, 0, z1, floor);
        let door_h = 3i32.min(wall_top - 1).max(2);
        let door_half = if w >= 14 { 1 } else { 0 };
        for z in z0..=z1 {
            for x in x0..=x1 {
                let ring = x == x0 || x == x1 || z == z0 || z == z1;
                if !ring {
                    continue;
                }
                let corner = (x == x0 || x == x1) && (z == z0 || z == z1);
                for y in 0..=wall_top {
                    let b = if y == 0 {
                        base
                    } else if timber && (corner || y == wall_top || y == 1 || (y > 2 && (y - 1) % level_h == 0)) && !modern {
                        timber_beam
                    } else if modern && (y == wall_top || (y > 1 && (y - 1) % 4 == 0)) {
                        trim
                    } else if corner && !timber {
                        trim
                    } else {
                        self.masonry(x, y, z)
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Puerta al sur (+Z) con marco.
        let south_z = z1;
        for y in 0..=door_h {
            for x in (cxi - door_half)..=(cxi + door_half) {
                let open = y < door_h;
                let b = if open {
                    if modern { glass } else { accent }
                } else {
                    trim
                };
                self.set(x, y, south_z, b);
            }
        }
        for y in 0..=door_h {
            for sx in [-1, 1] {
                let fx = cxi + sx * (door_half + 1);
                if fx > x0 && fx < x1 {
                    self.set(fx, y, south_z, trim);
                }
            }
        }
        // Ventanas por plantas en las cuatro fachadas.
        let win_w = if modern && w >= 20 { 2 } else { 1 };
        let step = if modern { 6 } else { 5 };
        for lvl in 0..levels {
            let base_y = 1 + lvl * level_h;
            let wy = base_y + if level_h >= 8 { 2 } else { 1 };
            if wy + 2 > wall_top - 1 {
                continue;
            }
            let wh = 2;
            for x in (x0 + 2..=x1 - 2).step_by(step as usize) {
                if x + win_w - 1 > x1 - 1 {
                    break;
                }
                // Fachada norte.
                for dx in 0..win_w {
                    for dy in 0..wh {
                        self.set(x + dx, wy + dy, z0, glass);
                    }
                }
                if modern {
                    for dx in 0..win_w {
                        self.set(x + dx, wy - 1, z0, trim);
                        self.set(x + dx, wy + wh, z0, trim);
                    }
                }
                // Fachada sur (evitar puerta en planta baja).
                if !(lvl == 0 && (x..x + win_w).any(|xx| (xx - cxi).abs() <= door_half + 1)) {
                    for dx in 0..win_w {
                        for dy in 0..wh {
                            self.set(x + dx, wy + dy, z1, glass);
                        }
                    }
                    if modern {
                        for dx in 0..win_w {
                            self.set(x + dx, wy - 1, z1, trim);
                            self.set(x + dx, wy + wh, z1, trim);
                        }
                    }
                }
            }
            for z in (z0 + 2..=z1 - 2).step_by(step as usize) {
                if z + win_w - 1 > z1 - 1 {
                    break;
                }
                for side_x in [x0, x1] {
                    for dz in 0..win_w {
                        for dy in 0..wh {
                            self.set(side_x, wy + dy, z + dz, glass);
                        }
                    }
                    if modern {
                        for dz in 0..win_w {
                            self.set(side_x, wy - 1, z + dz, trim);
                            self.set(side_x, wy + wh, z + dz, trim);
                        }
                    }
                }
            }
        }
        if modern {
            // Cubierta plana con peto, terraza, equipo y antena.
            let roof_y = wall_top.min(h - 2);
            self.fill(x0, roof_y, z0, x1, roof_y, z1, roof);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if x == x0 || x == x1 || z == z0 || z == z1 {
                        self.set(x, roof_y + 1, z, trim);
                        if (x + z) % 4 == 0 {
                            self.set(x, roof_y + 2, z, trim);
                        }
                    }
                }
            }
            // Maquinaria de azotea.
            let mx = (x0 + x1) / 2;
            let mz = (z0 + z1) / 2;
            let mh = 2i32.min((h - 1 - roof_y - 1).max(0));
            if mh > 0 {
                self.fill(mx - 2, roof_y + 1, mz - 1, mx + 1, roof_y + mh, mz + 1, wall2);
            }
            if roof_y + 2 < h {
                self.set(mx - 3, roof_y + 1, mz, glass);
                self.set(mx - 3, roof_y + 2, mz, glass);
                let ax = x1 - 2;
                let az = z0 + 2;
                self.set(ax, roof_y + 1, az, trim);
                self.set(ax, roof_y + 2, az, trim);
                self.set(ax, roof_y + 3, az, trim);
                self.set(ax, roof_y + 4.min(h - 1 - roof_y - 1), az, light);
            }
        } else {
            // Tejado a dos aguas con hastiales y caballete.
            let ov = if margin >= 1 { 1 } else { 0 };
            let rx0 = x0 - ov;
            let rx1 = x1 + ov;
            let rz0 = z0 - ov;
            let rz1 = z1 + ov;
            let ridge_along_z = (z1 - z0) > (x1 - x0);
            let gable_block = if timber { wall2 } else { wall };
            self.gable_roof_with_gables(
                rx0, rz0, rx1, rz1, wall_top, h - 1, roof, gable_block, ridge_along_z,
            );
            if ridge_along_z {
                for z in rz0..=rz1 {
                    self.set(cxi, h - 1, z, accent);
                }
            } else {
                for x in rx0..=rx1 {
                    self.set(x, h - 1, czi, accent);
                }
            }
            // Chimenea opcional o por defecto en casas grandes.
            let want_chimney = self.has(&["chimenea", "chimney"])
                || (!self.has(&["sin_chimenea", "no_chimney"]) && w >= 16 && h >= 14);
            if want_chimney && h >= 10 {
                let chx = (cxi + (w / 6).max(2)).min(x1 - 1);
                let chz = (czi + 1).min(z1 - 1);
                let ch_top = (h - 2).max(wall_top + 1);
                let brick = if matches!(wall, 186) { wall2 } else { 186 };
                self.fill(chx, 2, chz, chx + 1, ch_top, chz + 1, brick);
                self.fill(chx, ch_top + 1, chz, chx + 1, ch_top + 1, chz + 1, trim);
            }
        }
        // Escalón/porche de entrada y camino.
        if margin >= 1 {
            for x in (cxi - door_half - 1).max(x0 - margin)..=(cxi + door_half + 1).min(x1 + margin) {
                self.set(x, 0, z1 + 1, base);
            }
        }
        if margin >= 2 {
            for z in z1 + 1..=d - 1 {
                for x in cxi - door_half..=cxi + door_half {
                    self.set(x, 0, z, if (x + z) % 4 == 0 { base } else { self.pal.floor });
                }
            }
        }
        // Faroles junto a la puerta.
        if margin >= 1 {
            for sx in [-1, 1] {
                let lx = cxi + sx * (door_half + 2);
                let lz = z1 + 1;
                if lx > x0 && lx < x1 && lz < d && lz > z1 {
                    if self.get(lx, 1, lz) == AIR {
                        self.set(lx, 0, lz, trim);
                        self.set(lx, 1, lz, trim);
                        if 1 < h {
                            self.set(lx, 2.min(h - 1), lz, light);
                        }
                    }
                }
            }
        }
        // Balcón en planta alta.
        if self.has(&["balcon", "balcony", "terraza", "terrace"]) && levels >= 2 && margin >= 1 {
            let by = wall_top - level_h;
            let bh = (w / 5).max(2);
            let bz = z1 + 1;
            if bz < d && by > 2 && by + 1 < h {
                for x in (cxi - bh).max(x0)..=(cxi + bh).min(x1) {
                    self.set(x, by, bz, wood);
                    if x == (cxi - bh).max(x0) || x == (cxi + bh).min(x1) || x % 2 == 0 {
                        self.set(x, by + 1, bz, FENCE);
                    }
                }
            }
        }
        // Jardín, valla y árboles decorativos.
        let garden = self.has(&["jardin", "garden", "parque", "arbol", "tree", "planta", "huerto"]);
        if garden && margin >= 1 {
            for z in 0..d {
                for x in 0..w {
                    let outside = x < x0 || x > x1 || z < z0 || z > z1;
                    if !outside || self.get(x, 0, z) != AIR {
                        continue;
                    }
                    let on_path = z > z1 && (x - cxi).abs() <= door_half + 1;
                    if on_path {
                        continue;
                    }
                    let edge = x == 0 || x == w - 1 || z == 0 || z == d - 1;
                    if edge {
                        if self.has(&["valla", "cerca", "fence"]) {
                            if !(z >= d - 2 && (x - cxi).abs() <= door_half + 2) {
                                self.set(x, 0, z, FENCE);
                                if (x + z) % 2 == 0 {
                                    self.set(x, 1, z, FENCE);
                                }
                            }
                        } else if self.hash(x, 0, z, 0x6A2D) % 5 == 0 {
                            let fl = if self.hash(x, 0, z, 0xF10A) % 2 == 0 { ROSE } else { DANDELION };
                            self.set(x, 0, z, fl);
                        }
                    } else if self.hash(x, 0, z, 0x6A2E) % 19 == 0 {
                        self.set(x, 0, z, if self.hash(x, 0, z, 1) % 2 == 0 { ROSE } else { DANDELION });
                    }
                }
            }
            if w >= 18 && d >= 16 {
                let t1x = (x0 - 1).max(0);
                let t1z = (z0 + (z1 - z0) / 4).max(0);
                let t2x = (x1 + 1).min(w - 1);
                let t2z = (z1 - (z1 - z0) / 4).min(d - 1);
                if t1x <= x0 - 1 || t1x == 0 {
                    self.tree_at(t1x, t1z, 0, 4, 2, OAK_LEAVES, LOG);
                }
                if t2x >= x1 + 1 || t2x == w - 1 {
                    self.tree_at(t2x, t2z, 0, 4, 2, OAK_LEAVES, LOG);
                }
            }
        }
    }

    fn build_church(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();
        let gothic = self.style.contains("gotic") || self.style.contains("gothic")
            || self.has(&["aguja", "spire", "gotic", "gothic"]);
        let single = self.has(&["una_torre", "single_tower"]);

        let bx0 = if w >= 18 { 1 } else { 0 };
        let bx1 = if w >= 18 { w - 2 } else { w - 1 };
        let bz0 = if d >= 18 { 1 } else { 0 };
        let bz1 = if d >= 18 { d - 2 } else { d - 1 };
        let max_tw = ((w - 3) / 2).max(1);
        let tw = ((w as f32 * 0.22) as i32).clamp(2, 10).min(max_tw);
        let nave_top = ((h as f32 * 0.48) as i32).clamp(3, (h - 4).max(3));
        let roof_peak = (((h as f32 * 0.64) as i32).max(nave_top + 2)).min(h - 2).max(nave_top);
        let tw_top = (((h as f32 * 0.76) as i32).max(nave_top + 2)).min(h - 3).max(nave_top);
        let tz1 = d - 1;
        let tz0 = (tz1 + 1 - tw).max(0);

        // Nave: suelo, muros, contrafuertes y vidrieras.
        self.fill(bx0, 0, bz0, bx1, 0, bz1, floor);
        for y in 0..=nave_top {
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    if x == bx0 || x == bx1 || z == bz0 || z == bz1 {
                        let b = if y == 0 {
                            base
                        } else if y == nave_top || y == nave_top - 1 || (y > 1 && y % 9 == 0) {
                            trim
                        } else if (x == bx0 || x == bx1) && (z == bz0 || z == bz1) {
                            trim
                        } else {
                            self.masonry(x, y, z)
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Ventanales laterales altos.
        let wy0 = ((nave_top as f32 * 0.34) as i32).max(2);
        let wh = ((nave_top as f32 * 0.42) as i32).clamp(2, 7);
        let step = 5i32;
        let mut z = bz0 + 3;
        while z <= bz1 - 2 {
            if !(z >= tz0 - 1 && !single) {
                for dy in 0..wh.min(nave_top - wy0 - 1).max(1) {
                    for dz in 0..1 {
                        let b = if dy == wy0 + wh - 1 && false { accent } else { glass };
                        self.set(bx0, wy0 + dy, z + dz, b);
                        self.set(bx1, wy0 + dy, z + dz, b);
                    }
                }
                if gothic {
                    self.set(bx0, wy0 + wh - 1, z, accent);
                    self.set(bx1, wy0 + wh - 1, z, accent);
                }
            }
            z += step;
        }
        // Contrafuertes exteriores.
        if w >= 18 {
            let mut bz = bz0 + 2;
            while bz < bz1 - 2 {
                if !(bz > tz0 - 1 && !single) && bz % 2 == 0 {
                    for y in 0..=nave_top - 2 {
                        let b = if y == nave_top - 2 { trim } else { self.masonry(bx0, y, bz) };
                        self.set(bx0 - 1, y, bz, b);
                        let b2 = if y == nave_top - 2 { trim } else { self.masonry(bx1, y, bz) };
                        self.set(bx1 + 1, y, bz, b2);
                    }
                }
                bz += step;
            }
        }
        // Tejado de la nave a dos aguas con hastiales.
        let ov = if w >= 18 { 0 } else { 0 };
        let rx0 = (bx0 - ov).max(0);
        let rx1 = (bx1 + ov).min(w - 1);
        if roof_peak > nave_top {
            let ridge_gable = if gothic { trim } else { wall };
            self.gable_roof_with_gables(
                rx0, bz0, rx1, bz1, nave_top, roof_peak, roof, ridge_gable, true,
            );
            for z in bz0..=bz1 {
                self.set(cxi, roof_peak, z, trim);
            }
        }
        // Fachada frontal y rosetón.
        let rz = bz1;
        let rose_y = ((nave_top as f32 + roof_peak as f32) * 0.5).round() as i32;
        let rose_r = (((roof_peak - nave_top) as f32 * 0.42) as i32).clamp(1, 4).min((w / 5).max(1));
        if roof_peak - nave_top >= 3 {
            for dy in -rose_r..=rose_r {
                for dx in -rose_r..=rose_r {
                    let d2 = dx * dx + dy * dy;
                    if d2 <= rose_r * rose_r {
                        let y = rose_y + dy;
                        if y > nave_top && y < h {
                            let b = if d2 <= (rose_r - 1).max(0).pow(2) && (dx + dy).rem_euclid(3) != 0 {
                                glass
                            } else if d2 >= (rose_r - 1).max(0).pow(2) {
                                accent
                            } else {
                                trim
                            };
                            self.set(cxi + dx, y, rz, b);
                        }
                    }
                }
            }
        }
        // Portal principal.
        let gap = ((bx1 - bx0) - 2 * tw).max(2);
        let door_half = ((gap / 6) as i32).clamp(1, 3).min((w / 6).max(1));
        let door_h = ((nave_top as f32 * 0.42) as i32).clamp(2, 8);
        for y in 0..=door_h {
            for x in (cxi - door_half)..=(cxi + door_half) {
                self.set(x, y, rz, if y == door_h { trim } else { if y == 0 { base } else { accent } });
            }
        }
        for y in 0..=door_h {
            for sx in [-1, 1] {
                self.set(cxi + sx * (door_half + 1), y, rz, trim);
            }
        }
        if door_h + 1 < h {
            self.set(cxi, door_h + 1, rz, light);
        }
        // Escalinata entre las torres.
        for x in (cxi - door_half - 1).max(0)..=(cxi + door_half + 1).min(w - 1) {
            self.set(x, 0, (rz + 1).min(d - 1), if (x + cxi) % 2 == 0 { trim } else { base });
            if rz + 2 < d {
                self.set(x, 0, rz + 2, base);
            }
        }
        // Torres frontales (dos o una).
        let mut towers: Vec<(i32, i32)> = Vec::new();
        towers.push((bx0, bx0 + tw - 1));
        if !single && bx1 - tw + 1 > bx0 + tw {
            towers.push((bx1 - tw + 1, bx1));
        }
        let want_flags = self.has(&["flag", "bandera", "estandarte"]);
        for (tx0, tx1) in towers {
            let tx0 = tx0.max(0);
            let tx1 = tx1.min(w - 1);
            let tcx_i = (tx0 + tx1) / 2;
            for y in 0..=tw_top {
                for z in tz0..=tz1 {
                    for x in tx0..=tx1 {
                        let ring = x == tx0 || x == tx1 || z == tz0 || z == tz1;
                        if !ring && !(tw <= 3) {
                            continue;
                        }
                        let corner = (x == tx0 || x == tx1) && (z == tz0 || z == tz1);
                        let b = if y == 0 {
                            base
                        } else if y == tw_top || y == tw_top - 1 || (y % 8 == 0) || corner {
                            trim
                        } else {
                            self.masonry(x, y, z)
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
            // Saeteras y campanario.
            let open_y = (tw_top - 4).max(nave_top + 1);
            for wy in [(nave_top + 2).max(3), open_y] {
                if wy + 2 < tw_top {
                    let ww = if tw >= 5 { 2 } else { 1 };
                    let zf = tz1;
                    for dx in 0..ww {
                        for dy in 0..2 {
                            self.set(tcx_i - ww / 2 + dx, wy + dy, zf, glass);
                        }
                    }
                    // Ventanas laterales de la torre.
                    for dz in 0..ww {
                        for dy in 0..2 {
                            self.set(tx0, wy + dy, (tz0 + tz1) / 2 - ww / 2 + dz, glass);
                            self.set(tx1, wy + dy, (tz0 + tz1) / 2 - ww / 2 + dz, glass);
                        }
                    }
                }
            }
            // Almenas y chapitel piramidal.
            if tw_top + 1 < h {
                for x in tx0..=tx1 {
                    for z in tz0..=tz1 {
                        if x == tx0 || x == tx1 || z == tz0 || z == tz1 {
                            self.set(x, tw_top + 1, z, if (x + z) % 2 == 0 { wall } else { trim });
                        }
                    }
                }
            }
            let spire_base = (tw_top + 1).min(h - 1);
            let avail = (h - 1 - spire_base).max(0);
            let spire_h = if avail > 0 {
                if gothic {
                    avail.min((h - 2 - spire_base).max(1))
                } else {
                    avail.min(((tw as f32 * 1.25) as i32).max(3))
                }
            } else {
                0
            };
            if spire_h > 0 {
                let half = (tx1 - tx0 + 1) as f32 * 0.5 + 0.25;
                let tcx = (tx0 + tx1 + 1) as f32 * 0.5;
                let tcz = (tz0 + tz1 + 1) as f32 * 0.5;
                self.hip_roof(tcx, tcz, half, half, spire_base, spire_h, roof, accent);
                let top = spire_base + spire_h - 1;
                // Cruz o veleta.
                if top + 2 < h {
                    self.set(tcx_i, top + 1, (tz0 + tz1) / 2, trim);
                    self.set(tcx_i, top + 2, (tz0 + tz1) / 2, trim);
                    self.set(tcx_i - 1, top + 2, (tz0 + tz1) / 2, trim);
                    self.set(tcx_i + 1, top + 2, (tz0 + tz1) / 2, trim);
                } else if top + 1 < h {
                    self.set(tcx_i, top + 1, (tz0 + tz1) / 2, accent);
                }
            }
            if want_flags && tw_top + 4 < h {
                self.flag(tcx_i, tw_top + 2, (tz0 + tz1) / 2, 3.min(h - 2 - tw_top), accent);
            }
        }
        // Cúpula opcional sobre el crucero.
        if self.has(&["cupula", "dome"]) {
            let r = ((w as f32 * 0.22) as i32).clamp(2, 7);
            let base_y = (roof_peak + 1).min(h - 2);
            let avail = (h - 1 - base_y).max(0);
            if avail >= 2 {
                let rr = r.min(avail);
                self.dome(cxi as f32, (bz0 + (rz - tz0) / 2) as f32, rr as f32, base_y, trim, roof, Some(accent));
                self.set(cxi, (base_y + rr).min(h - 1), (bz0 + (rz - tz0) / 2).max(0), light);
            }
        }
        // Luces y pequeño jardín.
        if self.has(&["jardin", "garden", "arbol", "tree"]) && d >= 18 {
            self.tree_at((w - 2).max(0), (d / 4).max(0), 0, 4, 2, OAK_LEAVES, LOG);
            self.tree_at(0, (d / 3).max(0), 0, 4, 2, OAK_LEAVES, LOG);
        }
        let _ = wall2;
        let _ = czi;
    }

    fn build_palace(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();
        let front_steps = if d >= 28 { 4 } else if d >= 18 { 2 } else { 1 };
        let bx0 = 1;
        let bx1 = w - 2;
        let bz0 = 1;
        let bz1 = (d - 1 - front_steps).max(bz0 + 2).min(d - 2);
        if bx1 <= bx0 + 2 || bz1 <= bz0 + 1 {
            return;
        }
        let wall_top = (((h as f32 * 0.54) as i32).max(5)).min((h - 7).max(5));
        let cw = ((w as f32 * 0.40) as i32).clamp(5, 26).min(bx1 - bx0 - 2);
        let cd = ((bz1 - bz0) as f32 * 0.50) as i32;
        let cd = cd.clamp(5, 22).min(bz1 - bz0 - 2);
        let door_half = (cw / 10).clamp(1, 3);
        let door_h = ((wall_top as f32 * 0.32) as i32).clamp(2, 6);

        // Suelo interior y escalinata frontal.
        self.fill(bx0, 0, bz0, bx1, 0, bz1, floor);
        let stairs_n = front_steps.max(1);
        let stairs_half = (cw / 2 + 2).min((w / 2 - 2).max(1));
        for k in 0..stairs_n {
            let z = bz1 + 1 + k;
            if z >= d {
                break;
            }
            let top_y = (2 - (k * 3) / stairs_n.max(1)).clamp(0, 2);
            for y in 0..=top_y {
                for x in (cxi - stairs_half)..=(cxi + stairs_half) {
                    let b = if y == top_y && k == 0 { trim } else { base };
                    self.set(x, y, z, b);
                }
            }
        }
        // Muros principales con zócalo, bandas y cornisa.
        for y in 0..=wall_top {
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    let ring = x == bx0 || x == bx1 || z == bz0 || z == bz1;
                    if !ring {
                        continue;
                    }
                    let corner = (x == bx0 || x == bx1) && (z == bz0 || z == bz1);
                    let b = if y <= 1 {
                        if y == 1 { trim } else { base }
                    } else if y == wall_top || y == wall_top - 1 || y == 2 {
                        trim
                    } else if corner {
                        trim
                    } else if (y == wall_top / 2 || y == wall_top / 2 + 1) && wall2 != wall {
                        wall2
                    } else {
                        self.masonry(x, y, z)
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Terraza pavimentada con balaustrada perimetral y parterres.
        if wall_top < h - 1 {
            self.fill(bx0 + 1, wall_top, bz0 + 1, bx1 - 1, wall_top, bz1 - 1, floor);
            for z in bz0 + 1..=bz1 - 1 {
                for x in bx0 + 1..=bx1 - 1 {
                    let edge = x == bx0 + 1 || x == bx1 - 1 || z == bz0 + 1 || z == bz1 - 1;
                    if edge || (x - bx0) % 8 == 0 || (z - bz0) % 8 == 0 {
                        self.set(x, wall_top, z, trim);
                    }
                }
            }
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    if x == bx0 || x == bx1 || z == bz0 || z == bz1 {
                        if (x + z) % 2 == 0 {
                            self.set(x, wall_top + 1, z, trim);
                            if (x + z) % 4 == 0 {
                                self.set(x, wall_top + 2, z, trim);
                            }
                        } else {
                            self.set(x, wall_top + 1, z, FENCE);
                        }
                    }
                }
            }
            // Parterres en las esquinas de la terraza.
            for (px, pz) in [
                (bx0 + 3, bz0 + 3),
                (bx1 - 3, bz0 + 3),
                (bx0 + 3, bz1 - 3),
                (bx1 - 3, bz1 - 3),
            ] {
                if px > bx0 + 1 && px < bx1 - 1 && pz > bz0 + 1 && pz < bz1 - 1 {
                    self.set(px, wall_top + 1, pz, trim);
                    if wall_top + 2 < h {
                        self.set(px, wall_top + 2, pz, OAK_LEAVES);
                    }
                    if wall_top + 3 < h {
                        self.set(px, wall_top + 3, pz, accent);
                    }
                }
            }
        }
        // Ventanas en dos plantas.
        let floors = if wall_top >= 17 { 2 } else { 1 };
        let band_h = ((wall_top - 4) / floors).max(4);
        let door_center_block = cw / 2 + 1;
        for lvl in 0..floors {
            let base_y = 3 + lvl * band_h;
            let wy = base_y + 1;
            if wy + 2 > wall_top - 1 {
                continue;
            }
            for x in (bx0 + 2..=bx1 - 2).step_by(4) {
                let center = (x - cxi).abs() <= door_center_block && lvl == 0;
                if !center {
                    // Fachada sur.
                    self.set(x, wy, bz1, glass);
                    self.set(x, wy + 1, bz1, glass);
                    self.set(x, wy + 2, bz1, trim);
                    // Fachada norte.
                    self.set(x, wy, bz0, glass);
                    self.set(x, wy + 1, bz0, glass);
                    self.set(x, wy + 2, bz0, trim);
                }
            }
            for z in (bz0 + 2..=bz1 - 2).step_by(4) {
                for sx in [bx0, bx1] {
                    self.set(sx, wy, z, glass);
                    self.set(sx, wy + 1, z, glass);
                    self.set(sx, wy + 2, z, trim);
                }
            }
        }
        // Portal central: columnas, entablamento y frontón.
        let cols = ((cw / 4) as i32).clamp(2, 6);
        let z_port = (bz1 + 1).min(d - 1);
        let entab_y = wall_top.min(h - 1);
        if front_steps >= 2 {
            for c in 0..cols {
                let t = if cols <= 1 { 0.5 } else { c as f32 / (cols - 1) as f32 };
                let x = (cxi - cw / 2) + (t * cw as f32).round() as i32;
                for y in 2..=entab_y.saturating_sub(1) {
                    let b = if y == 2 || y == entab_y - 1 { accent } else { trim };
                    self.set(x, y, z_port, b);
                }
                self.set(x, 2, z_port, base);
            }
            // Entablamento del pórtico.
            for x in (cxi - cw / 2 - 1).max(0)..=(cxi + cw / 2 + 1).min(w - 1) {
                self.set(x, entab_y, z_port, trim);
                if entab_y + 1 < h {
                    self.set(x, entab_y + 1.min(h - 1 - entab_y), z_port, accent);
                }
            }
        }
        // Portón de entrada.
        for y in 0..=door_h {
            for x in (cxi - door_half)..=(cxi + door_half) {
                let b = if y == door_h {
                    trim
                } else if y == 0 {
                    base
                } else {
                    accent
                };
                self.set(x, y, bz1, b);
            }
        }
        for y in 0..=door_h {
            for sx in [-1, 1] {
                self.set(cxi + sx * (door_half + 1), y, bz1, trim);
            }
        }
        self.set(cxi, door_h + 1, bz1, light);
        // Cuerpo central elevado (tambor) y cúpula.
        let want_dome = !self.has(&["sin_cupula", "no_dome", "sin_domo"]);
        let drum_y0 = (wall_top + 2).min(h - 1);
        let drum_h = if want_dome && h - drum_y0 >= 4 {
            ((h as f32 * 0.12) as i32).clamp(2, (h - drum_y0 - 2).max(2))
        } else {
            0
        };
        let drum_top = (drum_y0 + drum_h - 1).min(h - 1);
        let dx0 = (cxi - cw / 2).max(1);
        let dx1 = (cxi + cw / 2).min(w - 2);
        let dz0 = (czi - cd / 2).max(bz0 + 1);
        let dz1 = (czi + cd / 2).min(bz1 - 1);
        if dx1 > dx0 + 1 && dz1 > dz0 + 1 {
            if drum_h > 0 {
                for y in drum_y0..=drum_top {
                    for z in dz0..=dz1 {
                        for x in dx0..=dx1 {
                            let ring = x == dx0 || x == dx1 || z == dz0 || z == dz1;
                            if !ring {
                                continue;
                            }
                            let corner = (x == dx0 || x == dx1) && (z == dz0 || z == dz1);
                            let b = if y == drum_top || y == drum_y0 || corner {
                                trim
                            } else if (y + x + z) % 3 == 0 && !corner && y > drum_y0 + 1 && y < drum_top - 1 {
                                glass
                            } else {
                                wall2
                            };
                            self.set(x, y, z, b);
                        }
                    }
                }
                // Ventanas del tambor en las cuatro caras.
                let wy = (drum_y0 + drum_top) / 2;
                for x in (dx0 + 2..=dx1 - 2).step_by(3) {
                    if wy < drum_top {
                        self.set(x, wy, dz1, glass);
                        self.set(x, wy, dz0, glass);
                    }
                }
                for z in (dz0 + 2..=dz1 - 2).step_by(3) {
                    if wy < drum_top {
                        self.set(dx0, wy, z, glass);
                        self.set(dx1, wy, z, glass);
                    }
                }
            }
            if want_dome {
                let dome_base = if drum_h > 0 { (drum_top + 1).min(h - 1) } else { (wall_top + 1).min(h - 1) };
                let avail = h - 1 - dome_base;
                if avail >= 2 {
                    let dr = ((cw.min(cd) as f32 * 0.5) as i32).clamp(2, 14).min(avail);
                    let cx_f = (dx0 + dx1 + 1) as f32 * 0.5;
                    let cz_f = (dz0 + dz1 + 1) as f32 * 0.5;
                    self.disc(cx_f, cz_f, dr as f32 + 0.4, dome_base, trim);
                    self.dome(cx_f, cz_f, dr as f32, dome_base, trim, roof, Some(accent));
                    let top = (dome_base + dr as i32).min(h - 1);
                    // Linterna/cupulilla sobre la cúpula.
                    let lx = (cx_f - 0.5).round() as i32;
                    let lz = (cz_f - 0.5).round() as i32;
                    if top + 1 < h {
                        self.disc(cx_f, cz_f, 1.9, top + 1, trim);
                        if top + 2 < h {
                            self.disc(cx_f, cz_f, 1.5, top + 2, glass);
                        }
                        if top + 3 < h {
                            self.disc(cx_f, cz_f, 1.3, top + 3, roof);
                            self.set(lx, top + 3, lz, accent);
                        }
                        if top + 4 < h {
                            self.set(lx, top + 4, lz, light);
                        }
                    }
                }
            }
        }
        // Faroles en la escalinata y jardineras.
        if front_steps >= 2 {
            for sx in [-1, 1] {
                let lx = cxi + sx * (stairs_half + 1).min((w / 2 - 1).max(1));
                let lz = (bz1 + 1).min(d - 1);
                if lx > 0 && lx < w - 1 && self.get(lx, 1, lz) == AIR {
                    self.set(lx, 0, lz, trim);
                    self.set(lx, 1, lz, trim);
                    self.set(lx, 2.min(h - 1), lz, light);
                }
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree"]) && d >= 24 {
            let tz = (bz0.saturating_sub(1)).max(0).min(d - 1);
            self.tree_at(0, (bz0 + bz1) / 2, 0, 4, 2, OAK_LEAVES, LOG);
            self.tree_at(w - 1, (bz0 + bz1) / 2, 0, 4, 2, OAK_LEAVES, LOG);
            let _ = tz;
        }
    }

    fn build_temple(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();
        let egipt = self.style.contains("egip") || self.style.contains("egypt")
            || self.has(&["obelisco", "obelisk", "faraon", "pharaoh"]);

        let base_h = (((h as f32 * 0.14) as i32).clamp(1, 4)).min((h - 6).max(1));
        // Estilóbato escalonado.
        for k in 0..base_h {
            let inset = k.min((w - 3) / 2).min((d - 3) / 2);
            self.fill(inset, k, inset, w - 1 - inset, k, d - 1 - inset, if k == base_h - 1 { trim } else { base });
        }
        let col_margin = ((base_h + 1).max(2)).min(3).min((w - 4) / 2).min((d - 4) / 2).max(1);
        let x0 = col_margin;
        let x1 = w - 1 - col_margin;
        let z0 = col_margin;
        let z1 = d - 1 - col_margin;
        if x1 <= x0 + 1 || z1 <= z0 + 1 {
            return;
        }
        let col_top = (((h as f32 * 0.62) as i32).max(base_h + 3)).min((h - 5).max(base_h + 3));
        let eave_y = (col_top + 1).min(h - 2);
        let peak_y = (h - 1).max(eave_y);
        let cth = if w >= 40 && d >= 30 { 2 } else { 1 };
        let xs: Vec<i32> = {
            let a = x0;
            let b = (x1 - cth + 1).max(a);
            let n = (((b - a) / 4) + 1).clamp(2, 12) as i32;
            if b <= a { vec![a] } else { (0..n).map(|i| a + i * (b - a) / (n - 1)).collect() }
        };
        let zs: Vec<i32> = {
            let a = z0;
            let b = (z1 - cth + 1).max(a);
            let n = (((b - a) / 4) + 1).clamp(2, 12) as i32;
            if b <= a { vec![a] } else { (0..n).map(|i| a + i * (b - a) / (n - 1)).collect() }
        };
        // Cella interior.
        let cella_inset = 5.min(((x1 - x0) / 3).max(2));
        let ix0 = (x0 + cella_inset).min(x1 - 1);
        let ix1 = (x1 - cella_inset).max(ix0 + 1).min(x1 - 1);
        let iz0 = (z0 + cella_inset).min(z1 - 1);
        let iz1 = (z1 - cella_inset).max(iz0 + 1).min(z1 - 1);
        let cella_top = (col_top - 1).max(base_h + 2);
        self.fill(ix0, base_h, iz0, ix1, base_h, iz1, floor);
        for y in base_h..=cella_top {
            for z in iz0..=iz1 {
                for x in ix0..=ix1 {
                    if x == ix0 || x == ix1 || z == iz0 || z == iz1 {
                        let b = if y == base_h || y == cella_top { trim } else { self.masonry(x, y, z) };
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Columnas perimetrales.
        let mut col_set: Vec<(i32, i32)> = Vec::new();
        for &x in &xs {
            col_set.push((x, zs[0]));
            col_set.push((x, *zs.last().unwrap()));
        }
        for &z in &zs {
            col_set.push((xs[0], z));
            col_set.push((*xs.last().unwrap(), z));
        }
        for (cx, cz) in col_set {
            for y in base_h..=col_top {
                let b = if y == base_h || y == col_top || y == col_top - 1 {
                    trim
                } else if y == base_h + 1 {
                    wall2
                } else {
                    wall
                };
                for dz in 0..cth {
                    for dx in 0..cth {
                        self.set(cx + dx, y, cz + dz, b);
                    }
                }
            }
            if col_top + 1 < h {
                for dz in 0..cth {
                    for dx in 0..cth {
                        self.set(cx + dx, col_top + 1, cz + dz, trim);
                    }
                }
            }
        }
        // Entablamento y friso.
        let ent_y = (col_top + 1).min(h - 2);
        for z in x0.min(z0)..=z1 {
            let _ = z;
            break;
        }
        for y in ent_y..=(ent_y + 1).min(h - 2).min(eave_y) {
            for z in z0..=z1 {
                for x in x0..=x1 {
                    let perimeter = x == x0 || x == x1 || z == z0 || z == z1;
                    let b = if y == ent_y {
                        trim
                    } else if perimeter && (x + z) % 3 == 0 {
                        accent
                    } else if perimeter {
                        wall2
                    } else {
                        wall
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Tejado a dos aguas con frontón.
        if peak_y > eave_y {
            let ridge_along_z = (z1 - z0) > (x1 - x0);
            self.gable_roof_with_gables(
                x0, z0, x1, z1, eave_y, peak_y, roof, wall, ridge_along_z,
            );
            if ridge_along_z {
                for z in z0..=z1 {
                    self.set(cxi, peak_y, z, accent);
                }
            } else {
                for x in x0..=x1 {
                    self.set(x, peak_y, czi, accent);
                }
            }
            // Emblema/acrotera en el frontón sur.
            let midx = (x0 + x1) / 2;
            for y in eave_y + 1..peak_y {
                let t = (y - eave_y) as f32 / (peak_y - eave_y).max(1) as f32;
                let half = ((x1 - x0) as f32 * 0.5 * (1.0 - t)) as i32;
                if half >= 1 {
                    let b = if (y - eave_y) % 2 == 0 { accent } else { trim };
                    self.set(midx, y, z1, b);
                }
            }
            // Acróteras en las esquinas y cumbre.
            if peak_y + 1 < h {
                self.set(midx, peak_y + 1, if ridge_along_z { z1 } else { czi }, accent);
            }
        }
        // Puerta de la cella.
        let door_h = ((cella_top - base_h + 1).max(2)).min(6);
        let door_half = ((ix1 - ix0) / 10).clamp(1, 2);
        for y in base_h..=base_h + door_h - 1 {
            for x in (midx_of(ix0, ix1) - door_half)..=(midx_of(ix0, ix1) + door_half) {
                self.set(x, y, iz1, if y + 1 == base_h + door_h { trim } else { accent });
            }
        }
        if base_h + door_h < h {
            self.set(midx_of(ix0, ix1), base_h + door_h, iz1, light);
        }
        // Detalles: obeliscos (egipcio), jardín, luces.
        if egipt && d >= 18 {
            for sx in [-1, 1] {
                let ox = cxi + sx * ((x1 - x0) / 2 - 1).max(2);
                let oz = (z1 + 1).min(d - 1);
                if ox > 0 && ox < w - 1 {
                    for y in 0..=((h as f32 * 0.45) as i32).min(h - 2) {
                        self.set(ox, y, oz, trim);
                    }
                    self.set(ox, ((h as f32 * 0.45) as i32).min(h - 2), oz, accent);
                    if ((h as f32 * 0.45) as i32) + 1 < h {
                        self.set(ox, ((h as f32 * 0.45) as i32) + 1, oz, accent);
                    }
                }
            }
        }
        if self.has(&["luz", "luces", "light", "lights"]) {
            let lx = (ix0 - 1).max(0);
            let lz = (iz1 + 1).min(d - 1);
            self.set(lx, base_h, lz, trim);
            self.set(lx, base_h + 1, lz, light);
        }
        if self.has(&["jardin", "garden", "arbol", "tree"]) && w >= 24 && d >= 20 {
            self.tree_at(0, d / 2, base_h - 1, 3, 2, OAK_LEAVES, LOG);
            self.tree_at(w - 1, d / 2, base_h - 1, 3, 2, OAK_LEAVES, LOG);
        }
    }

    fn build_pyramid(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let light = self.pal.light;
        let base = self.pal.base;
        let czi = self.czi();
        let m = if w >= 20 && d >= 16 { 2 } else { 1 };
        let x0 = m;
        let x1 = w - 1 - m;
        let z0 = m;
        let z1 = d - 1 - m;
        if x1 <= x0 + 2 || z1 <= z0 + 2 {
            return;
        }
        let bw = x1 - x0 + 1;
        let bd = z1 - z0 + 1;
        let stepped = self.has(&["escalon", "stepped", "zigurat", "ziggurat", "terraza"]);
        let step_h = ((h / 6) as i32).clamp(2, 8);
        let shell = if bw >= 12 && bd >= 12 { 2 } else { 1 };

        // Plaza perimetral y camino de acceso.
        for z in 0..d {
            for x in 0..w {
                let outside = x < x0 || x > x1 || z < z0 || z > z1;
                if outside {
                    let edge = x == 0 || x == w - 1 || z == 0 || z == d - 1;
                    let b = if edge {
                        if (x + z) % 3 == 0 { trim } else { base }
                    } else if (x + z) % 5 == 0 {
                        wall2
                    } else {
                        floor
                    };
                    self.set(x, 0, z, b);
                }
            }
        }

        let max_y = h - 1;
        let door_half = ((bw / 10) as i32).clamp(1, 3);
        let door_h = ((h as f32 * 0.24) as i32).clamp(3, 8);
        let inset_at = |y: i32| -> (i32, i32) {
            let mut yq = y;
            if stepped {
                yq = (y / step_h) * step_h;
            }
            let t = (yq as f32 / max_y.max(1) as f32).clamp(0.0, 1.0);
            let ix = ((bw as f32 * 0.5 - 0.5) * t).round() as i32;
            let iz = ((bd as f32 * 0.5 - 0.5) * t).round() as i32;
            (ix.min((bw - 1) / 2), iz.min((bd - 1) / 2))
        };

        for y in 0..=max_y {
            let (ix, iz) = inset_at(y);
            let xa = x0 + ix;
            let xb = x1 - ix;
            let za = z0 + iz;
            let zb = z1 - iz;
            if xa > xb || za > zb {
                continue;
            }
            let small = xb - xa + 1 <= shell * 2 + 1 || zb - za + 1 <= shell * 2 + 1;
            for z in za..=zb {
                for x in xa..=xb {
                    let edge = x < xa + shell || x > xb - shell || z < za + shell || z > zb - shell;
                    if small || edge {
                        let b = if y >= max_y - 1 {
                            accent
                        } else if y == 0 {
                            base
                        } else if (y / 8) % 2 == 0 {
                            self.masonry(x, y, z)
                        } else if (x + z + y) % 7 == 0 && wall2 != wall {
                            wall2
                        } else {
                            self.masonry(x, y, z)
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Entrada monumental en la cara sur.
        let ex = (x0 + x1) / 2;
        for y in 0..=door_h {
            let (_ix, iz) = inset_at(y.min(max_y));
            let zb = z1 - iz;
            if y < door_h {
                for x in (ex - door_half)..=(ex + door_half) {
                    for depth in 0..3 {
                        let b = if depth == 2 {
                            if y < 1 { base } else { accent }
                        } else {
                            AIR
                        };
                        self.set(x, y, zb - depth, b);
                    }
                }
            } else {
                for x in (ex - door_half - 1)..=(ex + door_half + 1) {
                    self.set(x, y, zb, trim);
                }
            }
            if y >= 1 {
                for sx in [-1, 1] {
                    self.set(ex + sx * (door_half + 1), y, zb, trim);
                }
            }
        }
        // Lintel extra y luces flanqueando la entrada.
        let (_ix0, iz0) = inset_at(door_h.min(max_y));
        let zface_base = z1 - iz0;
        if door_h + 1 < h {
            for x in (ex - door_half - 2)..=(ex + door_half + 2) {
                self.set(x, door_h + 1, zface_base, accent);
            }
        }
        for sx in [-1, 1] {
            let lx = ex + sx * (door_half + 2);
            let lz = (zface_base + 1).min(d - 1);
            if lx >= 0 && lx < w {
                self.set(lx, 1, lz, trim);
                self.set(lx, 2.min(h - 1), lz, light);
                self.set(lx, 0, lz, trim);
            }
        }
        // Camino hasta el borde sur.
        for z in (z1 + 1)..d {
            for x in (ex - door_half - 1).max(0)..=(ex + door_half + 1).min(w - 1) {
                self.set(x, 0, z, if z % 2 == 0 { trim } else { base });
            }
        }
        // Obeliscos y palmeras/jardín delantero.
        let have_obelisk = self.has(&["obelisco", "obelisk", "faraon", "pharaoh", "egip", "egypt"]);
        if have_obelisk && m >= 1 && h >= 16 {
            let oh = ((h as f32 * 0.35) as i32).clamp(4, h - 4);
            for sx in [-1, 1] {
                let ox = ex + sx * ((door_half + 3).max(bw / 4));
                let oz = d - 1 - if m >= 2 { 0 } else { 0 };
                if ox > 0 && ox < w - 1 && oz > z1 {
                    for y in 0..oh {
                        let b = if y == oh - 1 { accent } else if y >= oh - 3 { trim } else { wall };
                        self.set(ox, y, oz, b);
                    }
                }
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree", "palmera", "oasis"]) && w >= 20 && d >= 16 {
            let corners = [(0, 0), (w - 1, 0), (0, d - 1), (w - 1, d - 1)];
            for &(tx, tz) in &corners {
                if tx == ex && tz > z1 {
                    continue;
                }
                if self.get(tx, 0, tz) != AIR && (tx == 0 || tx == w - 1) {
                    let trunk = 6;
                    self.tree_at(tx, tz, 0, 4, 2, OAK_LEAVES, trunk);
                }
            }
            let _ = czi;
        }
    }

    fn build_windmill(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let wood = self.pal.wood;
        let cx = self.cx();
        let cz = self.cz();
        let ix = (cx - 0.5).round() as i32;
        let iz = (cz - 0.5).round() as i32;
        let r0 = (w.min(d) as f32 * 0.34).clamp(2.0, 8.5);
        let r1 = (r0 * 0.70).max(1.6);
        let body_top = (((h as f32 * 0.60) as i32).max(4)).min((h - 5).max(4));
        let r_at = |y: i32| -> f32 {
            let t = (y as f32 / body_top.max(1) as f32).clamp(0.0, 1.0);
            r0 + (r1 - r0) * t
        };
        // Base y cuerpo troncocónico con franjas de entramado.
        for y in 0..=1.min(body_top) {
            self.disc(cx, cz, (r0 + 0.4).min(w.min(d) as f32 * 0.5 - 0.1), y, base);
        }
        for y in 2..=body_top {
            let r = r_at(y);
            let b = if y == body_top || y == body_top - 1 || (y - 2) % 8 == 0 {
                trim
            } else if wall2 != wall && (y - 2) % 16 == 8 {
                wall2
            } else {
                wall
            };
            self.disc(cx, cz, r, y, b);
        }
        // Puerta sur.
        let door_h = ((body_top as f32 * 0.18) as i32).clamp(2, 4);
        let face_z = (cz + r0 - 0.7).floor() as i32;
        for y in 2..=door_h + 2 {
            for dx in [-1, 0].iter().take(if r0 >= 4.0 { 2 } else { 1 }) {
                let x = ix + dx;
                let b = if y >= door_h + 1 { trim } else { AIR };
                self.set(x, y, face_z, b);
                self.set(x, y, face_z - 1, if y < door_h + 1 { AIR } else { trim });
            }
        }
        // Ventanas.
        let step = (body_top / 4).clamp(5, 8);
        let mut wy = door_h + 5;
        while wy + 1 < body_top - 2 {
            let off = (r_at(wy) - 0.9).floor().max(1.0) as i32;
            for dy in 0..2 {
                self.set(ix, wy + dy, iz + off, glass);
                self.set(ix, wy + dy, iz - off, glass);
                self.set(ix + off, wy + dy, iz, glass);
                self.set(ix - off, wy + dy, iz, glass);
            }
            wy += step;
        }
        // Capota cónica y veleta.
        let cap_base = (body_top + 1).min(h - 1);
        let cap_avail = (h - 1 - cap_base).max(0);
        let cap_h = if cap_avail > 0 {
            cap_avail.min(((r1 + 0.8) * 2.0).round() as i32).max(2).min(cap_avail)
        } else {
            0
        };
        if cap_h > 0 {
            self.disc(cx, cz, r1 + 0.75, cap_base, trim);
            self.cone(cx, cz, r1 + 1.05, cap_base + 1, cap_h, roof);
            let top = (cap_base + cap_h).min(h - 1);
            self.set(ix, top, iz, accent);
            if top + 1 < h {
                self.set(ix, top + 1, iz, light);
            }
        }
        // Aspas de molino en el plano frontal (4 brazos con velas).
        let hub_y = ((body_top as f32 * 0.86) as i32).max(3).min(body_top - 1);
        let z_blade = ((cz + r_at(hub_y) - 0.1).floor() as i32 + 1).min(d - 1);
        let max_len = (((w.min(d) as f32 * 0.5 - 1.0) / 0.7071) as i32)
            .min((hub_y - 1).max(2))
            .min((h - 2 - hub_y).max(2))
            .max(3);
        for dx in -1..=1 {
            for dy in -1..=1 {
                self.set(ix + dx, hub_y + dy, z_blade, if dx == 0 && dy == 0 { accent } else { trim });
            }
        }
        let cloth = if accent == wall { WHITE_WOOL } else { accent };
        let arms: [(i32, i32); 4] = [(1, 1), (-1, 1), (-1, -1), (1, -1)];
        for &(adx, ady) in &arms {
            // Travesaño perpendicular en sentido horario.
            let pdx = -ady;
            let pdy = adx;
            for t in 2..=max_len {
                let x = ix + adx * t;
                let y = hub_y + ady * t;
                self.set(x, y, z_blade, if t % 5 == 0 { trim } else { wood });
                if t >= 3 {
                    for off in 1..=2 {
                        let px = x + pdx * off;
                        let py = y + pdy * off;
                        let b = if t % 4 == 0 && off == 1 { trim } else { cloth };
                        self.set(px, py, z_blade, b);
                    }
                }
            }
            // Punta del aspa.
            let tx = ix + adx * max_len;
            let ty = hub_y + ady * max_len;
            self.set(tx, ty, z_blade, trim);
        }
        // Camino, farol y detalles.
        for z in face_z + 1..d {
            for x in (ix - 1)..=(ix + 1) {
                if self.get(x, 0, z) == AIR {
                    self.set(x, 0, z, if (x + z) % 4 == 0 { base } else { floor });
                }
            }
        }
        if door_h + 3 < h {
            self.set((ix - 2).max(0), 3.min(h - 1), face_z + 1, trim);
            self.set((ix - 2).max(0), 4.min(h - 1), face_z + 1, light);
        }
        let garden = self.has(&["jardin", "garden", "arbol", "tree", "parque"]);
        if garden && w >= 16 && d >= 16 {
            self.tree_at(0, 0, 0, 4, 2, OAK_LEAVES, LOG);
            self.tree_at(w - 1, 0, 0, 4, 2, OAK_LEAVES, LOG);
        }
        if self.has(&["valla", "cerca", "fence"]) {
            for z in 0..d {
                for x in 0..w {
                    if x == 0 || x == w - 1 || z == 0 || z == d - 1 {
                        if !(z >= d - 2 && (x - ix).abs() <= 2) {
                            self.set(x, 0, z, FENCE);
                        }
                    }
                }
            }
        }
    }

    fn build_bridge(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let wood = self.pal.wood;
        let cxi = self.cxi();
        let czi = self.czi();
        let modern = self.style.contains("modern") || self.style.contains("futur")
            || self.has(&["moderno", "modern", "acero", "hormigon"]);
        let want_towers = self.has(&["torre", "tower", "puerta", "gatehouse", "castillo", "portal"]);
        let deck_y = if want_towers && h >= 20 {
            ((h - 12) as i32).max(4).min(h - 8)
        } else {
            ((h - 6) as i32).max(3).min(h - 1)
        };
        let deck_half = ((d as f32 * 0.20).round() as i32)
            .clamp(1, 4)
            .min((d - 2) / 2)
            .max(1);
        let z0 = (czi - deck_half).max(0);
        let z1 = (czi + deck_half).min(d - 1);
        if z1 <= z0 {
            return;
        }
        let deck = if modern { wall } else { wood };
        let side_block = if modern { wall } else { wood };

        // Agua bajo el puente si se pide un río.
        if self.has(&["agua", "water", "rio", "river", "canal"]) {
            let wh = 1.min(deck_y - 1).max(0);
            for y in 0..=wh {
                self.fill(0, y, 0, w - 1, y, d - 1, WATER);
            }
        }

        // Pilares.
        let n_spans = ((w as f32 / 18.0).round() as i32).clamp(1, 6);
        let ph = if w >= 44 { 1 } else { 0 };
        let mut piers: Vec<i32> = Vec::new();
        for i in 0..=n_spans {
            piers.push(i * (w - 1) / n_spans);
        }
        for &pc in &piers {
            let px0 = (pc - ph).max(0);
            let px1 = (pc + ph).min(w - 1);
            let pz0 = (z0 - if ph > 0 { 1 } else { 0 }).max(0);
            let pz1 = (z1 + if ph > 0 { 1 } else { 0 }).min(d - 1);
            for y in 0..=deck_y - 1 {
                for z in pz0..=pz1 {
                    for x in px0..=px1 {
                        let b = if y <= 1 {
                            base
                        } else if y == deck_y - 2 || y == deck_y - 3 {
                            trim
                        } else {
                            self.masonry(x, y, z)
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
        }

        // Arcos laterales entre pilares (delgados, en los bordes del tablero).
        let spring_y = (deck_y / 5).clamp(1, 4);
        let arch_rise = (deck_y - 3 - spring_y).max(1);
        for span in 0..piers.len().saturating_sub(1) {
            let p_l = piers[span];
            let p_r = piers[span + 1];
            let xa = (p_l + ph + 1).min(w - 1);
            let xb = (p_r - ph - 1).max(xa);
            let half = ((p_r - p_l) as f32 * 0.5 - ph as f32 - 0.5).max(1.0);
            let mid = (p_l + p_r) as f32 * 0.5;
            for x in xa..=xb {
                let t = ((x as f32 - mid) / half).clamp(-1.0, 1.0);
                let open_top = spring_y
                    + ((arch_rise as f32) * (1.0 - t * t).max(0.0).sqrt()).round() as i32;
                for y in open_top.min(deck_y - 2)..=deck_y - 2 {
                    for z in [z0, z1] {
                        let b = if y == open_top.min(deck_y - 2) {
                            trim
                        } else if modern {
                            wall
                        } else {
                            self.masonry(x, y, z)
                        };
                        if self.get(x, y, z) == AIR {
                            self.set(x, y, z, b);
                        } else if y == open_top.min(deck_y - 2) {
                            self.set(x, y, z, b);
                        }
                    }
                }
            }
        }

        // Tablero de dos capas.
        for y in (deck_y - 1)..=deck_y {
            for z in z0..=z1 {
                for x in 0..w {
                    let edge = z == z0 || z == z1;
                    let b = if y == deck_y {
                        if edge {
                            trim
                        } else if modern && x % 6 == 0 {
                            trim
                        } else {
                            deck
                        }
                    } else {
                        side_block
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Barandillas con postes, barrotes y pasamanos.
        if deck_y + 1 < h {
            for z in [z0, z1] {
                for x in 0..w {
                    let b = if x % 4 == 0 {
                        trim
                    } else if x % 4 == 2 {
                        if modern { iron_or_fence(trim) } else { FENCE }
                    } else {
                        AIR
                    };
                    if b != AIR {
                        self.set(x, deck_y + 1, z, b);
                    }
                    if deck_y + 2 < h {
                        self.set(x, deck_y + 2, z, if x % 4 == 0 { trim } else { wall });
                    }
                }
            }
        }
        // Faroles.
        if self.has(&["luz", "luces", "light", "lights", "farol", "faroles"]) {
            let ly = (deck_y + 3).min(h - 1);
            for z in [z0, z1] {
                let mut x = 4usize as i32;
                while x < w - 2 {
                    self.set(x, deck_y + 1, z, trim);
                    if ly > deck_y + 1 && ly - 1 < h {
                        self.set(x, ly - 1, z, trim);
                        self.set(x, ly, z, light);
                    }
                    x += 10;
                }
            }
        }
        // Portales/torres en los extremos.
        if want_towers && h >= 20 {
            let tw = ((w.min(d) as f32 * 0.16) as i32).clamp(4, 8).min(d - 2);
            let tz0 = (czi - tw / 2).max(0);
            let tz1 = (tz0 + tw - 1).min(d - 1);
            let passage_top = (deck_y + 4).min(h - 3);
            let ttop = (passage_top + 2).min(h - 2);
            let roofs: Vec<i32> = vec![0, (w - tw).max(0)];
            for &tx0 in &roofs {
                let tx1 = (tx0 + tw - 1).min(w - 1);
                for y in 0..=ttop {
                    for z in tz0..=tz1 {
                        for x in tx0..=tx1 {
                            let ring = x == tx0 || x == tx1 || z == tz0 || z == tz1;
                            if !ring && tw > 3 {
                                continue;
                            }
                            let b = if y <= 1 {
                                base
                            } else if y == ttop || y == ttop - 1 || y % 8 == 0 {
                                trim
                            } else {
                                self.masonry(x, y, z)
                            };
                            self.set(x, y, z, b);
                        }
                    }
                }
                // Hueco de paso por el portal.
                for y in (deck_y + 1)..=passage_top {
                    for z in (z0 + 1).min(z1)..=z1.saturating_sub(1).max(z0 + 1) {
                        for x in tx0..=tx1 {
                            self.set(x, y, z, AIR);
                        }
                    }
                }
                // Ventanas.
                for wy in [3, (ttop / 2).max(4)] {
                    if wy + 1 < passage_top && tw >= 4 {
                        self.set(tx0, wy, tz0 + 1, glass);
                        self.set(tx0, wy + 1, tz0 + 1, glass);
                        self.set(tx1, wy, tz1 - 1, glass);
                        self.set(tx1, wy + 1, tz1 - 1, glass);
                    }
                }
                // Almenas y tejado piramidal.
                if ttop + 1 < h {
                    for z in tz0..=tz1 {
                        for x in tx0..=tx1 {
                            if x == tx0 || x == tx1 || z == tz0 || z == tz1 {
                                self.set(x, ttop + 1, z, if (x + z) % 2 == 0 { wall } else { trim });
                            }
                        }
                    }
                }
                let rb = (ttop + 2).min(h - 1);
                let avail = (h - 1 - rb).max(0);
                if avail > 0 {
                    let half = (tw as f32) * 0.5;
                    let mcx = (tx0 + tx1 + 1) as f32 * 0.5;
                    let mcz = (tz0 + tz1 + 1) as f32 * 0.5;
                    let rh = avail.min(((tw as f32 * 0.9) as i32).max(2));
                    self.hip_roof(mcx, mcz, half, half, rb, rh, wall, accent);
                    if self.has(&["flag", "bandera"]) && rb + rh + 2 < h {
                        let mxi = (tx0 + tx1) / 2;
                        let mzi = (tz0 + tz1) / 2;
                        self.flag(mxi, rb + rh, mzi, 2, accent);
                    }
                }
            }
        }
        // Banderolas en pilares extremos.
        if self.has(&["bandera", "flags", "banderola"]) && !want_towers && deck_y + 4 < h {
            for &pc in [piers[0], *piers.last().unwrap()].iter() {
                let fx = pc.clamp(1, w - 2);
                let fz = czi;
                self.flag(fx, deck_y + 2, fz, 3.min(h - 3 - deck_y).max(1), accent);
            }
        }
        let _ = cxi;
        let _ = floor;
    }

    fn build_ship(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let wood = self.pal.wood;
        let cxi = self.cxi();
        let cx = self.cx();
        let deck_y = (((h as f32 * 0.38) as i32).clamp(3, (h - 8).max(3))).min(h - 6);
        let max_half = (w as f32 * 0.5 - 1.3).max(1.2);
        let hull_h = deck_y.max(2);
        let shell = (max_half * 0.24).clamp(1.2, 2.4);

        let half_at = |z: i32, y: i32| -> f32 {
            let t = (z as f32 / (d - 1).max(1) as f32).clamp(0.0, 1.0);
            let f = if t < 0.32 {
                0.55 + 0.45 * (t / 0.32)
            } else if t < 0.58 {
                1.0
            } else {
                let u = (t - 0.58) / 0.42;
                0.12 + 0.88 * (1.0 - u.clamp(0.0, 1.0)).powf(0.72)
            };
            let vy = 0.50 + 0.50 * (y as f32 / hull_h.max(1) as f32).clamp(0.0, 1.0);
            max_half * f * vy
        };

        // Casco: quilla, forro, borda y cubierta.
        for z in 0..d {
            for y in 0..=deck_y.min(h - 1) {
                let half = half_at(z, y);
                if half < 0.45 {
                    continue;
                }
                for x in 0..w {
                    let dx = (x as f32 + 0.5 - cx).abs();
                    if dx > half + 0.12 {
                        continue;
                    }
                    if y == deck_y {
                        let b = if dx > half - 1.0 { trim } else { floor };
                        self.set(x, y, z, b);
                    } else if y >= deck_y - 1 && dx > half - 1.0 {
                        self.set(x, y, z, trim);
                    } else if dx >= (half - shell).max(0.0) || y == 0 {
                        let b = if y == 0 {
                            base
                        } else if y == 1 || y == 2 {
                            trim
                        } else if (y + 2) % 7 == 0 && wall2 != wall {
                            wall2
                        } else if deck_y >= 8 && y == deck_y - 3 {
                            accent
                        } else {
                            wall
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Barandilla/borda con huecos y vidrieras (portillas).
        if deck_y + 1 < h {
            for z in 0..d {
                let half = half_at(z, deck_y);
                for x in 0..w {
                    let dx = (x as f32 + 0.5 - cx).abs();
                    if dx <= half + 0.1 && dx >= half - 0.9 {
                        let b = if z % 7 == 3 {
                            AIR
                        } else if z % 3 == 0 {
                            trim
                        } else if deck_y > 8 && z % 3 == 1 {
                            FENCE
                        } else {
                            trim
                        };
                        if b != AIR {
                            self.set(x, deck_y + 1, z, b);
                        }
                    }
                }
            }
        }
        // Portillas de vidrio en los costados.
        if deck_y >= 7 {
            let py = ((deck_y as f32 * 0.55) as i32).max(2);
            for z in (2..d - 2).step_by(6) {
                let half = half_at(z, py);
                let xl = (cx - half).floor() as i32;
                let xr = (cx + half).ceil() as i32;
                if xl >= 0 && xl < w {
                    self.set(xl, py, z, glass);
                    self.set(xl, py + 1, z, glass);
                }
                if xr >= 0 && xr < w {
                    self.set(xr, py, z, glass);
                    self.set(xr, py + 1, z, glass);
                }
            }
        }
        // Cámara de popa (castillo de popa).
        let cab_w = (w / 4).clamp(3, 8);
        let cab_z0 = 1.min(d - 1);
        let cab_z1 = (d / 6).clamp(cab_z0 + 1, d - 2);
        let cab_h = ((deck_y as f32 * 0.42) as i32).clamp(2, 6).min(h - 2 - deck_y);
        if cab_h >= 1 {
            let cx0 = (cxi - cab_w / 2).max(1);
            let cx1 = (cxi + cab_w / 2).min(w - 2);
            let cy0 = (deck_y + 1).min(h - 1);
            let cy1 = (deck_y + cab_h).min(h - 1);
            for y in cy0..=cy1 {
                for z in cab_z0..=cab_z1 {
                    for x in cx0..=cx1 {
                        let ring = x == cx0 || x == cx1 || z == cab_z0 || z == cab_z1 || y == cy1;
                        if !ring {
                            continue;
                        }
                        let b = if y == cy1 {
                            roof
                        } else if x == cx0 || x == cx1 || z == cab_z0 || z == cab_z1 {
                            if y == cy0 || y == cy0 + 1 {
                                if y + 1 == cy0 && z == cab_z1 {
                                    trim
                                } else {
                                    wall
                                }
                            } else {
                                trim
                            }
                        } else {
                            wall
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
            // Ventanas y puerta de la cabina.
            let wy = (cy0 + cy1) / 2;
            if wy < cy1 {
                for x in (cx0 + 1..cx1).step_by(2) {
                    self.set(x, wy, cab_z1, glass);
                    self.set(x, wy, cab_z0, glass);
                }
                self.set(cx0, wy, (cab_z0 + cab_z1) / 2, glass);
                self.set(cx1, wy, (cab_z0 + cab_z1) / 2, glass);
            }
            if cy0 + 1 < cy1 {
                self.set(cxi, cy0 + 1, cab_z1, trim);
            }
            if cy1 + 1 < h {
                self.set(cxi, cy1 + 1, (cab_z0 + cab_z1) / 2, light);
            }
        }
        // Mástiles, vergas y velas.
        let n_masts = if d >= 44 { 3 } else if d >= 22 { 2 } else { 1 };
        let mast_fracs: &[f32] = match n_masts {
            3 => &[0.27, 0.52, 0.77],
            2 => &[0.33, 0.64],
            _ => &[0.5],
        };
        let mast_top = (h - 3).max(deck_y + 2).min(h - 1);
        let sail_block = roof;
        let sail_stripe = accent;
        let base_mast_mid = (deck_y + mast_top) / 2;
        for (mi, &frac) in mast_fracs.iter().enumerate() {
            let mz = ((d as f32 - 1.0) * frac).round() as i32;
            let mz = mz.clamp(cab_z1 + 2, d - 2).min(d - 1);
            // Palo.
            for y in (deck_y + 1)..=mast_top {
                self.set(cxi, y, mz, if y == mast_top { accent } else { trim });
                if w >= 36 && y < mast_top - 1 {
                    self.set(cxi + 1, y, mz, trim);
                }
            }
            // Mástil de mesana más corto.
            let top_y = if mi == 0 && n_masts >= 2 {
                ((mast_top as f32 * 0.82) as i32).max(deck_y + 3)
            } else {
                mast_top
            };
            let span_h = (top_y - deck_y - 2).max(0);
            if span_h >= 3 {
                let n_sails = if span_h >= 12 && w >= 18 { 2 } else { 1 };
                for si in 0..n_sails {
                    let seg_h = span_h / n_sails;
                    let y0 = deck_y + 2 + si * seg_h;
                    let y1 = (y0 + seg_h - 1).min(top_y - 1);
                    if y1 - y0 < 2 {
                        continue;
                    }
                    let mid = (y0 + y1) as f32 * 0.5;
                    let hh = ((y1 - y0) as f32 * 0.5).max(1.0);
                    let sail_half = (max_half * 0.82)
                        .min((w as f32 * 0.5 - 2.0).max(2.0))
                        .min(8.5);
                    let zs = (mz + 1).min(d - 1).max(0);
                    for y in y0..=y1 {
                        let u = (y as f32 - mid) / (hh + 0.8);
                        let half = (sail_half * (1.0 - (u * u).min(1.0)).sqrt()).max(0.6);
                        for x in 0..w {
                            let dx = (x as f32 + 0.5 - cx).abs();
                            if dx <= half + 0.1 {
                                let b = if y == y0 + (y1 - y0) / 3 { sail_stripe } else { sail_block };
                                if self.get(x, y, zs) == AIR {
                                    self.set(x, y, zs, b);
                                }
                            }
                        }
                    }
                    // Vergas horizontales.
                    let yard_half = (sail_half + 1.0).min((w as f32 * 0.5 - 1.0).max(1.0));
                    for y in [y0.saturating_sub(1), y1 + 1] {
                        if y <= deck_y || y >= h {
                            continue;
                        }
                        for x in 0..w {
                            let dx = (x as f32 + 0.5 - cx).abs();
                            if dx <= yard_half {
                                self.set(x, y, mz, trim);
                            }
                        }
                    }
                    // Paño/cuadra decorativa.
                    let _ = si;
                }
            }
            // Banderín en el palo mayor (o en el primero).
            if mi == 0 {
                let pole = (h - 1 - (mast_top - 1)).max(0).min(2);
                if pole >= 1 && mast_top + 1 < h {
                    self.flag(cxi, mast_top, mz, pole.max(2).min(h - 1 - mast_top).max(1), accent);
                }
            }
            let _ = base_mast_mid;
        }
        // Bauprés en la proa.
        if d >= 18 && h > deck_y + 4 {
            for k in 0..3 {
                let z = (d - 4 + k).clamp(0, d - 1);
                let y = (deck_y + 2 + k).min(h - 1);
                self.set(cxi, y, z, trim);
            }
        }
        // Faroles de cubierta y luces.
        if self.has(&["luz", "luces", "light", "lights", "farol"]) || true {
            for z in [cab_z1 + 1, (d * 2 / 3).min(d - 1)].iter() {
                let z = *z;
                let half = half_at(z, deck_y);
                for x in 0..w {
                    let dx = (x as f32 + 0.5 - cx).abs();
                    if dx <= half + 0.1 && dx >= half - 0.9 && self.get(x, deck_y + 1, z) == AIR {
                        self.set(x, deck_y + 1, z, trim);
                        if deck_y + 2 < h {
                            self.set(x, deck_y + 2, z, light);
                        }
                    }
                }
            }
        }
        let _ = wood;
        let _ = glass;
    }

    fn build_tree(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let leaf = self.pal.wall;
        let leaf2 = if self.pal.wall2 != leaf { self.pal.wall2 } else { GREEN_WOOL };
        let accent = self.pal.accent;
        let roof = self.pal.roof;
        let trim = self.pal.trim;
        let light = self.pal.light;
        let wood = self.pal.wood;
        let cxi = self.cxi();
        let czi = self.czi();
        let cx = self.cx();
        let cz = self.cz();
        let trunk_block = if trim != leaf { trim } else { wood };
        let r0 = ((w.min(d) as f32 * 0.10).clamp(1.2, 4.0)).max(1.2);
        let trunk_top = (((h as f32 * 0.60) as i32).max(4)).min(h - 3);
        // Raíces.
        for k in 0..=2i32 {
            let r = r0 + (2.0 - k as f32 * 0.7);
            self.disc(cx, cz, r, k, trunk_block);
        }
        let mut root_dirs: Vec<(f32, f32)> = Vec::new();
        for i in 0..5 {
            let a = i as f32 * std::f32::consts::TAU / 5.0 + (self.hash(1, 2, 3, 0x7007) & 255) as f32 / 255.0;
            root_dirs.push((a.cos(), a.sin()));
        }
        for &(rx, rz) in &root_dirs {
            let len = (r0 + 2.5) as i32;
            for t in 0..=len {
                let x = (cx + rx * t as f32) as i32;
                let z = (cz + rz * t as f32) as i32;
                let y = if t > len / 2 { 0 } else { 1 };
                self.set(x, y, z, trunk_block);
                if t < len / 2 && r0 >= 2.2 {
                    self.set(x, 0, z, trunk_block);
                }
            }
        }
        // Tronco con ensanchamiento en la base.
        for y in 0..=trunk_top.min(h - 1) {
            let t = y as f32 / trunk_top.max(1) as f32;
            let r = (r0 * (1.0 - 0.38 * t)).max(1.0);
            self.disc(cx, cz, r, y, trunk_block);
            if r0 >= 2.5 && (y % 7 == 0) {
                self.disc(cx, cz, r * 0.72, y, wood);
            }
        }
        // Ramas y copa.
        let canopy_base = (((h as f32 * 0.42) as i32).max(trunk_top - 2)).min(h - 4);
        let canopy_cy = ((canopy_base + h - 1) as f32 * 0.5) as i32;
        let ry = ((h - 1 - canopy_base) as f32 * 0.5).max(2.0);
        let rx = ((w as f32 * 0.34).max(2.5)).min(w as f32 * 0.5 - 0.5);
        let rz = ((d as f32 * 0.34).max(2.5)).min(d as f32 * 0.5 - 0.5);
        let mut tips: Vec<(f32, f32, i32)> = Vec::new();
        let branch_start = (trunk_top as f32 * 0.45) as i32;
        let nb = 5;
        for i in 0..nb {
            let a = i as f32 * std::f32::consts::TAU / nb as f32
                + (self.hash(7, i, 3, 0xB4A0) & 255) as f32 / 255.0 * 0.4;
            let len = ((rx * 0.8) as i32).clamp(3, 12);
            let by = branch_start + (i % 3) * 2;
            for t in 0..=len {
                let f = t as f32 / len.max(1) as f32;
                let x = (cx + a.cos() * f * len as f32) as i32;
                let z = (cz + a.sin() * f * len as f32) as i32;
                let y = (by + (f * 4.0) as i32).min(h - 2);
                self.set(x, y, z, trunk_block);
                if t > 0 && t < len - 1 && r0 >= 2.0 {
                    self.set(x, y + 1, z, trunk_block);
                }
            }
            let tx = cx + a.cos() * len as f32;
            let tz = cz + a.sin() * len as f32;
            tips.push((tx, tz, (by + 4).min(h - 2)));
        }
        let fruit = self.has(&["fruto", "fruta", "fruit", "flor", "flower", "manzana", "apple", "cerezo", "cherry", "bayas"]);
        let fruit_block = if accent != leaf { accent } else { ROSE };
        let leaf_block_at = |b: &Builder, x: i32, y: i32, z: i32| -> u8 {
            let hsh = b.hash(x, y, z, 0x1EAF);
            if fruit && hsh % 43 == 0 {
                return fruit_block;
            }
            if hsh % 29 == 0 && roof != leaf {
                roof
            } else if hsh % 7 == 0 {
                leaf2
            } else {
                leaf
            }
        };
        let blob = |b: &mut Builder, bx: f32, by: f32, bz: f32, brx: f32, bry: f32, brz: f32| {
            let x0 = (bx - brx).floor() as i32;
            let x1 = (bx + brx).ceil() as i32;
            let y0 = (by - bry).floor() as i32;
            let y1 = (by + bry).ceil() as i32;
            let z0 = (bz - brz).floor() as i32;
            let z1 = (bz + brz).ceil() as i32;
            for y in y0..=y1 {
                if y < 0 || y >= h {
                    continue;
                }
                for z in z0..=z1 {
                    if z < 0 || z >= d {
                        continue;
                    }
                    for x in x0..=x1 {
                        if x < 0 || x >= w {
                            continue;
                        }
                        let dx = (x as f32 + 0.5 - bx) / brx;
                        let dy = (y as f32 + 0.5 - by) / bry;
                        let dz = (z as f32 + 0.5 - bz) / brz;
                        let nd = dx * dx + dy * dy + dz * dz;
                        if nd > 1.0 {
                            continue;
                        }
                        // Borde irregular para que la copa no sea una esfera perfecta.
                        if nd > 0.78 && b.hash(x, y, z, 0xB0B1) % 4 == 0 {
                            continue;
                        }
                        let block = leaf_block_at(b, x, y, z);
                        if b.get(x, y, z) == AIR || b.get(x, y, z) == trunk_block {
                            b.set(x, y, z, block);
                        }
                    }
                }
            }
        };
        blob(self, cx, canopy_cy as f32, cz, rx, ry, rz);
        for (i, &(tx, tz, ty)) in tips.iter().enumerate() {
            let brx = (rx * 0.55).max(2.0);
            let bry = (ry * 0.52).max(2.0);
            let brz = (rz * 0.55).max(2.0);
            let oy = if i % 2 == 0 { 0.0 } else { -1.0 };
            blob(self, tx, ty as f32 + oy, tz, brx, bry, brz);
        }
        // Copa superior.
        let top_r = (rx * 0.55).min(5.0).max(1.5);
        blob(self, cx, (h - 2) as f32 - top_r * 0.2, cz, top_r, (ry * 0.55).max(1.5), (rz * 0.55).min(5.0).max(1.5));
        // Lucecitas / farolillos colgantes.
        if self.has(&["luz", "luces", "light", "lights", "farol", "farolillo", "luciernaga"]) {
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let rr = rx * 0.62;
                let lx = (cx + a.cos() * rr) as i32;
                let lz = (cz + a.sin() * rr) as i32;
                let ly = (canopy_cy - (ry * 0.55) as i32 - (i % 3)).max(2);
                self.set(lx, ly, lz, light);
                self.set(lx, ly + 1, lz, trim);
            }
        }
        // Casa del árbol opcional.
        if self.has(&["casa_arbol", "treehouse", "casa_en_el_arbol", "cabana"]) && trunk_top >= 8 {
            let py = (trunk_top - 3).max(4).min(h - 5);
            let pr = (r0 + 3.5).min(w as f32 * 0.5 - 1.0);
            for x in (cx - pr).floor() as i32..=(cx + pr).ceil() as i32 {
                for z in (cz - pr).floor() as i32..=(cz + pr).ceil() as i32 {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    if dx * dx + dz * dz <= pr * pr {
                        self.set(x, py, z, self.pal.floor);
                        if dx * dx + dz * dz >= (pr - 0.7) * (pr - 0.7) && (x + z) % 2 == 0 {
                            self.set(x, py + 1, z, FENCE);
                        }
                    }
                }
            }
            let hw = (w / 8).clamp(2, 4);
            let hx0 = (cxi - hw).max(1);
            let hx1 = (cxi + hw).min(w - 2);
            let hz0 = (czi - hw + 1).max(1);
            let hz1 = (czi + hw).min(d - 2);
            let hh = 4.min(h - 2 - (py + 1)).max(1);
            for y in py + 1..=py + hh {
                for z in hz0..=hz1 {
                    for x in hx0..=hx1 {
                        if x == hx0 || x == hx1 || z == hz0 || z == hz1 || y == py + hh {
                            let b = if y == py + hh { roof } else if (x + y) % 5 == 0 { self.pal.glass } else { self.pal.wall2 };
                            self.set(x, y, z, b);
                        }
                    }
                }
            }
            if py + hh + 1 < h {
                self.set(cxi, py + hh + 1, czi, light);
            }
        }
    }

    fn build_figure(&mut self, robot: bool) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();

        let pedestal = if robot {
            (((h as f32 * 0.17) as i32).max(2)).min((h / 3).max(2))
        } else {
            (((h as f32 * 0.14) as i32).max(2)).min((h / 4).max(2))
        };
        let (pfrac_w, pfrac_d) = if robot { (0.68, 0.60) } else { (0.58, 0.52) };
        let pw = ((w as f32 * pfrac_w) as i32).clamp(4, w - 2).max(3).min(w);
        let pd = ((d as f32 * pfrac_d) as i32).clamp(4, d - 2).max(3).min(d);
        let px0 = (cxi - pw / 2).max(0);
        let px1 = (px0 + pw - 1).min(w - 1);
        let pz0 = (czi - pd / 2).max(0);
        let pz1 = (pz0 + pd - 1).min(d - 1);
        // Pedestal escalonado con placa.
        for y in 0..=pedestal {
            let inset = if y == 0 { 0 } else if y == 1 || y == pedestal { 1 } else { 1 };
            let (inset_y, block) = if pedestal >= 2 && y == 1 {
                (0, base)
            } else if y == pedestal || y == pedestal.saturating_sub(1) {
                (inset.max(if pedestal >= 3 { 1 } else { 0 }), trim)
            } else {
                (inset_y_default(y, pedestal), base)
            };
            self.fill(
                px0 + inset_y,
                y,
                pz0 + inset_y,
                (px1 - inset_y).max(px0 + inset_y),
                y,
                (pz1 - inset_y).max(pz0 + inset_y),
                block,
            );
        }
        let plq = if robot { accent } else { accent };
        let py_mid = (pedestal / 2).max(1);
        if pz1 >= pz0 + 2 {
            for x in (cxi - 1).max(px0 + 1)..=(cxi + 1).min(px1 - 1) {
                self.set(x, py_mid, pz1, plq);
                if pedestal >= 3 && py_mid + 1 < pedestal {
                    self.set(x, py_mid + 1, pz1, trim);
                }
            }
        }
        let fy0 = (pedestal + 1).min(h - 1);
        let top = h - 1;
        let fh = (top - fy0 + 1).max(1);
        if fh < 3 {
            return;
        }
        let is_obelisk = !robot
            && (self.has(&["obelisco", "obelisk", "aguja", "spire", "monolito"])
                || self.style.contains("obelisc"));
        if is_obelisk {
            let mut prev_w = 0.0f32;
            for y in fy0..=top {
                let t = (y - fy0) as f32 / (top - fy0).max(1) as f32;
                let half = ((w as f32 * 0.12) * (1.0 - t * 0.65)).max(0.5);
                let hz = ((d as f32 * 0.12) * (1.0 - t * 0.65)).max(0.5);
                let x0 = (cxi as f32 - half).round() as i32;
                let x1 = (cxi as f32 + half).round() as i32;
                let z0 = (czi as f32 - hz).round() as i32;
                let z1 = (czi as f32 + hz).round() as i32;
                let b = if y >= top - 1 { accent } else if (y - fy0) % 7 == 0 { wall2 } else { self.masonry(cxi, y, czi) };
                self.fill(x0, y, z0, x1, y, z1, b);
                prev_w = half;
            }
            if prev_w > 0.0 && top + 1 < h {
                self.set(cxi, top + 1, czi, light);
            }
            self.set(cxi, top, czi, accent);
            return;
        }
        let main = if robot { wall } else { self.masonry(cxi, fy0, czi) };
        let main = if main == AIR { wall } else { main };
        if robot {
            let legs_h = ((fh as f32 * 0.34) as i32).max(2).min(fh - 2);
            let torso_h = ((fh as f32 * 0.34) as i32).max(2).min((fh - legs_h).max(1));
            let head_h = ((fh as f32 * 0.22) as i32).max(2).min((fh - legs_h - torso_h - 1).max(1));
            let torso_w = ((w as f32 * 0.44) as i32).clamp(4, w - 2).max(3);
            let torso_d = ((d as f32 * 0.34) as i32).clamp(3, d - 2).max(2);
            let tx0 = (cxi - torso_w / 2).max(0);
            let tx1 = (tx0 + torso_w - 1).min(w - 1);
            let tz0 = (czi - torso_d / 2).max(0);
            let tz1 = (tz0 + torso_d - 1).min(d - 1);
            // Piernas.
            let leg_w = (torso_w / 3).max(1);
            let leg_gap = (torso_w / 4).max(1);
            let ly1 = (fy0 + legs_h - 1).min(top);
            for side in [-1, 1] {
                let lx = if side < 0 { tx0 } else { tx1 - leg_w + 1 };
                self.fill(lx, fy0, tz0, lx + leg_w - 1, ly1, tz1, main);
                // Botas y rodillas.
                self.fill(lx - (if side < 0 && lx > 0 { 1 } else { 0 }), fy0, tz0, lx + leg_w - 1 + (if side > 0 && lx + leg_w < w { 1 } else { 0 }), fy0 + 1.min(ly1 - fy0), tz1, trim);
                let ky = (fy0 + legs_h / 2).min(ly1);
                for z in tz0..=tz1 {
                    self.set(lx, ky, z, accent);
                    self.set(lx + leg_w - 1, ky, z, accent);
                }
            }
            let _ = leg_gap;
            // Torso.
            let ty0 = ly1 + 1;
            let ty1 = (ty0 + torso_h - 1).min(top);
            self.fill(tx0, ty0, tz0, tx1, ty1, tz1, main);
            // Placas, cintura y pecho luminoso.
            if ty1 > ty0 {
                for z in tz0..=tz1 {
                    self.set(tx0, ty0, z, trim);
                    self.set(tx1, ty0, z, trim);
                }
                let chest_y = ((ty0 + ty1) / 2).min(ty1);
                for x in (cxi - 1).max(tx0 + 1)..=(cxi + 1).min(tx1 - 1) {
                    self.set(x, chest_y, tz1, accent);
                    if chest_y + 1 <= ty1 {
                        self.set(x, chest_y + 1, tz1, glass);
                    }
                }
            }
            // Hombros y brazos.
            let arm_w = (torso_w / 4).max(1).min(3);
            let arm_h = ((fh as f32 * 0.34) as i32).max(2);
            let ay0 = (ty1.saturating_sub(1)).max(ty0);
            for side in [-1, 1] {
                let ax = if side < 0 { tx0 - arm_w } else { tx1 + 1 };
                let ax = ax.clamp(0, w - 1);
                let ax_end = (ax + arm_w - 1).min(w - 1);
                let arm_top = (ty1 + 1).min(top - arm_h).max(ay0);
                self.fill(ax, arm_top.saturating_sub(1), tz0, ax_end, arm_top, tz1, trim);
                let arm_bot = (arm_top.saturating_sub(arm_h)).max(0);
                self.fill(ax, arm_bot, tz0, ax_end, arm_top.saturating_sub(1), tz1, main);
                // Puño.
                self.fill(ax, arm_bot.saturating_sub(1), tz0, ax_end, arm_bot.saturating_sub(1), tz1, accent);
            }
            // Cuello y cabeza.
            let head_w = ((torso_w as f32 * 0.58) as i32).clamp(3, w - 2).max(2);
            let head_d = ((torso_d as f32 * 0.78) as i32).clamp(2, d - 2).max(2);
            let hx0 = (cxi - head_w / 2).max(0);
            let hx1 = (hx0 + head_w - 1).min(w - 1);
            let hz0 = (czi - head_d / 2).max(0);
            let hz1 = (hz0 + head_d - 1).min(d - 1);
            let hy0 = (ty1 + 2).min(top - head_h + 1).max(ty1 + 1);
            let hy1 = (hy0 + head_h - 1).min(top);
            if hy0 <= hy1 {
                self.fill(cxi - 1.min(cxi), ty1 + 1, czi - 1.min(czi), cxi + 1.min(w - 1 - cxi), (hy0 - 1).min(ty1 + 1), czi + 1.min(d - 1 - czi), trim);
                self.fill(hx0, hy0, hz0, hx1, hy1, hz1, trim);
                // Ojos luminosos en la cara sur (+Z).
                if hy1 > hy0 {
                    let ey = (hy0 + hy1) / 2;
                    self.set((cxi - 1).max(hx0), ey, hz1, light);
                    self.set((cxi + 1).min(hx1), ey, hz1, light);
                }
                // Antena.
                if hy1 + 2 <= top {
                    self.set(cxi, hy1 + 1, czi, trim);
                    self.set(cxi, hy1 + 2, czi, accent);
                    if hy1 + 3 <= top {
                        self.set(cxi, hy1 + 3, czi, light);
                    }
                }
                // Orejas/placas laterales.
                if hx0 > 0 {
                    self.set(hx0 - 1, (hy0 + hy1) / 2, (hz0 + hz1) / 2, accent);
                }
                if hx1 + 1 < w {
                    self.set(hx1 + 1, (hy0 + hy1) / 2, (hz0 + hz1) / 2, accent);
                }
            }
            // Moisés/mochila trasera.
            for y in ty0 + 1..=ty1.saturating_sub(1) {
                for x in tx0 + 1..=tx1.saturating_sub(1) {
                    self.set(x, y, tz0.saturating_sub(1), if y % 3 == 0 { accent } else { trim });
                }
            }
        } else {
            // Estatua humana clásica: túnica, torso, brazos, cabeza y atributo.
            let head_h = ((fh as f32 * 0.19) as i32).clamp(3, 6).min((fh / 3).max(2));
            let torso_h = ((fh as f32 * 0.27) as i32).clamp(2, (fh - head_h - 2).max(1));
            let robe_h = (fh - head_h - torso_h - 1).max(2);
            let base_w = ((w as f32 * 0.40) as i32).clamp(4, w - 5).max(4);
            let top_w = ((base_w as f32 * 0.74) as i32).max(3);
            let base_d = ((d as f32 * 0.24) as i32).clamp(3, d - 4).max(2);
            let top_d = ((base_d as f32 * 0.80) as i32).max(2);
            // Túnica con pliegues y dobladillo.
            let ry1 = (fy0 + robe_h - 1).min(top);
            let hd_at = |y: i32, fy0: i32, robe_h: i32, base_d: f32, top_d: f32| -> i32 {
                let t = ((y - fy0) as f32 / (robe_h.max(1) - 1).max(1) as f32).clamp(0.0, 1.0);
                ((base_d * 0.5) * (1.0 - t) + (top_d * 0.5) * t).round().max(1.0) as i32
            };
            for y in fy0..=ry1 {
                let t = (y - fy0) as f32 / (robe_h.max(1) - 1).max(1) as f32;
                let hw = ((base_w as f32 * 0.5) * (1.0 - t) + (top_w as f32 * 0.5) * t).round().max(1.0) as i32;
                let hd = hd_at(y, fy0, robe_h, base_d as f32, top_d as f32);
                let b = if y == fy0 || y == fy0 + 1 {
                    trim
                } else if wall2 != wall && (y - fy0) % 7 == 0 {
                    wall2
                } else {
                    wall
                };
                self.fill(cxi - hw, y, czi - hd, cxi + hw, y, czi + hd, b);
                // Pliegues verticales en la túnica.
                if y > fy0 + 1 && wall2 != wall {
                    for x in (cxi - hw + 1..=cxi + hw - 1).step_by(3) {
                        self.set(x, y, czi + hd, wall2);
                        self.set(x, y, czi - hd, wall2);
                    }
                }
            }
            // Torso y hombros.
            let ty0 = ry1 + 1;
            let ty1 = (ty0 + torso_h - 1).min(top);
            let tw_half = ((top_w as f32 * 0.5) as i32).clamp(2, 5);
            let td_half = ((top_d as f32 * 0.5) as i32).clamp(1, 4);
            self.fill(cxi - tw_half, ty0, czi - td_half, cxi + tw_half, ty1, czi + td_half, wall);
            // Cinturón, medallón y banda.
            for x in cxi - tw_half..=cxi + tw_half {
                self.set(x, ty0, czi + td_half, accent);
            }
            if ty1 > ty0 {
                let my = (ty0 + ty1) / 2;
                self.set(cxi, my, czi + td_half, accent);
                self.set(cxi, my + 1, czi + td_half, accent);
                for y in ty0 + 1..=ty1 {
                    let x = cxi - tw_half + ((ty1 - y) % (tw_half * 2 + 1).max(1)) as i32;
                    self.set(x, y, czi + td_half, if wall2 != wall { wall2 } else { accent });
                }
            }
            // Manto dorsal hasta media túnica.
            let cape_bottom = fy0 + robe_h / 3;
            for y in cape_bottom..=ty1 {
                let hd = if y <= ry1 {
                    hd_at(y, fy0, robe_h, base_d as f32, top_d as f32)
                } else {
                    td_half
                };
                for x in (cxi - 2).max(0)..=(cxi + 2).min(w - 1) {
                    let inside_torso = if y > ry1 {
                        (x - cxi).abs() <= tw_half
                    } else {
                        true
                    };
                    if inside_torso {
                        self.set(x, y, czi - hd, if y == ty1 || y == cape_bottom { accent } else { trim });
                    }
                }
            }
            // Brazos con manos.
            let arm_w = ((w as f32 * 0.085) as i32).clamp(1, 2);
            let arm_top = ty1;
            let arm_bot = (ty0.saturating_sub(robe_h / 5)).max(fy0);
            for side in [-1i32, 1] {
                let ax0 = if side < 0 { cxi - tw_half - arm_w } else { cxi + tw_half + 1 };
                let ax1 = ax0 + arm_w - 1;
                if ax1 < 0 || ax0 >= w {
                    continue;
                }
                let z0a = (czi - td_half + 1).max(0);
                let z1a = (czi + td_half - 1).min(d - 1);
                self.fill(ax0.max(0), arm_bot, z0a, ax1.min(w - 1), arm_top, z1a, trim);
                // Hombros/charreteras y puños.
                self.fill(ax0.max(0), arm_top, z0a, ax1.min(w - 1), arm_top, z1a, accent);
                self.fill(ax0.max(0), arm_bot, z0a, ax1.min(w - 1), arm_bot + 1.min(arm_top - arm_bot), z1a, wall2);
            }
            // Cuello y cabeza.
            let hy0 = (ty1 + 1).min(top);
            let head_half = ((w as f32 * 0.095) as i32).clamp(1, 2);
            let head_d = ((d as f32 * 0.095) as i32).clamp(1, 2);
            let hy1 = (hy0 + head_h - 1).min(top);
            self.fill(cxi - 1, hy0, czi - 1, cxi + 1, hy0.min(top), czi + 1, trim);
            if hy0 + 1 <= hy1 {
                self.fill(cxi - head_half, hy0 + 1, czi - head_d, cxi + head_half, hy1, czi + head_d, trim);
                // Nariz y ceja clásicas.
                if hy1 > hy0 + 1 {
                    let ey = (hy0 + 1 + hy1) / 2;
                    self.set(cxi, ey, (czi + head_d + 1).min(d - 1), trim);
                    self.set(cxi - head_half.min(1), ey + 1, czi + head_d, wall2);
                    self.set(cxi + head_half.min(1), ey + 1, czi + head_d, wall2);
                }
            }
            // Corona/laurel de acento.
            if hy1 + 1 <= top {
                for x in cxi - head_half..=cxi + head_half {
                    self.set(x, hy1 + 1, czi + head_d, accent);
                }
                self.set(cxi - head_half, hy1 + 1, czi - head_d, accent);
                self.set(cxi + head_half, hy1 + 1, czi - head_d, accent);
                if hy1 + 2 <= top {
                    self.set(cxi, hy1 + 2, czi, accent);
                }
            }
            // Atributo vertical (lanza/espada/bastón) en la mano derecha.
            let want_attr = self.has(&["espada", "sword", "baston", "staff", "lanza", "spear", "cetro", "scepter"])
                || !self.has(&["sin_arma", "sin_atributo", "no_weapon"]);
            if want_attr && fh >= 8 {
                let sx = (cxi + tw_half + arm_w + 1).min(w - 1);
                let sz = (czi + 1).min(d - 1);
                let sy0 = (fy0 + robe_h / 4).max(0);
                let sy1 = if self.has(&["espada", "sword", "baston", "staff", "cetro", "scepter"]) {
                    (hy1 + 2).min(top)
                } else {
                    (ty1 + 2).min(top)
                };
                for y in sy0..=sy1 {
                    self.set(sx, y, sz, if y % 7 == 0 { accent } else { trim });
                }
                if sy1 >= sy0 + 2 {
                    self.set(sx, sy1, sz, accent);
                    self.set(sx, sy1 - 1, sz + 1.min(d - 1 - sz), trim);
                    self.set(sx, sy1 - 1, sz.saturating_sub(1), trim);
                }
            }
        }
        // Faroles en el pedestal y macetas/jardín.
        for sx in [-1, 1] {
            let lx = cxi + sx * (pw / 2 + 1);
            if lx > 0 && lx < w - 1 && pedestal >= 2 {
                let lz = czi + pd / 2 - 1.min(pd / 2);
                if self.get(lx, 0, lz) == AIR {
                    self.set(lx, 0, lz, trim);
                    self.set(lx, 1, lz, trim);
                    self.set(lx, 2.min(h - 1), lz, light);
                }
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree", "flores"]) && w >= 18 && d >= 16 {
            let tx = (px0.saturating_sub(1)).max(0);
            let tz = (pz0 + pz1) / 2;
            self.tree_at(tx, tz, 0, 3, 2, OAK_LEAVES, LOG);
            let _ = floor;
            let _ = roof;
            let _ = base;
        }
    }

    fn build_arena(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let light = self.pal.light;
        let base = self.pal.base;
        let cx = self.cx();
        let cz = self.cz();
        let a = (w as f32 * 0.5 - 1.0).max(2.0);
        let b = (d as f32 * 0.5 - 1.0).max(2.0);
        let tiers = if h >= 34 {
            4
        } else if h >= 24 {
            3
        } else if h >= 16 {
            2
        } else {
            1
        };
        let tier_h = ((h - 2) / tiers as i32).clamp(4, 9);
        let wall_top = (1 + tiers * tier_h).min(h - 1);
        let bays = ((w as f32 * 0.42) as i32).clamp(12, 64);
        let max_seat_y = ((wall_top as f32 * 0.86) as i32).max(3);
        let n_aisles = 8;

        for z in 0..d {
            for x in 0..w {
                let dx = x as f32 + 0.5 - cx;
                let dz = z as f32 + 0.5 - cz;
                let q = ((dx / a).powi(2) + (dz / b).powi(2)).sqrt();
                if q > 1.06 {
                    continue;
                }
                let theta = (dz / b).atan2(dx / a);
                let bay_f = (theta / std::f32::consts::TAU + 0.5) * bays as f32;
                let bay_idx = bay_f.floor() as i32;
                let frac = bay_f - bay_f.floor();
                let u = (frac - 0.5) * 2.0;
                let aisle = bay_idx.rem_euclid(n_aisles) == 0 && u.abs() < 0.18;

                // Arena central y pódium.
                if q <= 0.50 {
                    let b0 = if q <= 0.10 && (x + z) % 2 == 0 {
                        trim
                    } else if q <= 0.42 {
                        floor
                    } else {
                        trim
                    };
                    self.set(x, 0, z, b0);
                }
                if q > 0.48 && q <= 0.55 {
                    if aisle {
                        self.set(x, 0, z, floor);
                        self.set(x, 1, z, trim);
                    } else {
                        for y in 1..=3.min(wall_top) {
                            let b = if y == 3 { trim } else if y == 1 { base } else { wall2 };
                            self.set(x, y, z, b);
                        }
                    }
                }
                // Graderío escalonado en anillos.
                if q > 0.55 && q < 0.925 {
                    if !aisle {
                        let f = ((q - 0.55) / (0.925 - 0.55)).clamp(0.0, 1.0);
                        let steps = 10.0;
                        let qf = (f * steps).floor() / steps;
                        let seat_y = (1.0 + qf * (max_seat_y as f32 - 1.0)).round() as i32;
                        let seat_y = seat_y.min((wall_top - 1).max(1));
                        let ring_idx = (f * steps).floor() as i32;
                        let b = match ring_idx % 4 {
                            0 => wall,
                            1 => wall2,
                            2 => wall,
                            _ => trim,
                        };
                        for y in (seat_y - 2).max(1)..=seat_y {
                            self.set(x, y, z, if y == seat_y { b } else if y == seat_y - 1 { wall2 } else { wall });
                        }
                    } else {
                        // Escalera/pasillo radial.
                        let f = ((q - 0.55) / (0.925 - 0.55)).clamp(0.0, 1.0);
                        let seat_y = (1.0 + f * (max_seat_y as f32 - 1.0)).round() as i32;
                        self.set(x, (seat_y - 1).max(1), z, trim);
                    }
                }
                // Fachada exterior elíptica con tres/cuatro pisos de arcos.
                if q >= 0.925 && q <= 1.035 {
                    for t in 0..tiers {
                        let y0 = 1 + t * tier_h;
                        let y1 = (y0 + tier_h - 1).min(wall_top - 1);
                        if y1 < y0 {
                            continue;
                        }
                        let base_offset = if t == 0 { 2 } else { 1 };
                        let spring = (tier_h as f32 * 0.55).round() as i32;
                        for y in y0..=y1 {
                            let yr = y - y0;
                            let in_arch = yr >= base_offset
                                && yr <= tier_h - 2
                                && u.abs() <= 0.34
                                && (yr <= spring
                                    || {
                                        let v = (yr - spring) as f32
                                            / (tier_h - 2 - spring).max(1) as f32;
                                        (u / 0.34).powi(2) + v * v <= 1.0
                                    });
                            let pilaster = u.abs() > 0.86;
                            let b = if y == y0 || y == y1 {
                                trim
                            } else if pilaster {
                                trim
                            } else if t == 0 {
                                self.masonry(x, y, z)
                            } else if (y + t) % 5 == 0 {
                                wall2
                            } else {
                                wall
                            };
                            if in_arch {
                                self.set(x, y, z, AIR);
                            } else {
                                self.set(x, y, z, b);
                            }
                        }
                    }
                    // Cornisa/ático superior.
                    if wall_top < h {
                        let b = if q >= 0.985 {
                            if u.abs() > 0.8 { trim } else { roof }
                        } else if (x + z) % 2 == 0 {
                            trim
                        } else {
                            wall
                        };
                        self.set(x, wall_top, z, b);
                        if wall_top + 1 < h && u.abs() > 0.88 {
                            self.set(x, wall_top + 1, z, trim);
                        }
                    }
                }
            }
        }
        // Banderolas en los puntos cardinales.
        let want_flags = self.has(&["flag", "bandera", "estandarte"])
            || !self.has(&["sin_bandera", "no_flag"]);
        if want_flags && wall_top + 3 < h {
            let pts = [
                (cx + (a + 0.3) * 0.99, cz),
                (cx - (a + 0.3) * 0.99, cz),
                (cx, cz + (b + 0.3) * 0.99),
                (cx, cz - (b + 0.3) * 0.99),
            ];
            for (fx, fz) in pts {
                let ix = (fx - 0.5).round().clamp(0.0, (w - 1) as f32) as i32;
                let iz = (fz - 0.5).round().clamp(0.0, (d - 1) as f32) as i32;
                let pole = (h - 1 - wall_top).clamp(2, 4);
                self.flag(ix, wall_top + 1, iz, pole, accent);
            }
        }
        // Luces en el ático.
        if self.has(&["luz", "luces", "light", "lights", "antorcha"]) && wall_top + 2 < h {
            for i in 0..12 {
                let ang = i as f32 * std::f32::consts::TAU / 12.0 + 0.2;
                let lx = (cx + (a + 0.2) * 0.98 * ang.cos()) as i32;
                let lz = (cz + (b + 0.2) * 0.98 * ang.sin()) as i32;
                self.set(lx, wall_top + 1, lz, light);
            }
        }
        let _ = light;
    }

    fn build_skyscraper(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();
        let m = if w >= 22 && d >= 22 { 2 } else { 1 };
        let bx0 = m.min((w - 3) / 2);
        let bx1 = (w - 1 - m).max(bx0 + 2).min(w - 2);
        let bz0 = m.min((d - 3) / 2);
        let bz1 = (d - 1 - m).max(bz0 + 2).min(d - 2);
        if bx1 <= bx0 + 1 || bz1 <= bz0 + 1 {
            return;
        }
        let bw = bx1 - bx0 + 1;
        let bd = bz1 - bz0 + 1;
        let tiers = if h >= 60 { 4 } else if h >= 36 { 3 } else { 2 };
        let fracs: &[f32] = match tiers {
            4 => &[0.42, 0.27, 0.19, 0.12],
            3 => &[0.48, 0.30, 0.22],
            _ => &[0.62, 0.38],
        };
        let scales: &[f32] = match tiers {
            4 => &[1.0, 0.80, 0.62, 0.46],
            3 => &[1.0, 0.78, 0.56],
            _ => &[1.0, 0.66],
        };
        let tower_h = (h - 5).max(4).min(h - 2);
        struct Rect {
            x0: i32,
            x1: i32,
            z0: i32,
            z1: i32,
            y1: i32,
        }
        let mut rects: Vec<Rect> = Vec::new();
        let mut y_cur = 0i32;
        for i in 0..tiers {
            let remaining = tiers - i;
            let hh = if remaining == 1 {
                (tower_h - y_cur).max(1)
            } else {
                ((tower_h as f32 * fracs[i]) as i32).max(2)
            };
            let y0 = y_cur;
            let y1 = (y_cur + hh - 1).min(tower_h - 1);
            y_cur += hh;
            let (x0, x1, z0, z1) = if i == 0 {
                (bx0, bx1, bz0, bz1)
            } else {
                let tw = ((bw as f32 * scales[i]) as i32).max(5).min(bw);
                let td = ((bd as f32 * scales[i]) as i32).max(5).min(bd);
                let x0 = (cxi - tw / 2).max(bx0);
                let x1 = (x0 + tw - 1).min(bx1);
                let z0 = (czi - td / 2).max(bz0);
                let z1 = (z0 + td - 1).min(bz1);
                (x0, x1, z0, z1)
            };
            if y1 < y0 {
                continue;
            }
            // Fachada de vidrio con montantes, forjados y banda de remate.
            for y in y0..=y1 {
                let spandrel = (y - y0) % 4 == 0;
                for z in z0..=z1 {
                    for x in x0..=x1 {
                        let ring = x == x0 || x == x1 || z == z0 || z == z1;
                        if !ring {
                            continue;
                        }
                        let corner = (x == x0 || x == x1) && (z == z0 || z == z1);
                        let mullion = if z == z0 || z == z1 {
                            (x - x0) % 4 == 0
                        } else {
                            (z - z0) % 4 == 0
                        };
                        let b = if y == 0 {
                            base
                        } else if y == y1 {
                            accent
                        } else if spandrel {
                            wall
                        } else if corner || mullion {
                            trim
                        } else if i == 0 && y <= 3 && y >= 1 {
                            glass
                        } else {
                            glass
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
            // Losa/terraza de cubierta del tramo.
            self.fill(x0, y1, z0, x1, y1, z1, roof);
            for z in z0..=z1 {
                for x in x0..=x1 {
                    if x == x0 || x == x1 || z == z0 || z == z1 {
                        self.set(x, y1, z, accent);
                    }
                }
            }
            rects.push(Rect { x0, x1, z0, z1, y1 });
        }
        let Some(base_rect) = rects.first() else { return };
        // Portal de entrada acristalado y marquesina.
        let door_half = if bw >= 16 { 2 } else { 1 };
        let door_top = 3i32.min(base_rect.y1).max(2);
        for y in 1..=door_top {
            for x in (cxi - door_half)..=(cxi + door_half) {
                self.set(x, y, base_rect.z1, if y == door_top { trim } else { glass });
            }
        }
        for y in 1..=door_top {
            for sx in [-1, 1] {
                let fx = cxi + sx * (door_half + 1);
                self.set(fx, y, base_rect.z1, trim);
            }
        }
        if base_rect.y1 > 4 && base_rect.z1 + 1 < d {
            let cz1 = (base_rect.z1 + 1).min(d - 1);
            for x in (cxi - door_half - 2).max(0)..=(cxi + door_half + 2).min(w - 1) {
                self.set(x, 4.min(h - 1), cz1, accent);
                if base_rect.z1 + 2 < d {
                    self.set(x, 4.min(h - 1), base_rect.z1 + 2, trim);
                }
            }
        }
        // Jardín en la terraza del primer retranqueo.
        if self.has(&["jardin", "garden", "terraza", "parque"]) && rects.len() >= 2 && base_rect.y1 + 1 < h {
            let next = &rects[1];
            let t_rect = (base_rect.x0, base_rect.x1, base_rect.z0, base_rect.z1);
            let pts = [
                (t_rect.0 + 1, t_rect.2 + 1),
                (t_rect.1 - 1, t_rect.2 + 1),
                (t_rect.0 + 1, t_rect.3 - 1),
                (t_rect.1 - 1, t_rect.3 - 1),
            ];
            for (px, pz) in pts {
                let inside_next = px >= next.x0 && px <= next.x1 && pz >= next.z0 && pz <= next.z1;
                if !inside_next {
                    let py = base_rect.y1 + 1;
                    self.set(px, py, pz, trim);
                    if py + 1 < h {
                        self.set(px, py + 1, pz, OAK_LEAVES);
                        if py + 2 < h && (px + pz) % 2 == 0 {
                            self.set(px, py + 2, pz, accent);
                        }
                    }
                }
            }
        }
        // Balcones opcionales en la fachada sur.
        if self.has(&["balcon", "balcony"]) && m >= 2 && rects.len() >= 2 {
            let br = rects.first().unwrap();
            let bz = br.z1 + 1;
            if bz < d {
                let step = 8i32;
                let mut y = 8i32;
                while y + 1 < br.y1 {
                    for x in (cxi - bw / 4).max(br.x0 + 2)..=(cxi + bw / 4).min(br.x1 - 2) {
                        self.set(x, y, bz, trim);
                        if x == (cxi - bw / 4).max(br.x0 + 2)
                            || x == (cxi + bw / 4).min(br.x1 - 2)
                            || x % 3 == 0
                        {
                            self.set(x, y + 1, bz, FENCE);
                        }
                    }
                    y += step;
                }
            }
        }
        // Remate: casetón, aguja/antena y baliza.
        let top_rect = rects.last().unwrap();
        let top_x0 = top_rect.x0;
        let top_x1 = top_rect.x1;
        let top_z0 = top_rect.z0;
        let top_z1 = top_rect.z1;
        let top_y1 = top_rect.y1;
        let pent_h = ((h - 1 - top_y1) / 2).clamp(1, 4).min((h - 1 - top_y1).max(0));
        let pw = ((top_x1 - top_x0 + 1) * 2 / 5).clamp(3, 8);
        let pd = ((top_z1 - top_z0 + 1) * 2 / 5).clamp(3, 8);
        let px0 = (cxi - pw / 2).max(top_x0);
        let px1 = (px0 + pw - 1).min(top_x1);
        let pz0 = (czi - pd / 2).max(top_z0);
        let pz1 = (pz0 + pd - 1).min(top_z1);
        if pent_h > 0 {
            for y in (top_y1 + 1)..=(top_y1 + pent_h).min(h - 1) {
                for z in pz0..=pz1 {
                    for x in px0..=px1 {
                        let ring = x == px0 || x == px1 || z == pz0 || z == pz1 || y == top_y1 + pent_h;
                        if ring {
                            let b = if y == top_y1 + pent_h { trim } else { wall2 };
                            self.set(x, y, z, b);
                        }
                    }
                }
            }
        }
        let antenna_base = (top_y1 + pent_h + 1).min(h - 1);
        if antenna_base < h {
            for y in antenna_base..=h - 1 {
                let b = if y == h - 1 {
                    light
                } else if y >= h - 3 {
                    accent
                } else {
                    trim
                };
                self.set(cxi, y, czi, b);
                if y + 2 < h && y % 4 == 0 && (top_x1 - top_x0) > 8 {
                    for dx in [-1, 1] {
                        self.set(cxi + dx, y, czi, trim);
                    }
                }
            }
        }
        let _ = floor;
    }

    fn build_spaceship(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cx = self.cx();
        let cz = self.cz();
        let cxi = self.cxi();
        let czi = self.czi();
        let pad_r = (w.min(d) as f32 * 0.5 - 1.2).max(2.5);
        let rb = (w.min(d) as f32 * 0.20).clamp(1.8, 7.5).min(pad_r - 1.0);
        let body_bottom = 2.min(h - 4).max(1);
        let body_top = (((h as f32 * 0.68) as i32).max(body_bottom + 2)).min(h - 5);
        let nose_base = (body_top + 1).min(h - 1);
        let nose_h = ((rb * 2.1).round() as i32)
            .clamp(2, 14)
            .min((h - 1 - nose_base).max(1));
        let tip_y = (nose_base + nose_h).min(h - 1);

        // Plataforma de lanzamiento.
        for y in 0..=1.min(h - 1) {
            let r = if y == 0 { pad_r } else { pad_r - 1.0 };
            self.disc(cx, cz, r, y, if y == 0 { base } else { wall2 });
        }
        if h > 2 {
            // Anillo de lanzamiento y luces de pista.
            for x in 0..w {
                for z in 0..d {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let dist = (dx * dx + dz * dz).sqrt();
                    if dist >= rb + 0.7 && dist <= rb + 2.0 && dist <= pad_r - 0.5 {
                        let b = if (x + z) % 3 == 0 { trim } else { accent };
                        self.set(x, 1, z, b);
                    }
                    if dist > pad_r - 1.6 && dist <= pad_r - 0.5 && (x + z) % 4 == 0 {
                        self.set(x, 1, z, light);
                    }
                }
            }
        }
        // Cuerpo del cohete con bandas.
        for y in body_bottom..=body_top {
            let b = if y <= body_bottom + 1 {
                trim
            } else if y >= body_top - 1 || (y - body_bottom) % 9 == 0 {
                accent
            } else if (y - body_bottom) % 9 == 4 {
                wall2
            } else {
                wall
            };
            self.disc(cx, cz, rb, y, b);
        }
        // Punta cónica.
        for k in 0..=nose_h {
            let y = nose_base + k;
            if y >= h {
                break;
            }
            let t = k as f32 / nose_h.max(1) as f32;
            let r = (rb * (1.0 - t)).max(0.45);
            let b = if k >= nose_h.saturating_sub(2) {
                accent
            } else if k % 4 == 0 {
                wall2
            } else {
                wall
            };
            self.disc(cx, cz, r + 0.1, y, b);
        }
        if h > 2 {
            // Cúpula/ventana de mando en la cara sur.
            let wy = (body_bottom + (body_top - body_bottom) * 3 / 5).max(body_bottom + 2).min(body_top - 1);
            if wy < body_top {
                let zf = (cz + rb - 0.65).floor() as i32;
                let ix = (cx - 0.5).round() as i32;
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        if dx * dx + dy * dy <= 2 {
                            self.set(ix + dx, wy + dy, zf, glass);
                            // Segunda capa para dar grosor al ojo de buey.
                            self.set(ix + dx, wy + dy, zf - 1, glass);
                        }
                    }
                }
                for (dx, dy) in [(-2, 0), (2, 0), (0, -2), (0, 2)] {
                    self.set(ix + dx, wy + dy, zf, trim);
                }
                // Pequeñas ventanas laterales (en la superficie del casco).
                let xoff = (rb - 0.55).max(1.0);
                for side in [-1.0f32, 1.0] {
                    let sx = (cx + side * xoff - 0.5).round() as i32;
                    for dy in -1..=1 {
                        for dz in -1..=1 {
                            if dy * dy + dz * dz <= 2 {
                                let zf2 = czi + dz;
                                if sx >= 0 && sx < w && wy + dy >= 0 && wy + dy < h && zf2 >= 0 && zf2 < d {
                                    self.set(sx, wy + dy, zf2, glass);
                                }
                            }
                        }
                    }
                }
            }
            // Aletas estabilizadoras en 4 direcciones.
            let fin_h = (((body_top - body_bottom) as f32 * 0.34) as i32).clamp(3, 10);
            let max_ext = (w.min(d) as f32 * 0.5 - 1.0).max(rb + 1.0);
            let dirs: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];
            for &(dx, dz) in &dirs {
                for k in 0..=fin_h {
                    let y = (body_bottom + k).min(body_top);
                    let t = 1.0 - k as f32 / (fin_h as f32 + 1.0);
                    let extra = ((max_ext - rb) * t).round() as i32 + 1;
                    let start = (rb as i32 - 1).max(0);
                    let end = (rb as i32 + extra).min((max_ext + 1.0) as i32);
                    let perp_x = if dx == 0 { 1 } else { 0 };
                    let perp_z = if dz == 0 { 1 } else { 0 };
                    for dist in start..=end {
                        let px = cxi + dx * dist;
                        let pz = czi + dz * dist;
                        let thick = if rb >= 4.0 && dist > start + 1 { 1 } else { 0 };
                        for o in -thick..=thick {
                            let x = px + perp_x * o;
                            let z = pz + perp_z * o;
                            let b = if k == fin_h || dist == end {
                                trim
                            } else if k % 3 == 0 {
                                wall2
                            } else {
                                accent
                            };
                            self.set(x, y, z, b);
                        }
                    }
                }
            }
            // Propulsores laterales.
            let br_booster = (rb * 0.34).clamp(1.2, 2.6);
            let offset = rb + br_booster + 0.9;
            let b_top = body_bottom + ((body_top - body_bottom) as f32 * 0.55) as i32;
            for side in [-1.0f32, 1.0] {
                let bx = cx + side * offset;
                if bx - br_booster < 0.5 || bx + br_booster > w as f32 - 0.5 {
                    continue;
                }
                for y in body_bottom..=b_top.min(h - 1) {
                    let b = if y <= body_bottom + 1 {
                        trim
                    } else if y % 7 == 0 {
                        accent
                    } else {
                        wall2
                    };
                    // Adaptar el centro del propulsor al grid (centro en x entero + 0.5).
                    let bcx = if side < 0.0 {
                        bx.floor() + 0.5
                    } else {
                        bx.floor() + 0.5
                    };
                    self.disc(bcx, cz, br_booster, y, b);
                }
                let nbase = b_top + 1;
                let nh = (br_booster * 2.0).round() as i32;
                for k in 0..=nh {
                    let y = nbase + k;
                    if y >= h {
                        break;
                    }
                    let t = k as f32 / nh.max(1) as f32;
                    let r = (br_booster * (1.0 - t)).max(0.4);
                    let bcx = bx.floor() + 0.5;
                    self.disc(bcx, cz, r + 0.1, y, if k >= nh.saturating_sub(1) { accent } else { wall2 });
                }
            }
            // Chispa/antena superior.
            if tip_y + 1 < h {
                for y in tip_y + 1..=h - 1 {
                    let b = if y == h - 1 { light } else if (y - tip_y) % 2 == 0 { accent } else { trim };
                    self.set(cxi, y, czi, b);
                }
            }
            // Andamio de servicio opcional.
            if self.has(&["andamio", "gantry", "torre", "tower", "escalera"]) && w.min(d) >= 20 {
                let gx = (cxi - rb as i32 - 3).max(0);
                let gz = (czi - rb as i32 - 2).max(0);
                for y in 0..=((h as f32 * 0.62) as i32).min(h - 2) {
                    self.set(gx, y, gz, trim);
                    if y % 4 == 0 {
                        for x in gx..=(gx + 2).min(w - 1) {
                            self.set(x, y, gz, wall2);
                        }
                    }
                    if y % 6 == 3 && gx + 2 < w {
                        self.set(gx + 2, y, gz, light);
                    }
                }
            }
        }
        let _ = roof;
        let _ = base;
    }

    fn build_fountain(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cx = self.cx();
        let cz = self.cz();
        let cxi = self.cxi();
        let czi = self.czi();
        let min_dim = w.min(d) as f32;
        let r_basin = (min_dim * 0.5 - 3.2).max(2.2).min(14.0);
        let r_outer = (r_basin + 2.0).min(min_dim * 0.5 - 0.8);
        let max_y = h - 1;

        // Plaza y pavimento.
        for x in 0..w {
            for z in 0..d {
                let dx = x as f32 + 0.5 - cx;
                let dz = z as f32 + 0.5 - cz;
                let dist = (dx * dx + dz * dz).sqrt();
                if dist <= r_outer + 0.2 {
                    let b = if dist > r_outer - 1.2 {
                        if (x + z) % 3 == 0 { trim } else { base }
                    } else if dist > r_basin + 0.4 {
                        if (dx as i32 + dz as i32).rem_euclid(4) == 0 { wall2 } else { floor }
                    } else {
                        base
                    };
                    self.set(x, 0, z, b);
                }
            }
        }
        // Pared del estanque inferior.
        for y in 1..=2.min(max_y) {
            for x in 0..w {
                for z in 0..d {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let dist = (dx * dx + dz * dz).sqrt();
                    if dist <= r_basin && dist >= r_basin - 1.4 {
                        let b = if y == 2 { trim } else { wall2 };
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Agua del estanque.
        for x in 0..w {
            for z in 0..d {
                let dx = x as f32 + 0.5 - cx;
                let dz = z as f32 + 0.5 - cz;
                let dist = (dx * dx + dz * dz).sqrt();
                if dist <= r_basin - 1.4 && dist > 0.6 {
                    self.set(x, 1, z, WATER);
                }
            }
        }
        // Pedestal central.
        let col_r = (r_basin * 0.16).clamp(0.9, 2.2);
        let bowl_y = ((h as f32 * 0.44) as i32).clamp(4, (h - 4).max(4));
        for y in 1..=bowl_y.saturating_sub(2) {
            let b = if y <= 2 { trim } else if y % 5 == 0 && wall2 != wall { wall2 } else { self.masonry(cxi, y, czi) };
            self.disc(cx, cz, col_r + if y <= 2 { 0.8 } else { 0.0 }, y, b);
        }
        // Concha/cuenco superior.
        let r_bowl = (r_basin * 0.48).max(1.8);
        let bowl_under = (bowl_y - 2).max(1);
        self.disc(cx, cz, r_bowl * 0.55, bowl_under, trim);
        self.disc(cx, cz, r_bowl, bowl_y - 1, trim);
        self.disc(cx, cz, r_bowl, bowl_y, wall2);
        if bowl_y + 1 <= max_y {
            for x in 0..w {
                for z in 0..d {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let dist = (dx * dx + dz * dz).sqrt();
                    if dist <= r_bowl && dist >= r_bowl - 0.9 {
                        self.set(x, bowl_y + 1, z, trim);
                    } else if dist < r_bowl - 0.9 && dist > 0.5 {
                        self.set(x, bowl_y + 1, z, WATER);
                    }
                }
            }
        }
        // Chorros de agua desde el cuenco al estanque (cuatro puntos cardinales).
        let spout_y0 = 2;
        let spout_y1 = (bowl_y.min(max_y)).saturating_sub(1);
        for dir in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let rr = (r_bowl * 0.75).max(1.0);
            for k in 0..=(r_bowl * 0.5) as i32 {
                let off = rr + k as f32 * 0.4;
                let x = (cx + dir.0 * off) as i32;
                let z = (cz + dir.1 * off) as i32;
                if x >= 0 && x < w && z >= 0 && z < d {
                    for y in spout_y0..=spout_y1 {
                        if self.get(x, y, z) == AIR {
                            self.set(x, y, z, WATER);
                        }
                    }
                }
            }
        }
        // Columna y remate superior.
        let upper_r = (col_r * 0.75).max(0.8);
        let top_col = (h - 3).max(bowl_y + 1);
        for y in (bowl_y + 1)..=top_col.min(max_y) {
            let b = if y % 4 == 0 { accent } else { wall };
            self.disc(cx, cz, upper_r, y, b);
            // Cuatro surtidores finos alrededor de la columna superior.
            if y <= top_col - 2 && y > bowl_y + 2 {
                for (ddx, ddz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let sx = cxi + ddx * (upper_r.round() as i32 + 1);
                    let sz = czi + ddz * (upper_r.round() as i32 + 1);
                    if self.get(sx, y, sz) == AIR {
                        self.set(sx, y, sz, WATER);
                    }
                }
            }
        }
        // Copa/farol de remate.
        let cap_y = (top_col + 1).min(max_y);
        self.disc(cx, cz, upper_r + 0.7, cap_y, accent);
        if cap_y + 1 <= max_y {
            self.disc(cx, cz, upper_r * 0.7, cap_y + 1, trim);
        }
        if cap_y + 2 <= max_y {
            self.set(cxi, cap_y + 2, czi, light);
        }
        // Farolas en la plaza.
        let want_lamps = self.has(&["luz", "luces", "light", "lights", "farol"])
            || !self.has(&["sin_luz", "no_light"]);
        if want_lamps && r_basin + 1.2 < min_dim * 0.5 - 0.5 && h >= 5 {
            for (lx, lz) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let rr = r_basin + 1.1;
                let px = (cx + lx * rr * 0.7071) as i32;
                let pz = (cz + lz * rr * 0.7071) as i32;
                if self.get(px, 1, pz) != AIR || px <= 0 || pz <= 0 || px >= w - 1 || pz >= d - 1 {
                    continue;
                }
                self.set(px, 0, pz, trim);
                self.set(px, 1, pz, trim);
                self.set(px, 2, pz, trim);
                self.set(px, 3.min(max_y), pz, light);
                self.set(px, 4.min(max_y), pz, accent);
            }
        }
        // Jardín/jardineras en las esquinas.
        if self.has(&["jardin", "garden", "arbol", "tree", "flores"]) && w >= 20 && d >= 20 {
            self.tree_at(0, 0, 0, 4, 2, OAK_LEAVES, LOG);
            self.tree_at(w - 1, d - 1, 0, 4, 2, OAK_LEAVES, LOG);
            self.tree_at(w - 1, 0, 0, 4, 2, OAK_LEAVES, LOG);
            self.tree_at(0, d - 1, 0, 4, 2, OAK_LEAVES, LOG);
        }
        let _ = roof;
        let _ = glass;
    }

    fn build_wall(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();
        let th = ((d as f32 * 0.50) as i32).clamp(3, 8).min(d - 2).max(2);
        let wz0 = (czi - th / 2).max(0);
        let wz1 = (wz0 + th - 1).min(d - 1);
        let wall_top = (((h as f32 * 0.60) as i32).max(4)).min(h - 3);
        let gate_half = ((w / 11) as i32).clamp(2, 4).min((w - 4) / 2).max(1);
        let gate_top = (((wall_top as f32 * 0.62) as i32).max(2)).min(wall_top - 1);
        let tw = ((w as f32 * 0.09) as i32).clamp(4, 8).min((d - 1).max(4)).min(w / 4).max(3);
        let tower_top = (((h as f32 * 0.82) as i32).max(wall_top + 2)).min(h - 3);

        // Cuerpo de muralla con zócalo, pasarela y almenas.
        for y in 0..wall_top {
            for z in wz0..=wz1 {
                for x in 0..w {
                    let b = if y <= 1 {
                        if y == 1 { trim } else { base }
                    } else if (x + z + y) % 29 == 0 && wall2 != wall {
                        wall2
                    } else {
                        self.masonry(x, y, z)
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Pasarela superior.
        for z in wz0..=wz1 {
            for x in 0..w {
                let b = if z == wz0 || z == wz1 { trim } else if (x + z) % 4 == 0 { base } else { floor };
                self.set(x, wall_top, z, b);
            }
        }
        // Almenas en ambas caras.
        if wall_top + 1 < h {
            for x in 0..w {
                if x % 2 == 0 {
                    self.set(x, wall_top + 1, wz0, trim);
                    self.set(x, wall_top + 1, wz1, trim);
                }
            }
        }
        // Saeteras/vidrieras en las caras norte y sur.
        let wy0 = (wall_top / 3).max(2);
        let wy1 = (wall_top * 2 / 3).max(3);
        for x in (tw + 2..w - tw - 2).step_by(5) {
            for (zface, inner) in [(wz0, 1i32), (wz1, -1i32)] {
                if (x - cxi).abs() <= gate_half + 2 {
                    continue;
                }
                if wy0 + 1 < wall_top {
                    self.set(x, wy0, zface, glass);
                    self.set(x, wy0 + 1, zface, glass);
                    let _ = inner;
                }
                if wy1 + 1 < wall_top && wy1 > wy0 + 2 {
                    self.set(x, wy1, zface, glass);
                    self.set(x, wy1 + 1, zface, glass);
                }
                if wy0 >= 2 {
                    self.set(x, wy0 - 1, zface, trim);
                }
            }
        }
        // Hueco de la puerta principal a través del muro.
        for y in 0..=gate_top {
            for x in (cxi - gate_half)..=(cxi + gate_half) {
                for z in wz0..=wz1 {
                    self.set(x, y, z, AIR);
                }
            }
        }
        // Marco de piedra de la puerta en ambas caras.
        for zface in [wz0, wz1] {
            for y in 0..=gate_top {
                for sx in [-1, 1] {
                    self.set(cxi + sx * (gate_half + 1), y, zface, trim);
                }
            }
            for x in (cxi - gate_half - 1)..=(cxi + gate_half + 1) {
                self.set(x, gate_top + 1, zface, trim);
                if gate_top + 2 < wall_top {
                    self.set(x, gate_top + 2, zface, accent);
                }
            }
            // Rastrillo decorativo en la parte alta del arco.
            for x in (cxi - gate_half)..=(cxi + gate_half) {
                if (x - cxi) % 2 == 0 && gate_top > 2 {
                    self.set(x, gate_top - 1, zface, trim);
                }
            }
        }
        // Torres: extremos y flanqueo de la puerta.
        let mut towers: Vec<(i32, i32)> = Vec::new();
        towers.push((0, tw - 1));
        if (w - tw).max(0) > tw {
            towers.push((w - tw, w - 1));
        }
        let gate_twr_l1 = cxi - gate_half - 2;
        let gate_twr_l0 = gate_twr_l1 - tw + 1;
        let gate_twr_r0 = cxi + gate_half + 2;
        let gate_twr_r1 = gate_twr_r0 + tw - 1;
        if gate_twr_l0 > tw && gate_twr_l1 < gate_twr_r0 && gate_twr_r1 < w - tw {
            towers.push((gate_twr_l0, gate_twr_l1));
            towers.push((gate_twr_r0, gate_twr_r1));
        }
        let want_flags = self.has(&["flag", "bandera", "estandarte"])
            || !self.has(&["sin_bandera", "no_flag"]);
        for &(tx0, tx1) in &towers {
            let tx0 = tx0.max(0);
            let tx1 = tx1.min(w - 1);
            let twr = ((tx1 - tx0 + 1) as f32 * 0.5).max(1.5);
            let tcx = (tx0 + tx1 + 1) as f32 * 0.5;
            let tcz = czi as f32;
            let tz0 = (czi - (twr as i32 - 1)).max(0);
            let tz1 = (czi + (twr as i32 - 1)).min(d - 1);
            for y in 0..=tower_top {
                for z in tz0..=tz1 {
                    for x in tx0..=tx1 {
                        let ring = x == tx0 || x == tx1 || z == tz0 || z == tz1;
                        if !ring && twr >= 2.5 {
                            continue;
                        }
                        let corner = (x == tx0 || x == tx1) && (z == tz0 || z == tz1);
                        let b = if y <= 1 {
                            if y == 1 { trim } else { base }
                        } else if y == tower_top || y == tower_top - 1 || y % 8 == 0 || corner {
                            trim
                        } else {
                            self.masonry(x, y, z)
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
            // Ventanas/aspilleras y campana de torre.
            let tcx_i = (tx0 + tx1) / 2;
            let tcz_i = (tz0 + tz1) / 2;
            for wy in [(wall_top / 2 + 2).max(3), tower_top.saturating_sub(4)] {
                if wy + 1 < tower_top {
                    self.set(tx0, wy, tcz_i, glass);
                    self.set(tx0, wy + 1, tcz_i, glass);
                    self.set(tx1, wy, tcz_i, glass);
                    self.set(tx1, wy + 1, tcz_i, glass);
                    self.set(tcx_i, wy, tz0, glass);
                    self.set(tcx_i, wy + 1, tz0, glass);
                    self.set(tcx_i, wy, tz1, glass);
                    self.set(tcx_i, wy + 1, tz1, glass);
                }
            }
            // Almenas.
            if tower_top + 1 < h {
                for x in tx0..=tx1 {
                    for z in tz0..=tz1 {
                        if (x == tx0 || x == tx1 || z == tz0 || z == tz1) && (x + z) % 2 == 0 {
                            self.set(x, tower_top + 1, z, trim);
                        }
                    }
                }
            }
            // Tejado piramidal y bandera si hay altura.
            let rb = (tower_top + 2).min(h - 1);
            let avail = (h - 1 - rb).max(0);
            if avail >= 1 {
                let rh = avail.min(((twr * 0.9).round() as i32).max(1)).min(avail);
                self.hip_roof(tcx, tcz, twr + 0.2, twr + 0.2, rb, rh, roof, accent);
                let tip = (rb + rh - 1).min(h - 1);
                if want_flags && tip + 3 < h {
                    let pole = (h - 1 - tip).clamp(2, 4);
                    self.flag(tcx_i, tip, tcz_i, pole, accent);
                } else if tip + 1 < h {
                    self.set(tcx_i, tip + 1, tcz_i, light);
                }
            }
        }
        // Caminos de acceso, foso y luces.
        let path_half = gate_half + 1;
        let moat = self.has(&["foso", "moat"]);
        for z in 0..d {
            let outside = z < wz0 || z > wz1;
            if !outside {
                continue;
            }
            for x in 0..w {
                if (x - cxi).abs() <= path_half {
                    if !(moat && z != wz0.saturating_sub(1) && z != wz1 + 1) {
                        self.set(x, 0, z, if (x + z) % 3 == 0 { trim } else { floor });
                    } else {
                        self.set(x, 0, z, self.pal.wood);
                    }
                } else if moat {
                    self.set(x, 0, z, WATER);
                }
            }
        }
        if gate_top + 3 < h {
            for sx in [-1, 1] {
                let lx = cxi + sx * (gate_half + 2);
                self.set(lx, 2.min(h - 1), wz1, light);
                self.set(lx, 2.min(h - 1), wz0, light);
            }
        }
        if self.has(&["luz", "luces", "light", "lights", "antorcha"]) && wall_top + 2 < h {
            let mut x = 6i32;
            while x < w - 4 {
                if wall_top + 1 < h {
                    self.set(x, wall_top + 1, wz0, trim);
                    self.set(x, wall_top + 1, wz1, trim);
                    self.set(x, wall_top + 2, wz0, light);
                    self.set(x, wall_top + 2, wz1, light);
                }
                x += 10;
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree"]) && d >= 10 && w >= 24 {
            self.tree_at(tw + 2, 0, 0, 3, 2, OAK_LEAVES, LOG);
            self.tree_at(w - tw - 3, d - 1, 0, 3, 2, OAK_LEAVES, LOG);
        }
    }

    fn build_greenhouse(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let wood = self.pal.wood;
        let cxi = self.cxi();
        let czi = self.czi();
        let m = if w >= 14 && d >= 12 { 1 } else { 0 };
        let bx0 = m;
        let bx1 = w - 1 - m;
        let bz0 = m;
        let bz1 = d - 1 - m;
        if bx1 <= bx0 + 2 || bz1 <= bz0 + 2 {
            return;
        }
        let wall_top = (((h as f32 * 0.60) as i32).max(4)).min(h - 4).max(3);
        let frame = if trim != glass { trim } else { wood };
        let pane = if glass != 0 { glass } else { 10 };
        // Zócalo de ladrillo/piedra y suelo de tierra fértil.
        self.fill(bx0, 0, bz0, bx1, 0, bz1, base);
        self.fill(bx0 + 1, 1, bz0 + 1, bx1 - 1, 1, bz1 - 1, floor);
        // Muros acristalados con estructura de madera/metal.
        let door_half = if w >= 14 { 1 } else { 0 };
        let door_h = 3i32.min(wall_top - 1).max(2);
        for z in bz0..=bz1 {
            for x in bx0..=bx1 {
                let ring = x == bx0 || x == bx1 || z == bz0 || z == bz1;
                if !ring {
                    continue;
                }
                let corner = (x == bx0 || x == bx1) && (z == bz0 || z == bz1);
                let vpost = if z == bz0 || z == bz1 {
                    (x - bx0) % 4 == 0
                } else {
                    (z - bz0) % 4 == 0
                };
                for y in 1..=wall_top {
                    let b = if y == 1 {
                        base
                    } else if y == wall_top || y == 2 || corner || vpost {
                        frame
                    } else {
                        pane
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Puerta acristalada al sur.
        for y in 1..=door_h {
            for x in (cxi - door_half)..=(cxi + door_half) {
                self.set(x, y, bz1, if y == door_h { frame } else { pane });
            }
        }
        for y in 1..=door_h {
            for sx in [-1, 1] {
                self.set(cxi + sx * (door_half + 1), y, bz1, frame);
            }
        }
        // Tejado a dos aguas de vidrio con costillas.
        let ridge_along_z = (bz1 - bz0) >= (bx1 - bx0);
        let peak_y = (h - 1).max(wall_top);
        if peak_y > wall_top {
            self.gable_roof_with_gables(
                bx0, bz0, bx1, bz1, wall_top, peak_y, pane, pane, ridge_along_z,
            );
            let steps = peak_y - wall_top;
            if ridge_along_z {
                let mid = (bx0 + bx1) as f32 * 0.5;
                let half = (bx1 - bx0) as f32 * 0.5;
                let cz = mid.round() as i32;
                for z in bz0..=bz1 {
                    self.set(cz, peak_y, z, frame);
                }
                let mut z = bz0;
                while z <= bz1 {
                    for k in 1..=steps {
                        let y = wall_top + k;
                        let t = (k - 1) as f32 / steps as f32;
                        let hw = (half * (1.0 - t)).max(0.0);
                        let xa = (mid - hw).round() as i32;
                        let xb = (mid + hw).round() as i32;
                        self.set(xa, y, z, frame);
                        self.set(xb, y, z, frame);
                    }
                    z += 4;
                }
                // Hastiales con marco.
                for z in [bz0, bz1] {
                    for k in 1..=steps {
                        let y = wall_top + k;
                        let t = (k - 1) as f32 / steps as f32;
                        let hw = (half * (1.0 - t)).max(0.0);
                        let xa = (mid - hw).round() as i32;
                        let xb = (mid + hw).round() as i32;
                        self.set(xa, y, z, frame);
                        self.set(xb, y, z, frame);
                    }
                }
            } else {
                let mid = (bz0 + bz1) as f32 * 0.5;
                let half = (bz1 - bz0) as f32 * 0.5;
                let cz = mid.round() as i32;
                for x in bx0..=bx1 {
                    self.set(x, peak_y, cz, frame);
                }
                let mut x = bx0;
                while x <= bx1 {
                    for k in 1..=steps {
                        let y = wall_top + k;
                        let t = (k - 1) as f32 / steps as f32;
                        let hw = (half * (1.0 - t)).max(0.0);
                        let za = (mid - hw).round() as i32;
                        let zb = (mid + hw).round() as i32;
                        self.set(x, y, za, frame);
                        self.set(x, y, zb, frame);
                    }
                    x += 4;
                }
            }
        }
        // Jardineras interiores y plantas.
        let ix0 = bx0 + 2;
        let ix1 = bx1 - 2;
        let iz0 = bz0 + 2;
        let iz1 = bz1 - 2;
        if ix1 >= ix0 && iz1 >= iz0 {
            let mut z = iz0;
            while z <= iz1 {
                for x in [ix0, ix1] {
                    if (x - cxi).abs() > door_half + 1 {
                        self.set(x, 1, z, if (x + z) % 2 == 0 { base } else { trim });
                        self.set(x, 2, z, floor);
                        let plant = if (x + z + self.seed as i32) % 5 == 0 {
                            accent
                        } else if (x * 3 + z) % 7 == 0 {
                            ROSE
                        } else if (x + z) % 3 == 0 {
                            DANDELION
                        } else {
                            OAK_LEAVES
                        };
                        self.set(x, 3, z, plant);
                        if (x + z) % 4 == 0 {
                            self.set(x, 4.min(h - 1), z, OAK_LEAVES);
                        }
                    }
                }
                z += 3;
            }
            // Pasillo central y fuente/estanque.
            for z in bz0 + 1..=bz1 - 1 {
                for x in (cxi - 1)..=(cxi + 1) {
                    if self.get(x, 1, z) == floor {
                        let b = if (x + z) % 2 == 0 { base } else { trim };
                        self.set(x, 1, z, b);
                    }
                }
            }
            if self.has(&["fuente", "fountain", "agua", "water", "estanque"]) && (bz1 - bz0) >= 12 {
                let fz = (bz0 + bz1) / 2;
                let fr = 2i32.min((ix1 - ix0) / 3).max(1);
                for dz in -fr..=fr {
                    for dx in -fr..=fr {
                        if dx * dx + dz * dz <= fr * fr {
                            let x = cxi + dx;
                            let z = fz + dz;
                            if dx * dx + dz * dz >= (fr - 1).max(1).pow(2) {
                                self.set(x, 1, z, trim);
                            } else {
                                self.set(x, 1, z, WATER);
                            }
                        }
                    }
                }
                self.set(cxi, 2, fz, trim);
                self.set(cxi, 3, fz, WATER);
            }
            // Dos arbolitos interiores.
            if (ix1 - ix0) >= 6 && (iz1 - iz0) >= 8 {
                let th = (wall_top - 2).clamp(2, 4);
                self.tree_at(ix0 + 1, (iz0 + iz1) / 2 - 2, 1, th, 2, OAK_LEAVES, LOG);
                self.tree_at(ix1 - 1, (iz0 + iz1) / 2 + 2, 1, th, 2, OAK_LEAVES, LOG);
            }
        }
        // Escalón de entrada y farolillos.
        if bz1 + 1 < d {
            for x in (cxi - door_half - 1)..=(cxi + door_half + 1) {
                self.set(x, 0, bz1 + 1, base);
            }
        }
        if door_h + 3 < h {
            for sx in [-1, 1] {
                let lx = cxi + sx * (door_half + 2);
                if lx >= 0 && lx < w {
                    self.set(lx, 1.min(h - 1), bz1 + 1.min(d - 1 - bz1), trim);
                    self.set(lx, 2.min(h - 1), bz1 + 1.min(d - 1 - bz1), light);
                }
            }
        }
        let _ = wall;
        let _ = czi;
    }

    fn build_observatory(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let wood = self.pal.wood;
        let cx = self.cx();
        let cz = self.cz();
        let cxi = self.cxi();
        let czi = self.czi();
        let r_body = ((w.min(d) as f32 * 0.5) - 2.0).max(2.0).min(14.0);
        let wall_top = (((h as f32 * 0.46) as i32).max(4)).min(h - 7).max(4);
        let dome_base = (wall_top + 1).min(h - 1);
        let dome_avail = (h - 3 - dome_base).max(1) as f32;
        let dome_r = ((r_body * 0.80).max(1.8)).min(dome_avail).max(1.5);

        // Cimiento y zócalo.
        for y in 0..=1.min(wall_top) {
            let r = if y == 0 { r_body + 0.45 } else { r_body + 0.2 };
            self.disc(cx, cz, r, y, if y == 0 { base } else { trim });
        }
        // Muro cilíndrico hueco (grosor ~2) con franjas de sillería.
        for y in 2..=wall_top {
            let r_out = r_body;
            let r_in = (r_body - 1.9).max(0.5);
            for x in 0..w {
                for z in 0..d {
                    let dx = x as f32 + 0.5 - cx;
                    let dz = z as f32 + 0.5 - cz;
                    let d2 = dx * dx + dz * dz;
                    if d2 > (r_out + 0.25) * (r_out + 0.25) {
                        continue;
                    }
                    if d2 < r_in * r_in {
                        // Interior: suelo de la sala y terraza superior.
                        if y == 2 {
                            self.set(x, y, z, floor);
                        } else if y == wall_top - 1 && self.hash(x, y, z, 0x0B5) % 5 == 0 {
                            self.set(x, y, z, floor);
                        }
                        continue;
                    }
                    let b = if y == 2 || y == wall_top || y == wall_top - 1 || (y - 2) % 7 == 0 {
                        trim
                    } else if wall2 != wall && (y - 2) % 14 == 7 {
                        wall2
                    } else {
                        self.masonry(x, y, z)
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Terraza anular alrededor de la cúpula.
        for x in 0..w {
            for z in 0..d {
                let dx = x as f32 + 0.5 - cx;
                let dz = z as f32 + 0.5 - cz;
                let dist = (dx * dx + dz * dz).sqrt();
                if dist <= r_body + 0.3 {
                    self.set(x, wall_top, z, if dist >= r_body - 1.2 { trim } else { floor });
                }
                // Barandilla de la terraza.
                if wall_top + 1 < h
                    && dist <= r_body - 0.35
                    && dist >= r_body - 1.05
                    && self.get(x, wall_top + 1, z) == AIR
                {
                    let b = if (x + z) % 3 == 0 { trim } else { FENCE };
                    self.set(x, wall_top + 1, z, b);
                }
            }
        }
        // Puerta sur.
        let door_h = ((wall_top as f32 * 0.42) as i32).clamp(2, 5);
        let face_z = (cz + r_body - 0.65).floor() as i32;
        let door_w = if r_body >= 5.0 { 2 } else { 1 };
        for y in 1..=door_h + 1 {
            let zf = (cz + r_body - 1.0).floor() as i32;
            for dx in 0..door_w {
                let x = cxi - if door_w == 2 { 1 } else { 0 } + dx;
                let b = if y == door_h + 1 { trim } else if y >= door_h - 1 { accent } else { if y == 0 { base } else { wood } };
                self.set(x, y, zf, if y == 1 && dx == 0 { b } else { b });
                if y <= door_h {
                    self.set(x, y, zf - 1, AIR);
                }
            }
        }
        for y in 1..=door_h {
            for sx in [-1, 1] {
                let fx = cxi + sx * (door_w);
                self.set(fx, y, face_z, trim);
            }
        }
        if door_h + 2 < h {
            self.set(cxi, door_h + 2, (cz + r_body - 0.9).floor() as i32, light);
        }
        // Ventanas en dos alturas.
        let win_rows = [
            ((wall_top as f32 * 0.45) as i32).max(4),
            ((wall_top as f32 * 0.78) as i32).max(5),
        ];
        for &wy in &win_rows {
            if wy + 1 >= wall_top || wy < 3 {
                continue;
            }
            let r_off = (r_body - 0.7).floor() as i32;
            for k in 0..8 {
                let ang = k as f32 * std::f32::consts::TAU / 8.0 + 0.25;
                let ex = (cx + ang.cos() * r_body).floor() as i32;
                let ez = (cz + ang.sin() * r_body).floor() as i32;
                let _ = r_off;
                // Buscar la celda exterior de la pared en esa dirección.
                for y in [wy, wy + 1] {
                    if ex >= 0 && ex < w && ez >= 0 && ez < d && self.get(ex, y, ez) != AIR {
                        self.set(ex, y, ez, glass);
                    }
                }
                // Ajuste si el cálculo flotante cae dentro del muro.
                let ix = (cxi as f32 + ang.cos() * (r_body - 0.6)).round() as i32;
                let iz = (czi as f32 + ang.sin() * (r_body - 0.6)).round() as i32;
                if ix >= 0 && ix < w && iz >= 0 && iz < d {
                    if self.get(ix, wy, iz) != AIR && self.get(ix, wy, iz) != floor {
                        // Solo sustituir el muro exterior.
                        let dx = ix as f32 + 0.5 - cx;
                        let dz = iz as f32 + 0.5 - cz;
                        if (dx * dx + dz * dz).sqrt() > r_body - 1.8 {
                            self.set(ix, wy, iz, glass);
                            self.set(ix, wy + 1, iz, glass);
                        }
                    }
                }
            }
        }
        // Cúpula semiesférica.
        self.dome(cx, cz, dome_r, dome_base, trim, roof, None);
        // Ranura de observación orientada al sur (+Z) y telescopio.
        let top_y = (dome_base + dome_r.ceil() as i32).min(h - 1);
        for y in (dome_base + 2)..=top_y {
            for z in czi..d {
                for x in (cxi - 2)..=(cxi + 2) {
                    if x >= 0 && x < w && z >= 0 && z < d {
                        if self.get(x, y, z) == roof || self.get(x, y, z) == trim {
                            self.set(x, y, z, AIR);
                        }
                    }
                }
            }
        }
        // Ribetes metálicos de la ranura.
        for y in (dome_base + 2)..=top_y {
            for sx in [-3i32, 3i32] {
                let x = cxi + sx;
                if x < 0 || x >= w {
                    continue;
                }
                for z in czi..d {
                    if z < d && self.get(x, y, z) == AIR {
                        let dx = x as f32 + 0.5 - cx;
                        let dz = z as f32 + 0.5 - cz;
                        let dist = (dx * dx + dz * dz).sqrt();
                        if dist >= dome_r - 1.4 && y <= top_y {
                            self.set(x, y, z, accent);
                        }
                    }
                }
            }
        }
        // Telescopio inclinado hacia la ranura (sobresale de la cúpula).
        let steps = ((dome_r * 1.25) as i32).clamp(5, 16);
        let start_y = (dome_base + 2).min(h - 1);
        let start_z = (czi as i32 - 2).max(0);
        let end_y = top_y.saturating_sub(1).max(start_y);
        let end_z = (d - 1).max(start_z);
        for t in 0..=steps {
            let f = t as f32 / steps as f32;
            let y = start_y + ((end_y - start_y) as f32 * f).round() as i32;
            let z = start_z + ((end_z - start_z) as f32 * f).round() as i32;
            let b = if t == steps {
                light
            } else if t == steps - 1 {
                glass
            } else if t % 3 == 0 {
                accent
            } else {
                trim
            };
            for dx in 0..2 {
                let x = (cxi - 1 + dx).max(0);
                if x < w && y < h && z < d {
                    self.set(x, y, z, b);
                    if y + 1 < h {
                        self.set(x, y + 1, z, b);
                    }
                    if dx == 0 && z + 1 < d {
                        self.set(x, y, z + 1, b);
                    }
                }
            }
        }
        // Remate y luz superior.
        if top_y + 1 < h {
            self.set(cxi, top_y + 1, czi, accent);
        }
        if top_y + 2 < h {
            self.set(cxi, top_y + 2, czi, light);
        }
        // Faroles de acceso y jardín.
        for sx in [-1, 1] {
            let lx = cxi + sx * (door_w + 2);
            let lz = (face_z + 1).min(d - 1);
            if lx > 0 && lx < w - 1 && lz > 0 && self.get(lx, 0, lz) == AIR {
                self.set(lx, 0, lz, trim);
                self.set(lx, 1, lz, trim);
                self.set(lx, 2.min(h - 1), lz, light);
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree"]) && w >= 24 && d >= 24 {
            for (tx, tz) in [(0, 0), (w - 1, 0), (0, d - 1), (w - 1, d - 1)] {
                self.tree_at(tx, tz, 0, 3, 2, OAK_LEAVES, LOG);
            }
        }
    }

    fn build_factory(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();
        let m = if w >= 26 && d >= 20 { 2 } else { 1 };
        let bx0 = m.min((w - 3) / 2);
        let bx1 = (w - 1 - m).max(bx0 + 2).min(w - 2);
        let bz0 = m.min((d - 3) / 2);
        let bz1 = ((d as f32 * 0.78) as i32).max(bz0 + 2).min(d - 1 - (if d >= 18 { 2 } else { 0 }));
        if bx1 <= bx0 + 2 || bz1 <= bz0 + 2 {
            return;
        }
        let roof_h = ((h as f32 * 0.20) as i32).clamp(3, 8);
        let wall_top = (((h as f32 * 0.60) as i32).max(4)).min((h - roof_h - 3).max(4));
        let peak = (wall_top + roof_h).min(h - 2);
        let door_half = (((bx1 - bx0) as f32 * 0.09) as i32).clamp(1, 3);
        let door_h = (((wall_top as f32 * 0.42) as i32).max(2)).min(wall_top - 2);
        let door_top = door_h;

        // Suelo y muros de ladrillo con zócalo y cornisa.
        self.fill(bx0, 0, bz0, bx1, 0, bz1, floor);
        for y in 0..=wall_top {
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    let ring = x == bx0 || x == bx1 || z == bz0 || z == bz1;
                    if !ring {
                        continue;
                    }
                    let corner = (x == bx0 || x == bx1) && (z == bz0 || z == bz1);
                    let b = if y == 0 {
                        base
                    } else if y == 1 || y == wall_top || corner {
                        trim
                    } else {
                        self.masonry(x, y, z)
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Ventanales industriales en las cuatro fachadas.
        let wh = ((wall_top as f32 * 0.42) as i32).clamp(3, 7);
        let wy = ((wall_top - wh) / 2).max(3);
        let ww = 5i32;
        let win_rows = [wy];
        for &wy0 in &win_rows {
            if wy0 + wh >= wall_top {
                continue;
            }
            // Laterales.
            let mut z = bz0 + 3;
            while z + ww <= bz1 - 2 {
                for (xs, side) in [(bx0, -1i32), (bx1, 1i32)] {
                    let _ = side;
                    for dz in 0..ww {
                        for dy in 0..wh {
                            let border = dz == 0 || dz == ww - 1 || dy == 0 || dy == wh - 1;
                            let mullion = dz == ww / 2;
                            let b = if border || mullion { trim } else { glass };
                            self.set(xs, wy0 + dy, z + dz, b);
                        }
                    }
                }
                z += ww + 5;
            }
            // Fachada norte.
            let mut x = bx0 + 3;
            while x + ww <= bx1 - 2 {
                for dz in 0..ww {
                    let _ = dz;
                }
                for dx in 0..ww {
                    for dy in 0..wh {
                        let border = dx == 0 || dx == ww - 1 || dy == 0 || dy == wh - 1;
                        let mullion = dx == ww / 2;
                        let b = if border || mullion { trim } else { glass };
                        self.set(x + dx, wy0 + dy, bz0, b);
                    }
                }
                x += ww + 5;
            }
            // Fachada sur (evitar portón central).
            let mut x = bx0 + 3;
            while x + ww <= bx1 - 2 {
                if (x..x + ww).all(|xx| (xx - cxi).abs() > door_half + ww / 2 + 1) {
                    for dx in 0..ww {
                        for dy in 0..wh {
                            let border = dx == 0 || dx == ww - 1 || dy == 0 || dy == wh - 1;
                            let mullion = dx == ww / 2;
                            let b = if border || mullion { trim } else { glass };
                            self.set(x + dx, wy0 + dy, bz1, b);
                        }
                    }
                }
                x += ww + 5;
            }
        }
        // Portón corredero y muelle de carga al sur.
        for y in 0..=door_top {
            for x in (cxi - door_half)..=(cxi + door_half) {
                let b = if y == 0 {
                    base
                } else if y == door_top || (x - cxi) % 2 == 0 && y > door_top / 2 {
                    trim
                } else if y < 2 {
                    accent
                } else {
                    accent
                };
                self.set(x, y, bz1, b);
            }
        }
        for y in 0..=door_top + 1 {
            for sx in [-1, 1] {
                self.set(cxi + sx * (door_half + 1), y, bz1, trim);
            }
        }
        for x in (cxi - door_half - 1)..=(cxi + door_half + 1) {
            self.set(x, door_top + 1, bz1, accent);
        }
        if door_top + 3 < h {
            self.set(cxi, door_top + 3.min(h - 1 - door_top), bz1, light);
        }
        // Muelle/andén frontal y marquesina.
        let dock_z0 = bz1 + 1;
        if dock_z0 < d {
            for z in dock_z0..d {
                for x in (cxi - door_half - 2).max(0)..=(cxi + door_half + 2).min(w - 1) {
                    self.set(x, 0, z, if z == dock_z0 { trim } else { base });
                    if z == d - 1 || x == (cxi - door_half - 2).max(0) || x == (cxi + door_half + 2).min(w - 1) {
                        if h > 4 && z > dock_z0 {
                            for y in 1..=3.min(h - 1) {
                                self.set(x, y, z, if y == 3 { trim } else { FENCE });
                            }
                        }
                    }
                }
            }
            if door_top + 3 < h && dock_z0 + 2 < d {
                for x in (cxi - door_half - 2).max(0)..=(cxi + door_half + 2).min(w - 1) {
                    self.set(x, door_top + 2, dock_z0 + 1, trim);
                }
            }
        }
        // Tejado en diente de sierra (shed roof) con vidrieras orientadas.
        let tooth = (((bx1 - bx0) / 4) as i32).clamp(4, 10);
        for x in bx0..=bx1 {
            let pos = (x - bx0) % tooth;
            let local_h = if pos == tooth - 1 {
                roof_h
            } else {
                ((pos as f32 / (tooth - 1) as f32) * roof_h as f32).round() as i32
            };
            if pos == tooth - 1 {
                // Cara vertical acristalada del diente.
                for y in (wall_top + 1)..=(wall_top + local_h).min(h - 1) {
                    for z in bz0..=bz1 {
                        let b = if (z - bz0) % 5 == 0 || y == wall_top + local_h { trim } else { glass };
                        self.set(x, y, z, b);
                    }
                }
            } else {
                for z in bz0..=bz1 {
                    for y in (wall_top + 1)..=(wall_top + local_h).min(h - 1) {
                        let b = if y == wall_top + local_h && z % 4 != 3 {
                            roof
                        } else if y == wall_top + local_h {
                            trim
                        } else {
                            roof
                        };
                        self.set(x, y, z, b);
                    }
                }
            }
        }
        // Hastiales laterales del tejado.
        for z in [bz0, bz1] {
            for x in bx0..=bx1 {
                let pos = (x - bx0) % tooth;
                let local_h = if pos == tooth - 1 {
                    roof_h
                } else {
                    ((pos as f32 / (tooth - 1) as f32) * roof_h as f32).round() as i32
                };
                for y in (wall_top + 1)..=(wall_top + local_h).min(h - 1) {
                    if self.get(x, y, z) == AIR {
                        self.set(x, y, z, wall);
                    }
                }
            }
        }
        // Chimeneas altas con humo.
        let n_chim = if w >= 40 { 2 } else { 1 };
        let ch_top = (h - 4).max(peak.min(h - 1)).min(h - 1);
        for ci in 0..n_chim {
            let cx_ch = if n_chim == 1 {
                bx1 - 5
            } else if ci == 0 {
                bx0 + 4
            } else {
                bx1 - 6
            };
            let cz_ch = bz0 + 3;
            let chx = cx_ch.max(1).min(w - 3);
            let chz = cz_ch.max(1).min(d - 3);
            let ch_h = ch_top.max(peak + 1).min(h - 2);
            if ch_h <= 2 {
                continue;
            }
            for y in 0..=ch_h {
                for dz in 0..2 {
                    for dx in 0..2 {
                        let b = if y % 7 == 6 || y == ch_h {
                            trim
                        } else if y < 2 {
                            base
                        } else {
                            self.masonry(chx + dx, y, chz + dz)
                        };
                        self.set(chx + dx, y, chz + dz, b);
                    }
                }
            }
            // Humo blanco/gris sobre la boca.
            if ch_h + 1 < h {
                for k in 0..(h - 1 - ch_h).min(5) {
                    let sx = chx + 1 + (k / 2) as i32;
                    let sz = chz + (k % 2) as i32;
                    let y = ch_h + 1 + k.min(2);
                    if y < h && sx < w {
                        let b = if k % 2 == 0 { WHITE_WOOL } else { LIGHT_GRAY_WOOL };
                        self.set(sx, y, sz, b);
                        if y + 1 < h && k < 2 {
                            self.set(sx, y + 1, sz, if k == 0 { LIGHT_GRAY_WOOL } else { WHITE_WOOL });
                        }
                    }
                }
            }
        }
        // Tuberías, luces y detalles.
        if self.has(&["luz", "luces", "light", "lights", "farol"]) {
            for x in [cxi - door_half - 2, cxi + door_half + 2] {
                if x > 0 && x < w - 1 && dock_z0 < d {
                    self.set(x, 0, (bz1 + 1).min(d - 1), trim);
                    self.set(x, 1, (bz1 + 1).min(d - 1), trim);
                    self.set(x, 2, (bz1 + 1).min(d - 1), light);
                }
            }
        }
        if self.has(&["tuberia", "pipe", "tuberias", "industrial"]) && bx0 + 2 < bx1 - 2 {
            for x in (bx0 + 2..=bx1 - 2).step_by(2) {
                self.set(x, wall_top - 2, bz0 - 1.min(bz0), trim);
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree"]) && w >= 28 && d >= 20 {
            self.tree_at(0, 0, 0, 4, 2, OAK_LEAVES, LOG);
            self.tree_at(w - 1, 0, 0, 4, 2, OAK_LEAVES, LOG);
        }
        let _ = czi;
        let _ = glass;
    }

    fn build_barn(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let wood = self.pal.wood;
        let czi = self.czi();
        let m = if w >= 18 && d >= 16 { 1 } else { 0 };
        let barn_w = ((w as f32 * 0.72) as i32).clamp(7, (w - 3).max(7)).min(w);
        let bx0 = m;
        let bx1 = (bx0 + barn_w - 1).min(w - 2.max(m));
        let bx1 = if bx1 <= bx0 + 2 { (w - 2).max(bx0 + 2) } else { bx1 };
        let bz0 = m;
        let bz1 = (d - 1 - m).max(bz0 + 2).min(d - 1);
        if bx1 <= bx0 + 2 || bz1 <= bz0 + 1 {
            return;
        }
        let wall_top = (((h as f32 * 0.48) as i32).max(4)).min((h - 5).max(4));
        let peak = (((h - 4) as i32).max(wall_top + 1)).min(h - 2);
        let bcx = (bx0 + bx1) / 2;
        // Zócalo y muro rojo con esquinas y refuerzos blancos.
        self.fill(bx0, 0, bz0, bx1, 0, bz1, floor);
        for y in 0..=wall_top {
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    let ring = x == bx0 || x == bx1 || z == bz0 || z == bz1;
                    if !ring {
                        continue;
                    }
                    let corner = (x == bx0 || x == bx1) && (z == bz0 || z == bz1);
                    let b = if y == 0 || y == 1 {
                        if y == 1 { trim } else { base }
                    } else if corner || y == wall_top {
                        accent
                    } else if wall2 != wall && (x + y + z) % 37 == 0 {
                        wall2
                    } else {
                        wall
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Ventanas con marco blanco en los laterales.
        let wy = ((wall_top as f32 * 0.55) as i32).max(3);
        let mut z = bz0 + 3;
        while z <= bz1 - 3 {
            for xs in [bx0, bx1] {
                if wy + 1 < wall_top {
                    self.set(xs, wy, z, glass);
                    self.set(xs, wy + 1, z, glass);
                    self.set(xs, wy - 1, z, accent);
                    self.set(xs, wy + 2, z, accent);
                    self.set(xs, wy, z - 1, accent);
                    self.set(xs, wy, z + 1, accent);
                }
            }
            z += 5;
        }
        // Portón doble con cruz blanca y ventana del pajar.
        let door_half = (((bx1 - bx0) as f32 * 0.16) as i32).clamp(2, 4);
        let door_h = ((wall_top as f32 * 0.62) as i32).clamp(3, 8);
        for y in 1..=door_h {
            for x in (bcx - door_half)..=(bcx + door_half) {
                let dx = x - bcx;
                let dy = y - 1;
                let border = x == bcx - door_half || x == bcx + door_half || y == door_h || y == 1;
                let cross = (dx + dy).rem_euclid(5) == 0 || (dx - dy).rem_euclid(5) == 0;
                let b = if border || cross { accent } else { wood };
                self.set(x, y, bz1, b);
            }
        }
        for y in 1..=door_h {
            for sx in [-1, 1] {
                self.set(bcx + sx * (door_half + 1), y, bz1, accent);
            }
        }
        for x in (bcx - door_half - 1)..=(bcx + door_half + 1) {
            self.set(x, door_h + 1, bz1, accent);
            if door_h + 2 < wall_top {
                self.set(x, door_h + 2, bz1, trim);
            }
        }
        // Ventana/portillo del pajar en el frontón.
        let hay_y = (wall_top + 2).min(peak - 1);
        if hay_y > wall_top && hay_y < peak {
            let hw = ((bx1 - bx0) / 8).clamp(1, 2);
            for y in wall_top + 1..=hay_y {
                for x in (bcx - hw)..=(bcx + hw) {
                    let border = x == bcx - hw || x == bcx + hw || y == hay_y;
                    self.set(x, y, bz1, if border { accent } else { trim });
                }
            }
            if hay_y + 1 < peak {
                self.set(bcx, hay_y + 1, bz1, accent);
            }
        }
        // Tejado a dos aguas con hastiales rojos y ribete blanco.
        let ov = if m >= 1 { 1 } else { 0 };
        let rx0 = bx0 - ov;
        let rx1 = bx1 + ov;
        let rz0 = bz0 - ov;
        let rz1 = bz1 + ov;
        if peak > wall_top {
            self.gable_roof_with_gables(rx0, rz0, rx1, rz1, wall_top, peak, roof, wall, true);
            let steps = peak - wall_top;
            let mid = (rx0 + rx1) as f32 * 0.5;
            let half = (rx1 - rx0) as f32 * 0.5;
            let mid_x = mid.round() as i32;
            for z in rz0..=rz1 {
                self.set(mid_x, peak, z, accent);
            }
            for k in 1..=steps {
                let y = wall_top + k;
                let t = (k - 1) as f32 / steps as f32;
                let hw = (half * (1.0 - t)).max(0.0);
                let xa = (mid - hw).round() as i32;
                let xb = (mid + hw).round() as i32;
                for z in [rz0, rz1] {
                    self.set(xa, y, z, accent);
                    self.set(xb, y, z, accent);
                }
            }
        }
        // Cupulilla/veleta en la cumbrera.
        if peak + 1 < h {
            let cy = peak + 1;
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if self.get(bcx + dx, cy, czi + dz) == AIR {
                        self.set(bcx + dx, cy, czi + dz, accent);
                    }
                }
            }
            if cy + 1 < h {
                self.set(bcx, cy + 1, czi, trim);
                if cy + 2 < h {
                    self.set(bcx, cy + 2, czi, light);
                    self.set(bcx + 1, cy + 2, czi, accent);
                }
            }
        }
        // Silo cilíndrico a la derecha del granero.
        let sx0 = bx1 + 2;
        let sx1 = w - 1 - m;
        if sx1 >= sx0 {
            let scx = (sx0 + sx1 + 1) as f32 * 0.5;
            let sr = ((sx1 - sx0 + 1) as f32 * 0.5 - 0.15)
                .clamp(1.0, 5.0)
                .min((d as f32 * 0.5 - 1.2).max(1.0));
            let scz = czi as f32;
            let silo_top = (((h as f32 * 0.74) as i32).max(wall_top + 1)).min(h - 3);
            if sr >= 1.0 {
                for y in 0..=silo_top {
                    let b = if y <= 1 {
                        if y == 1 { trim } else { base }
                    } else if y % 6 == 0 || y == silo_top {
                        trim
                    } else if (y / 3) % 2 == 0 {
                        wall2
                    } else {
                        roof
                    };
                    self.disc(scx, scz, sr, y, b);
                }
                // Puerta/ventanilla del silo.
                let sfz = (scz + sr - 0.5).floor() as i32;
                for y in 2..=4.min(silo_top) {
                    self.set(scx.round() as i32, y, sfz, if y == 4 { trim } else { wood });
                }
                // Cúpula cónica de chapa.
                let cap_h = (sr.ceil() as i32).max(2).min((h - 1 - silo_top).max(1));
                self.disc(scx, scz, sr + 0.25, silo_top + 1, trim);
                self.cone(scx, scz, sr + 0.35, silo_top + 1, cap_h, roof);
                let cap_top = (silo_top + 1 + cap_h).min(h - 1);
                self.set(scx.round() as i32, cap_top, scz.round() as i32, accent);
                if cap_top + 1 < h {
                    self.set(scx.round() as i32, cap_top + 1, scz.round() as i32, light);
                }
                // Escalera lateral del silo.
                for y in 2..=silo_top.min(h - 1) {
                    for k in 0..(sr.round() as i32).max(1) {
                        let _ = k;
                        let lx = (scx - sr - 0.4).floor() as i32;
                        if y % 2 == 0 {
                            self.set(lx, y, scz.floor() as i32 + (y / 4) % 3 - 1, trim);
                        }
                    }
                }
            }
        }
        // Camino de acceso, fardos de heno y luces.
        if m >= 1 {
            for z in bz1 + 1..=d - 1 {
                for x in (bcx - door_half - 1)..=(bcx + door_half + 1) {
                    self.set(x, 0, z, if (x + z) % 4 == 0 { trim } else { floor });
                }
            }
            for sx in [-1, 1] {
                let lx = bcx + sx * (door_half + 2);
                if lx > bx0 && lx < bx1 && bz1 + 1 < d {
                    if self.get(lx, 1, bz1 + 1) == AIR && h > 3 {
                        self.set(lx, 0, bz1 + 1, trim);
                        self.set(lx, 1, bz1 + 1, trim);
                        self.set(lx, 2.min(h - 1), bz1 + 1, light);
                    }
                }
            }
        }
        if self.has(&["heno", "hay", "paja", "fardo"]) || !self.has(&["sin_heno"]) {
            let hx = (bx1 + 1).max(bx0 + 1);
            if hx < w && (bx1 + 1) < sx0 {
                let hy = 0;
                self.set(hx, hy, bz1, YELLOW_WOOL);
                self.set(hx, hy + 1.min(h - 1), bz1, YELLOW_WOOL);
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree"]) && w >= 24 && d >= 20 {
            self.tree_at(0, d - 1, 0, 3, 2, OAK_LEAVES, LOG);
            self.tree_at(w - 1, d - 1, 0, 3, 2, OAK_LEAVES, LOG);
        }
    }

    fn build_civic(&mut self) {
        let w = self.sx();
        let d = self.sz();
        let h = self.sy();
        let wall = self.pal.wall;
        let wall2 = self.pal.wall2;
        let roof = self.pal.roof;
        let accent = self.pal.accent;
        let trim = self.pal.trim;
        let floor = self.pal.floor;
        let glass = self.pal.glass;
        let light = self.pal.light;
        let base = self.pal.base;
        let cxi = self.cxi();
        let czi = self.czi();
        let front_steps = if d >= 24 { 3 } else if d >= 16 { 2 } else { 1 };
        let bx0 = 1;
        let bx1 = w - 2;
        let bz0 = 1;
        let bz1 = (d - 1 - front_steps).max(bz0 + 2).min(d - 2);
        if bx1 <= bx0 + 2 || bz1 <= bz0 + 1 {
            return;
        }
        let wall_top = (((h as f32 * 0.50) as i32).max(4)).min((h - 7).max(4));
        let roof_h = (((bx1 - bx0) as f32 * 0.16) as i32).clamp(2, 5);
        let peak = (wall_top + roof_h).min(h - 5).max(wall_top + 1);
        let door_half = (((bx1 - bx0) as f32 * 0.07) as i32).clamp(1, 3);
        let door_h = ((wall_top as f32 * 0.35) as i32).clamp(2, 5);
        let cw = (((bx1 - bx0) as f32 * 0.36) as i32).clamp(5, 18);

        // Suelo y muros clásicos con zócalo, pilastras y cornisa.
        self.fill(bx0, 0, bz0, bx1, 0, bz1, floor);
        for y in 0..=wall_top {
            for z in bz0..=bz1 {
                for x in bx0..=bx1 {
                    let ring = x == bx0 || x == bx1 || z == bz0 || z == bz1;
                    if !ring {
                        continue;
                    }
                    let corner = (x == bx0 || x == bx1) && (z == bz0 || z == bz1);
                    let pilaster = if z == bz0 || z == bz1 {
                        (x - bx0) % 6 == 0
                    } else {
                        (z - bz0) % 6 == 0
                    };
                    let b = if y <= 1 {
                        if y == 1 { trim } else { base }
                    } else if y == wall_top || y == wall_top - 1 || y == 2 {
                        trim
                    } else if corner || pilaster {
                        trim
                    } else if wall2 != wall && y == wall_top / 2 {
                        wall2
                    } else {
                        self.masonry(x, y, z)
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Escalinata frontal.
        let stairs_half = (cw / 2 + 2).min(w / 2 - 2).max(1);
        for k in 0..front_steps.max(1) {
            let z = bz1 + 1 + k;
            if z >= d {
                break;
            }
            let top = if front_steps >= 2 { (1 - k / 2).max(0) } else { 0 };
            for y in 0..=top {
                for x in (cxi - stairs_half)..=(cxi + stairs_half) {
                    self.set(x, y, z, if y == top && k == 0 { trim } else { base });
                }
            }
        }
        // Ventanas en dos plantas.
        let floors = if wall_top >= 15 { 2 } else { 1 };
        let band = ((wall_top - 4) / floors).max(4);
        for lvl in 0..floors {
            let wy = 3 + lvl * band + 1;
            if wy + 2 > wall_top - 2 {
                continue;
            }
            for x in (bx0 + 2..=bx1 - 2).step_by(4) {
                let central = (x - cxi).abs() <= cw / 2 + 1 && lvl == 0;
                if !central {
                    for dx in 0..2 {
                        if x + dx <= bx1 - 1 {
                            self.set(x + dx, wy, bz1, glass);
                            self.set(x + dx, wy + 1, bz1, glass);
                            self.set(x + dx, wy + 2, bz1, trim);
                            self.set(x + dx, wy, bz0, glass);
                            self.set(x + dx, wy + 1, bz0, glass);
                            self.set(x + dx, wy + 2, bz0, trim);
                        }
                    }
                }
            }
            for z in (bz0 + 2..=bz1 - 2).step_by(4) {
                for xs in [bx0, bx1] {
                    self.set(xs, wy, z, glass);
                    self.set(xs, wy + 1, z, glass);
                    self.set(xs, wy + 2, z, trim);
                }
            }
        }
        // Pórtico central con columnas y entablamento.
        let col_n = (cw / 4).clamp(2, 5);
        let z_port = (bz1 + 1).min(d - 1);
        let ent_y = (wall_top - 1).min(h - 1);
        if front_steps >= 1 {
            for ci in 0..col_n {
                let t = if col_n <= 1 { 0.5 } else { ci as f32 / (col_n - 1) as f32 };
                let x = (cxi - cw / 2) + (t * cw as f32).round() as i32;
                for y in 2..=ent_y {
                    let b = if y == 2 || y == ent_y { trim } else { wall2 };
                    self.set(x, y, z_port, b);
                }
            }
            for x in (cxi - cw / 2 - 1).max(0)..=(cxi + cw / 2 + 1).min(w - 1) {
                self.set(x, ent_y, z_port, trim);
                if ent_y >= 1 {
                    self.set(x, ent_y - 1, z_port, accent);
                }
            }
        }
        // Portón principal.
        for y in 0..=door_h {
            for x in (cxi - door_half)..=(cxi + door_half) {
                let b = if y == door_h {
                    trim
                } else if y == 0 {
                    base
                } else {
                    accent
                };
                self.set(x, y, bz1, b);
            }
        }
        for y in 0..=door_h {
            for sx in [-1, 1] {
                self.set(cxi + sx * (door_half + 1), y, bz1, trim);
            }
        }
        if door_h + 1 < h {
            self.set(cxi, door_h + 1, bz1, light);
        }
        // Tejado a dos aguas con frontón.
        if peak > wall_top {
            self.gable_roof_with_gables(
                bx0, bz0, bx1, bz1, wall_top, peak, roof, wall, true,
            );
            for z in bz0..=bz1 {
                self.set(cxi, peak, z, trim);
            }
            // Emblema circular en el frontón sur.
            let ey = ((wall_top + peak) as f32 * 0.5) as i32;
            let er = (((peak - wall_top) as f32 * 0.35) as i32).clamp(1, 2);
            for dy in -er..=er {
                for dx in -er..=er {
                    if dx * dx + dy * dy <= er * er {
                        let y = ey + dy;
                        if y > wall_top && y < peak && bz1 >= 0 && bz1 < d {
                            self.set(cxi + dx, y, bz1, if dx == 0 && dy == 0 { accent } else { glass });
                        }
                    }
                }
            }
        }
        // Torre del reloj elevada.
        let tw = ((w.min(d) as f32 * 0.22) as i32).clamp(4, 9).min((h - wall_top - 2).max(4));
        let tw = tw.min((bx1 - bx0 - 2).max(4)).min((bz1 - bz0 - 2).max(4));
        let tx0 = (cxi - tw / 2).max(bx0 + 1);
        let tx1 = (tx0 + tw - 1).min(bx1 - 1);
        let tz0 = (czi - tw / 2).max(bz0 + 1);
        let tz1 = (tz0 + tw - 1).min(bz1 - 1);
        let tower_top = (((h as f32 * 0.80) as i32).max(wall_top + 2)).min(h - 3);
        let tower_base = (wall_top - 1).max(1);
        for y in tower_base..=tower_top {
            for z in tz0..=tz1 {
                for x in tx0..=tx1 {
                    let ring = x == tx0 || x == tx1 || z == tz0 || z == tz1;
                    if !ring {
                        continue;
                    }
                    let corner = (x == tx0 || x == tx1) && (z == tz0 || z == tz1);
                    let b = if y == tower_top || y == tower_top - 1 || y % 7 == 0 || corner {
                        trim
                    } else {
                        self.masonry(x, y, z)
                    };
                    self.set(x, y, z, b);
                }
            }
        }
        // Esfera/reloj en las cuatro caras de la torre.
        let clock_y = (tower_top - 3).max(tower_base + 1);
        let tcx = (tx0 + tx1) / 2;
        let tcz = (tz0 + tz1) / 2;
        for (fx, fz, on_z) in [
            (tcx, tz1, false),
            (tcx, tz0, false),
            (tx0, tcz, true),
            (tx1, tcz, true),
        ] {
            for dy in -1..=1 {
                for ds in -1..=1 {
                    if dy * dy + ds * ds > 2 {
                        continue;
                    }
                    let (x, z) = if on_z { (fx + ds, fz) } else { (fx, fz + ds) };
                    self.set(x, clock_y + dy, z, if dy == 0 && ds == 0 { accent } else { glass });
                }
            }
            let (x, z) = if on_z { (fx, fz) } else { (fx, fz) };
            self.set(x, clock_y, z, glass);
            self.set(x + if on_z { 0 } else { 1 }, clock_y + 1, z + if on_z { 1 } else { 0 }, trim);
            let _ = base;
        }
        // Ventanas de la torre y campanario.
        for wy in [tower_base + 2, clock_y - 3] {
            if wy > tower_base && wy + 1 < tower_top {
                for x in (tx0 + 2..=tx1 - 2).step_by(3) {
                    self.set(x, wy, tz1, glass);
                    self.set(x, wy, tz0, glass);
                }
                for z in (tz0 + 2..=tz1 - 2).step_by(3) {
                    self.set(tx0, wy, z, glass);
                    self.set(tx1, wy, z, glass);
                }
            }
        }
        if tower_top + 1 < h {
            for z in tz0..=tz1 {
                for x in tx0..=tx1 {
                    if (x == tx0 || x == tx1 || z == tz0 || z == tz1) && (x + z) % 2 == 0 {
                        self.set(x, tower_top + 1, z, trim);
                    }
                }
            }
            let rb = (tower_top + 2).min(h - 1);
            let avail = (h - 1 - rb).max(0);
            if avail > 0 {
                let half = (tw as f32 * 0.5 + 0.25).min(3.5).max(1.0);
                let rh = avail.min((tw as f32 * 0.45).round() as i32 + 1).max(1).min(avail);
                let tcx_f = (tx0 + tx1 + 1) as f32 * 0.5;
                let tcz_f = (tz0 + tz1 + 1) as f32 * 0.5;
                self.hip_roof(tcx_f, tcz_f, half, half, rb, rh, roof, accent);
                let top = (rb + rh - 1).min(h - 1);
                if top + 1 < h {
                    self.set(tcx, top + 1, tcz, trim);
                }
                if top + 2 < h {
                    self.set(tcx, top + 2, tcz, light);
                }
            }
        }
        // Faroles de la escalinata y árboles.
        for sx in [-1, 1] {
            let lx = cxi + sx * (stairs_half + 1).min((w / 2 - 1).max(1));
            let lz = (bz1 + 1).min(d - 1);
            if lx > 0 && lx < w - 1 && h > 3 {
                if self.get(lx, 0, lz) == AIR {
                    self.set(lx, 0, lz, trim);
                    self.set(lx, 1, lz, trim);
                    self.set(lx, 2, lz, light);
                }
            }
        }
        if self.has(&["jardin", "garden", "arbol", "tree", "bandera", "flag"]) && d >= 20 {
            let tz = (bz0 + bz1) / 2;
            if w >= 24 {
                self.tree_at(0, tz, 0, 4, 2, OAK_LEAVES, LOG);
                self.tree_at(w - 1, tz, 0, 4, 2, OAK_LEAVES, LOG);
            }
        }
        let _ = czi;
    }
}


/// Estadísticas de exportación a malla OBJ/MTL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObjStats {
    pub vertices: usize,
    pub faces: usize,
    pub materials: usize,
}

/// Exporta el volumen como malla 3D real (.obj + .mtl con materiales por
/// bloque) usando caras visibles y fusión greedy de rectángulos coplanares.
/// El resultado se abre en Blender u otros visores 3D.
pub fn export_obj_mtl(
    vol: &Volume,
    path: &str,
    name: &str,
) -> Result<ObjStats, String> {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;

    struct DirSpec {
        d: usize,
        sign: i32,
        u_axis: usize,
        v_axis: usize,
        origin: [f32; 3],
    }
    // Cada cara: normal = +eje o -eje; (u_axis,v_axis) con cross(u,v)=normal.
    let specs: [DirSpec; 6] = [
        DirSpec { d: 0, sign: 1, u_axis: 1, v_axis: 2, origin: [1.0, 0.0, 0.0] }, // +X
        DirSpec { d: 0, sign: -1, u_axis: 2, v_axis: 1, origin: [0.0, 0.0, 0.0] }, // -X
        DirSpec { d: 1, sign: 1, u_axis: 2, v_axis: 0, origin: [0.0, 1.0, 0.0] }, // +Y
        DirSpec { d: 1, sign: -1, u_axis: 0, v_axis: 2, origin: [0.0, 0.0, 0.0] }, // -Y
        DirSpec { d: 2, sign: 1, u_axis: 0, v_axis: 1, origin: [0.0, 0.0, 1.0] }, // +Z
        DirSpec { d: 2, sign: -1, u_axis: 1, v_axis: 0, origin: [0.0, 0.0, 0.0] }, // -Z
    ];
    let normals: [[f32; 3]; 6] = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let dims = [vol.sx, vol.sy, vol.sz];
    let mut verts: Vec<[f32; 3]> = Vec::new();
    // material -> (normal_index, [idx;4]) con índices 1-based en OBJ.
    let mut mat_faces: BTreeMap<u8, Vec<(usize, [usize; 4])>> = BTreeMap::new();
    for (di, sp) in specs.iter().enumerate() {
        let (du, dv) = (dims[sp.u_axis], dims[sp.v_axis]);
        for layer in 0..dims[sp.d] {
            let mut mask = vec![0u8; du * dv];
            let neighbor_layer = layer as i32 + sp.sign;
            for iv in 0..dv {
                for iu in 0..du {
                    let mut pos = [0usize; 3];
                    pos[sp.d] = layer;
                    pos[sp.u_axis] = iu;
                    pos[sp.v_axis] = iv;
                    let b = vol.get(pos[0], pos[1], pos[2]);
                    if b == AIR {
                        continue;
                    }
                    let exposed = if neighbor_layer < 0
                        || neighbor_layer >= dims[sp.d] as i32
                    {
                        true
                    } else {
                        let mut np = pos;
                        np[sp.d] = neighbor_layer as usize;
                        vol.get(np[0], np[1], np[2]) == AIR
                    };
                    if exposed {
                        mask[iu + iv * du] = b;
                    }
                }
            }
            for iv in 0..dv {
                for iu in 0..du {
                    let b = mask[iu + iv * du];
                    if b == 0 {
                        continue;
                    }
                    let mut w = 1usize;
                    while iu + w < du && mask[iu + w + iv * du] == b {
                        w += 1;
                    }
                    let mut h = 1usize;
                    'grow: while iv + h < dv {
                        for k in 0..w {
                            if mask[iu + k + (iv + h) * du] != b {
                                break 'grow;
                            }
                        }
                        h += 1;
                    }
                    for dyy in 0..h {
                        for dxx in 0..w {
                            mask[iu + dxx + (iv + dyy) * du] = 0;
                        }
                    }
                    let mut base = [0.0f32; 3];
                    let mut pos = [0usize; 3];
                    pos[sp.d] = layer;
                    pos[sp.u_axis] = iu;
                    pos[sp.v_axis] = iv;
                    for k in 0..3 {
                        base[k] = pos[k] as f32 + sp.origin[k];
                    }
                    let p0 = base;
                    let mut p1 = base;
                    let mut p3 = base;
                    p1[sp.u_axis] += w as f32;
                    p3[sp.v_axis] += h as f32;
                    let mut p2 = p1;
                    p2[sp.v_axis] += h as f32;
                    let start = verts.len() + 1;
                    verts.extend_from_slice(&[p0, p1, p2, p3]);
                    mat_faces.entry(b).or_default().push((di, [start, start + 1, start + 2, start + 3]));
                }
            }
        }
    }
    if verts.is_empty() {
        return Err("el volumen está vacío: no hay malla que exportar".into());
    }
    let parent = Path::new(path);
    let mtl_path = parent.with_extension("mtl");
    let mtl_name = mtl_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("modelo.mtl")
        .to_string();
    if let Some(dir) = parent.parent() {
        if !dir.as_os_str().is_empty() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let mut obj = String::with_capacity(verts.len() * 24);
    let safe_name: String = name
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect();
    obj.push_str("# Malla 3D generada por MapForge — MineRust\n");
    obj.push_str(&format!("# {} bloques -> {} caras\n", vol.non_air(), {
        let mut n = 0usize;
        for v in mat_faces.values() {
            n += v.len();
        }
        n
    }));
    obj.push_str(&format!("mtllib {}\n", mtl_name));
    obj.push_str(&format!("o {}\n", if safe_name.is_empty() { "modelo" } else { &safe_name }));
    for v in &verts {
        obj.push_str(&format!("v {:.4} {:.4} {:.4}\n", v[0], v[1], v[2]));
    }
    for n in &normals {
        obj.push_str(&format!("vn {:.1} {:.1} {:.1}\n", n[0], n[1], n[2]));
    }
    let mut total_faces = 0usize;
    for (id, faces) in &mat_faces {
        obj.push_str(&format!("g block_{}\nusemtl block_{}\ns off\n", id, id));
        for &(ni, idx) in faces {
            obj.push_str(&format!(
                "f {}//{} {}//{} {}//{} {}//{}\n",
                idx[0], ni + 1, idx[1], ni + 1, idx[2], ni + 1, idx[3], ni + 1
            ));
            total_faces += 1;
        }
    }
    let mut mtl = String::new();
    mtl.push_str("# Materiales por bloque — MapForge / MineRust\n");
    for &id in mat_faces.keys() {
        let c = blocks::block_rgb(id);
        let r = c[0] as f32 / 255.0;
        let g = c[1] as f32 / 255.0;
        let b = c[2] as f32 / 255.0;
        let d = if matches!(id, 10 | 141 | 140) { 0.62 } else { 1.0 };
        mtl.push_str(&format!(
            "newmtl block_{}\n# {}\nKa {:.4} {:.4} {:.4}\nKd {:.4} {:.4} {:.4}\nKs 0.04 0.04 0.04\nNs 12.0\nd {:.2}\nillum 1\n\n",
            id, blocks::block_name(id), r * 0.25, g * 0.25, b * 0.25, r, g, b, d
        ));
    }
    fs::write(&mtl_path, mtl).map_err(|e| format!("no se pudo escribir '{}': {}", mtl_path.display(), e))?;
    fs::write(path, obj).map_err(|e| format!("no se pudo escribir '{}': {}", path, e))?;
    Ok(ObjStats {
        vertices: verts.len(),
        faces: total_faces,
        materials: mat_faces.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_from_json(s: &str) -> Result<DesignPlan, String> {
        let v = Value::parse(s)?;
        DesignPlan::from_json(&v)
    }

    #[test]
    fn plan_acepta_alias_espanol_paleta_y_rasgos() {
        let p = plan_from_json(
            r#"{
                "name": "Castillo de Prueba",
                "tipo": "castillo",
                "estilo": "GÓTICO",
                "ancho": 40, "fondo": 36, "altura": 44,
                "paleta": {
                    "pared": "Stone Brick",
                    "pared2": "mossy_stone_brick",
                    "tejado": "Bricks",
                    "acento": "red_wool",
                    "marco": 1,
                    "suelo": "cobblestone",
                    "luz": "Glowstone",
                    "madera": "Oak Planks",
                    "cimiento": "Cobblestone"
                },
                "rasgos": ["torres", "banderas rojas", "foso", "sin_bandera", "luz"],
                "seed": 99
            }"#,
        )
        .unwrap();
        assert_eq!(p.name, "Castillo de Prueba");
        assert_eq!(p.kind, "castle");
        assert_eq!(p.style, "gotico");
        assert_eq!((p.width, p.depth, p.height), (40, 36, 44));
        assert_eq!(p.seed, 99);
        assert_eq!(p.palette.wall, 109);
        assert_eq!(p.palette.wall2, 193);
        assert_eq!(p.palette.accent, 180);
        assert_eq!(p.palette.trim, 1);
        assert!(p.features.iter().any(|f| f == "torres"));
        assert!(p.features.iter().any(|f| f == "foso"));
        // Los rasgos se normalizan a minúsculas con guiones bajos.
        assert!(p.features.iter().any(|f| f.contains("banderas_rojas")));
    }

    #[test]
    fn plan_rechaza_tipo_desconocido_y_ajusta_dimensiones() {
        assert!(plan_from_json(r#"{"kind":"ovni_inventado"}"#).is_err());
        assert!(plan_from_json("no es objeto").is_err());
        let p = plan_from_json(
            r#"{"kind":"casa","width":999,"depth":1,"height":9999,"palette":{"wall":"Agua","floor":"Bricks"}}"#,
        )
        .unwrap();
        assert_eq!(p.kind, "house");
        assert!(p.width <= 176 && p.depth >= 9 && p.height <= 116);
        // Un bloque no construible en pared se ignora y queda el de por defecto.
        assert_eq!(p.palette.wall, 5);
        assert_eq!(p.palette.floor, 186);
        assert_eq!(p.palette.glass, 10);
    }

    #[test]
    fn todos_los_tipos_generan_volumen_con_rasgos() {
        for kind in DESIGN_KINDS {
            let (w, d, h) = default_dims(kind);
            let json = format!(
                r#"{{"name":"Prueba {}","kind":"{}","width":{},"depth":{},"height":{},"features":["torres","banderas","jardin","luces","cupula","aguja","columnas","chimenea","agua","valla","escalonada","obelisco","espada","corona","andamio"]}}"#,
                kind, kind, w, d, h
            );
            let p = plan_from_json(&json).unwrap();
            let vol = generate(&p).unwrap_or_else(|e| panic!("{}: {}", kind, e));
            assert_eq!(
                (vol.sx, vol.sy, vol.sz),
                (p.width, p.height, p.depth),
                "dimensiones de {}",
                kind
            );
            assert!(
                vol.non_air() > 50,
                "{} generó muy pocos bloques ({})",
                kind,
                vol.non_air()
            );
            assert_eq!(vol.get(vol.sx - 1, 0, 0), vol.get(vol.sx - 1, 0, 0));
        }
    }

    #[test]
    fn dimensiones_pequenas_no_panican() {
        for kind in DESIGN_KINDS {
            let json = format!(
                r#"{{"kind":"{}","width":12,"depth":12,"height":16,"features":["torres","banderas","jardin","luces","cupula","aguja","columnas","chimenea","agua","valla","escalonada","obelisco","espada","corona","andamio","casa_arbol"]}}"#,
                kind
            );
            let p = plan_from_json(&json).unwrap();
            let vol = generate(&p).unwrap_or_else(|e| panic!("{} pequeño: {}", kind, e));
            assert_eq!((vol.sx, vol.sy, vol.sz), (12, 16, 12));
            assert!(vol.non_air() > 0, "{} pequeño vacío", kind);
        }
    }

    #[test]
    fn estilos_moderno_japones_egipcio_e_invernal_cambian_paleta() {
        let house = default_palette("house", "moderno contemporaneo");
        assert_eq!(house.wall, LIGHT_GRAY_WOOL);
        assert_eq!(house.roof, GRAY_WOOL);
        let castle = default_palette("castle", "japonés medieval");
        assert_eq!(castle.wall, 182);
        assert_eq!(castle.roof, 33);
        let temple = default_palette("temple", "egipcio faraónico");
        assert_eq!(temple.wall, 182);
        assert_eq!(temple.accent, 170);
        let tower = default_palette("tower", "invernal helado");
        assert_eq!(tower.wall, 141);
        assert_eq!(tower.roof, 177);
    }

    #[test]
    fn rasgos_negativos_y_positivos_funcionan() {
        // El castillo por defecto ondea banderas; "sin_bandera" las elimina.
        let base = plan_from_json(r#"{"kind":"castle","width":32,"depth":32,"height":36}"#).unwrap();
        let mut no_flags = base.clone();
        no_flags.features = vec!["sin_bandera".into()];
        let v0 = generate(&base).unwrap();
        let v1 = generate(&no_flags).unwrap();
        assert_ne!(v0.blocks, v1.blocks, "sin_bandera debe cambiar el diseño");
        // Un rasgo positivo sigue funcionando con plurales en español.
        let mut tower = plan_from_json(r#"{"kind":"tower","width":16,"depth":16,"height":34}"#).unwrap();
        tower.features = vec!["almenas".into()];
        let vt = generate(&tower).unwrap();
        assert!(vt.non_air() > 100);
    }

    #[test]
    fn exporta_obj_mtl_greedy_valido() {
        let mut v = Volume::new(2, 2, 2);
        for y in 0..2 {
            for z in 0..2 {
                for x in 0..2 {
                    v.set(x, y, z, 1);
                }
            }
        }
        let dir = std::env::temp_dir().join(format!(
            "mapforge_obj_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let obj_path = dir.join("cubo.obj");
        let stats = export_obj_mtl(&v, obj_path.to_str().unwrap(), "Cubo Prueba").unwrap();
        // Un cubo macizo 2×2×2 se fusiona en 6 caras (una por dirección).
        assert_eq!(stats.faces, 6);
        assert_eq!(stats.vertices, 24);
        assert_eq!(stats.materials, 1);
        let obj = std::fs::read_to_string(&obj_path).unwrap();
        let mtl = std::fs::read_to_string(dir.join("cubo.mtl")).unwrap();
        assert!(obj.contains("mtllib cubo.mtl"));
        assert!(obj.contains("o Cubo_Prueba"));
        assert!(obj.contains("usemtl block_1"));
        assert_eq!(obj.lines().filter(|l| l.starts_with("v ")).count(), 24);
        assert_eq!(obj.lines().filter(|l| l.starts_with("f ")).count(), 6);
        assert!(obj.contains("//1 ") || obj.contains("//1\n"));
        assert!(mtl.contains("newmtl block_1"));
        assert!(mtl.contains("Kd 0.5020 0.5020 0.5020"));
        // Coordenadas dentro de la caja 0..2.
        for line in obj.lines().filter(|l| l.starts_with("v ")) {
            for tok in line.split_whitespace().skip(1) {
                let val: f32 = tok.parse().unwrap();
                assert!((0.0..=2.0).contains(&val), "vértice fuera de caja: {}", line);
            }
        }
        // Volumen vacío -> error claro.
        assert!(export_obj_mtl(&Volume::new(2, 2, 2), dir.join("vacio.obj").to_str().unwrap(), "x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
