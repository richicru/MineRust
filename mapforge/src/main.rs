//! MapForge — aplicación externa para generar y editar mapas de MineRust
//! a partir de modelos 3D (OBJ/STL), fotografías (PNG/BMP/PPM/JPEG vía
//! ImageMagick/ffmpeg) o estructuras grandes procedurales (Coliseo).

mod blocks;
mod colosseum;
mod design;
mod image;
mod json;
mod mapdoc;
mod mesh;
mod photo;
mod preview;
mod render;
mod volume;

use mapdoc::{MapDoc, DEFAULT_GROUND_Y, MAP_HEIGHT, MAP_SIZE_X, MAP_SIZE_Z};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process::ExitCode;
use volume::Volume;

const USAGE: &str = r#"MapForge — generador y editor externo de mapas para MineRust 0.7.0

Uso:
  mapforge list-blocks
  mapforge info <mapa.mcworld>
  mapforge preview <mapa.mcworld> <vista.png> [--view top|front|side] [--scale 3]

Mapa plano vacío:
  mapforge blank --out <mapa.mcworld> [--name "Mi mapa"] [--seed 1337]

Generar una construcción:
  mapforge colosseum [--out <mapa.mcworld> | --into <mapa.mcworld>] [--structure <s.mcstruct>]
                     [--width 170] [--bays 60] [--name "Coliseo"] [--seed 1337] [--at x,y,z]
  mapforge model <archivo.obj|.stl> [--out <mapa.mcworld> | --into <mapa.mcworld>]
                     [--structure <s.mcstruct>] [--size 120] [--max-height 110]
                     [--up y|z] [--material bloque] [--solid] [--fill-block bloque]
                     [--no-clean] [--name N] [--seed N] [--at x,y,z]
  mapforge photo <foto.png|.jpg|.bmp|.ppm> [--out <mapa.mcworld> | --into <mapa.mcworld>]
                     [--structure <s.mcstruct>] [--width 120] [--max-height 96]
                     [--style relief|facade|mosaic] [--depth 5] [--no-dither]
                     [--no-plinth] [--name N] [--seed N] [--at x,y,z]
  mapforge design <plan.json> [--out <mapa.mcworld> | --into <mapa.mcworld>]
                     [--structure <s.mcstruct>] [--obj <modelo.obj>]
                     [--preview <vista.png>] [--preview-width 960] [--preview-height 720]
                     [--yaw 35] [--pitch 27] [--name N] [--seed N] [--at x,y,z]

Render e imágenes:
  mapforge render <mapa.mcworld|estructura.mcstruct> <salida.png>
                     [--view iso|top|front|side] [--width 960] [--height 720]
                     [--yaw 35] [--pitch 27] [--scale 3]
  mapforge image-info <imagen>       (dimensiones y paleta de bloques en JSON)
  mapforge image-resize <imagen> <salida.png> [--max 1024]
  mapforge obj <mapa.mcworld|estructura.mcstruct> <salida.obj> [--name N]

Editar un mapa existente:
  mapforge place <mapa.mcworld> <estructura.mcstruct> <x> <y> <z>
  mapforge spawn <mapa.mcworld> <x> <y> <z> [yaw_grados]
  mapforge set   <mapa.mcworld> <x> <y> <z> <bloque>
  mapforge fill  <mapa.mcworld> <x1> <y1> <z1> <x2> <y2> <z2> <bloque>
  mapforge extract <mapa.mcworld> <x1> <y1> <z1> <x2> <y2> <z2> <salida.mcstruct> [--name N]

Notas:
  * --out crea un mapa plano nuevo de 192×192×128 (suelo en y=4, se construye desde y=5).
  * --into coloca la construcción en un .mcworld existente (por defecto centrada
    sobre el terreno; usa --at x,y,z para la esquina mínima exacta).
  * --structure guarda además la construcción como .mcstruct reutilizable con `place`.
  * Bloques: nombre del juego (Stone Brick, Sandstone, Bricks...) o ID 0..196;
    `list-blocks` muestra el catálogo principal. `Air` permite vaciar con set/fill.
  * Modelos: OBJ (con colores Kd de su .mtl y nombres de material) y STL binario/ASCII.
  * Fotos: PNG/BMP/PPM nativos; JPEG u otros formatos usan magick/convert o ffmpeg.
"#;

struct ArgParser {
    pos: Vec<String>,
    values: HashMap<String, String>,
    flags: HashSet<String>,
}

impl ArgParser {
    fn parse(args: &[String]) -> Result<Self, String> {
        const VALUE_OPTS: &[&str] = &[
            "out", "into", "structure", "name", "seed", "size", "max-height", "up",
            "fill-block", "material", "at", "width", "style", "depth", "view", "scale",
            "bays", "height", "obj", "preview", "preview-width", "preview-height",
            "yaw", "pitch", "max",
        ];
        const BOOL_OPTS: &[&str] = &["solid", "no-clean", "no-plinth", "no-dither", "help"];
        let mut p = ArgParser { pos: Vec::new(), values: HashMap::new(), flags: HashSet::new() };
        let mut i = 0usize;
        while i < args.len() {
            let a = &args[i];
            if let Some(rest) = a.strip_prefix("--") {
                let (key, inline) = match rest.split_once('=') {
                    Some((k, v)) => (k, Some(v.to_string())),
                    None => (rest, None),
                };
                if BOOL_OPTS.contains(&key) {
                    if inline.is_some() {
                        return Err(format!("--{} no lleva valor", key));
                    }
                    p.flags.insert(key.to_string());
                } else if VALUE_OPTS.contains(&key) {
                    let val = if let Some(v) = inline {
                        v
                    } else {
                        i += 1;
                        if i >= args.len() {
                            return Err(format!("falta valor para --{}", key));
                        }
                        args[i].clone()
                    };
                    p.values.insert(key.to_string(), val);
                } else {
                    return Err(format!("opción desconocida --{}", key));
                }
            } else {
                p.pos.push(a.clone());
            }
            i += 1;
        }
        Ok(p)
    }

    fn val(&self, k: &str) -> Option<&str> {
        self.values.get(k).map(|s| s.as_str())
    }

    fn flag(&self, k: &str) -> bool {
        self.flags.contains(k)
    }

}

fn parse_usize(s: &str, what: &str) -> Result<usize, String> {
    s.trim().parse::<usize>().map_err(|_| format!("{} inválido: '{}'", what, s))
}

fn parse_triplet(s: &str, what: &str) -> Result<(i32, i32, i32), String> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 3 {
        return Err(format!("{} debe ser x,y,z (recibido '{}')", what, s));
    }
    let mut vals = [0i32; 3];
    for (i, p) in parts.iter().enumerate() {
        vals[i] = p.trim().parse::<i32>().map_err(|_| format!("{} inválido: '{}'", what, s))?;
    }
    Ok((vals[0], vals[1], vals[2]))
}

fn parse_u32_opt(args: &ArgParser, key: &str, default: u32) -> Result<u32, String> {
    match args.val(key) {
        Some(v) => v.trim().parse::<u32>().map_err(|_| format!("--{} inválido: '{}'", key, v)),
        None => Ok(default),
    }
}

fn parse_usize_opt(args: &ArgParser, key: &str, default: usize, min: usize, max: usize) -> Result<usize, String> {
    match args.val(key) {
        Some(v) => {
            let n = parse_usize(v, &format!("--{}", key))?;
            if n < min || n > max {
                return Err(format!("--{} fuera de rango ({}..={}): {}", key, min, max, n));
            }
            Ok(n)
        }
        None => Ok(default.clamp(min, max)),
    }
}

fn parse_f32_opt(args: &ArgParser, key: &str, default: f32) -> Result<f32, String> {
    match args.val(key) {
        Some(v) => v
            .trim()
            .parse::<f32>()
            .map_err(|_| format!("--{} inválido: '{}'", key, v)),
        None => Ok(default),
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn default_name(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("MapForge")
        .to_string()
}

fn center_origin(vol: &Volume, map: &MapDoc, explicit: Option<(i32, i32, i32)>, existing: bool) -> Result<(i32, i32, i32), String> {
    if let Some(at) = explicit {
        return Ok(at);
    }
    let ox = (MAP_SIZE_X as i32 - vol.sx as i32) / 2;
    let oz = (MAP_SIZE_Z as i32 - vol.sz as i32) / 2;
    let oy = if existing {
        // Colocar sobre la superficie en el centro del volumen.
        let cx = (ox + vol.sx as i32 / 2).clamp(0, MAP_SIZE_X as i32 - 1);
        let cz = (oz + vol.sz as i32 / 2).clamp(0, MAP_SIZE_Z as i32 - 1);
        map.surface_y(cx, cz)
    } else {
        DEFAULT_GROUND_Y + 1
    };
    Ok((ox, oy, oz))
}

fn choose_spawn(map: &MapDoc, vol: &Volume, origin: (i32, i32, i32)) -> (f32, f32, f32) {
    let gx0 = origin.0;
    let gz0 = origin.2;
    let gx1 = gx0 + vol.sx as i32;
    let gz1 = gz0 + vol.sz as i32;
    let cx = ((gx0 + gx1) / 2).clamp(1, MAP_SIZE_X as i32 - 2);
    let cz = ((gz0 + gz1) / 2).clamp(1, MAP_SIZE_Z as i32 - 2);
    let mut candidates = vec![
        (cx, (gz1 + 6).min(MAP_SIZE_Z as i32 - 2)),
        (cx, (gz0 - 6).max(1)),
        ((gx1 + 6).min(MAP_SIZE_X as i32 - 2), cz),
        ((gx0 - 6).max(1), cz),
        (8, (MAP_SIZE_Z - 8) as i32),
        (8, 8),
        (MAP_SIZE_X as i32 - 8, MAP_SIZE_Z as i32 - 8),
        (MAP_SIZE_X as i32 - 8, 8),
    ];
    // Buscar suelo firme y dos bloques libres (pies y cabeza).
    for _ in 0..2 {
        for &(cx, cz) in &candidates {
            if !(1..MAP_SIZE_X as i32 - 1).contains(&cx) || !(1..MAP_SIZE_Z as i32 - 1).contains(&cz) {
                continue;
            }
            let ground = map.surface_y(cx, cz);
            if ground < MAP_HEIGHT as i32 - 3 {
                let feet = map.get_block(cx, ground, cz);
                let head = map.get_block(cx, ground + 1, cz);
                if feet == blocks::AIR && head == blocks::AIR {
                    return (cx as f32 + 0.5, ground as f32, cz as f32 + 0.5);
                }
            }
        }
        // Ampliar búsqueda: cualquier punto libre fuera de la huella.
        for z in (1..MAP_SIZE_Z as i32 - 1).rev() {
            for x in 1..MAP_SIZE_X as i32 - 1 {
                let inside = x >= gx0 && x < gx1 && z >= gz0 && z < gz1;
                if inside {
                    continue;
                }
                let ground = map.surface_y(x, z);
                if ground < MAP_HEIGHT as i32 - 3
                    && map.get_block(x, ground, z) == blocks::AIR
                    && map.get_block(x, ground + 1, z) == blocks::AIR
                {
                    return (x as f32 + 0.5, ground as f32, z as f32 + 0.5);
                }
            }
        }
        candidates.reverse();
    }
    (96.5, (DEFAULT_GROUND_Y + 1) as f32, 96.5)
}

/// Guarda y/o estampa un volumen según --out/--into/--structure.
fn emit_volume(vol: Volume, name: &str, args: &ArgParser) -> Result<(), String> {
    let explicit_at = match args.val("at") {
        Some(s) => Some(parse_triplet(s, "--at")?),
        None => None,
    };
    let seed = parse_u32_opt(args, "seed", 1337)?;
    let struct_path = args.val("structure");
    let out_path = args.val("out");
    let into_path = args.val("into");
    if struct_path.is_none() && out_path.is_none() && into_path.is_none() {
        return Err("indica --out <mapa.mcworld>, --into <mapa.mcworld> o --structure <archivo.mcstruct>".into());
    }
    if out_path.is_some() && into_path.is_some() {
        return Err("--out y --into son excluyentes".into());
    }
    if let Some(sp) = struct_path {
        mapdoc::save_structure(sp, name, &vol)?;
        println!(
            "Estructura guardada: {} ({}×{}×{}, {} bloques no vacíos)",
            sp, vol.sx, vol.sy, vol.sz, vol.non_air()
        );
    }
    if let Some(into) = into_path {
        let mut map = MapDoc::load(into)?;
        let origin = center_origin(&vol, &map, explicit_at, true)?;
        let (placed, overwritten) = map.stamp(&vol, origin.0, origin.1, origin.2, false)?;
        map.save(into)?;
        println!(
            "Colocado en {} en ({},{},{}): {} bloques ({} sobrescritos). Mapa: 192×192×128, Y 0..127",
            into, origin.0, origin.1, origin.2, placed, overwritten
        );
    }
    if let Some(out) = out_path {
        let mut map = MapDoc::new_flat(name, seed);
        let origin = center_origin(&vol, &map, explicit_at, false)?;
        let (placed, overwritten) = map.stamp(&vol, origin.0, origin.1, origin.2, false)?;
        if explicit_at.is_none() {
            let (sx, sy, sz) = choose_spawn(&map, &vol, origin);
            map.set_spawn(sx, sy, sz, 0.0, 0.0);
        }
        map.save(out)?;
        let (sx, sy, sz) = map
            .spawn_and_pos()
            .map(|(sp, _, _, _)| sp)
            .unwrap_or((96.5, 5.0, 168.5));
        println!(
            "Mapa creado: {} — {}×{}×{} colocados en ({},{},{}): {} bloques, {} sobrescritos; spawn ({:.1},{:.1},{:.1}); Y disponible 0..{}",
            out, vol.sx, vol.sy, vol.sz, origin.0, origin.1, origin.2, placed, overwritten,
            sx, sy, sz, MAP_HEIGHT - 1
        );
    }
    Ok(())
}

fn cmd_model(args: &ArgParser) -> Result<(), String> {
    if args.pos.is_empty() {
        return Err("model requiere la ruta del archivo .obj o .stl".into());
    }
    let path = &args.pos[0];
    let size = parse_usize_opt(args, "size", 120, 8, 190)?;
    let max_h = parse_usize_opt(args, "max-height", 116, 8, 120)?;
    let up_z = match args.val("up").unwrap_or("y").to_lowercase().as_str() {
        "y" => false,
        "z" => true,
        other => return Err(format!("--up debe ser y o z (recibido '{}')", other)),
    };
    let forced = match args.val("material") {
        Some(m) => Some(blocks::parse_block(m)?),
        None => None,
    };
    let default_block = blocks::STONE_BRICK;
    let fill_block = match args.val("fill-block") {
        Some(m) => blocks::parse_block(m)?,
        None => blocks::STONE,
    };
    let model = mesh::load_model(path, forced, default_block)?;
    let mats = model
        .material_names
        .iter()
        .map(|(k, v)| format!("{}×{}", k, v))
        .collect::<Vec<_>>()
        .join(", ");
    let res = mesh::voxelize_model(
        &model,
        size,
        max_h,
        up_z,
        args.flag("solid"),
        fill_block,
        !args.flag("no-clean"),
    )?;
    let name = args
        .val("name")
        .map(|s| s.to_string())
        .unwrap_or_else(|| default_name(path));
    println!(
        "Modelo {}: {} triángulos (materiales: {}), escala {:.4}, volumen {}×{}×{}, {} bloques, {} rellenos, {} fragmentos eliminados",
        path,
        res.source_tris,
        if mats.is_empty() { "ninguno" } else { &mats },
        res.scale,
        res.volume.sx,
        res.volume.sy,
        res.volume.sz,
        res.volume.non_air(),
        res.filled_voxels,
        res.removed_voxels
    );
    emit_volume(res.volume, &name, args)
}

fn cmd_photo(args: &ArgParser) -> Result<(), String> {
    if args.pos.is_empty() {
        return Err("photo requiere la ruta de la imagen".into());
    }
    let path = &args.pos[0];
    let img = image::load_image(path)?;
    let opts = photo::PhotoOptions {
        width: parse_usize_opt(args, "width", 120, 8, 184)?,
        max_height: parse_usize_opt(args, "max-height", 96, 8, 117)?,
        style: args.val("style").unwrap_or("relief").to_lowercase(),
        depth: parse_usize_opt(args, "depth", 5, 0, 20)?,
        dither: !args.flag("no-dither"),
        plinth: !args.flag("no-plinth"),
    };
    if !matches!(opts.style.as_str(), "relief" | "facade" | "mosaic") {
        return Err(format!("--style debe ser relief, facade o mosaic (recibido '{}')", opts.style));
    }
    let vol = photo::photo_to_volume(&img, &opts)?;
    let name = args
        .val("name")
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Foto {}", default_name(path)));
    println!(
        "Foto {} ({}×{} px) -> {}×{}×{} bloques, {} no vacíos, estilo {}",
        path, img.w, img.h, vol.sx, vol.sy, vol.sz, vol.non_air(), opts.style
    );
    emit_volume(vol, &name, args)
}

fn cmd_colosseum(args: &ArgParser) -> Result<(), String> {
    let width = parse_usize_opt(args, "width", 170, 80, 178)?;
    let bays = parse_usize_opt(args, "bays", 60, 24, 96)?;
    let vol = colosseum::generate(&colosseum::ColosseumOptions { width, bays })?;
    let name = args.val("name").unwrap_or("Coliseo Romano").to_string();
    println!(
        "Coliseo generado: {}×{}×{} bloques, {} no vacíos (ancho {}, {} vanos/piso)",
        vol.sx, vol.sy, vol.sz, vol.non_air(), width, bays
    );
    emit_volume(vol, &name, args)
}

fn load_map_arg<'a>(args: &'a ArgParser, what: &str) -> Result<&'a str, String> {
    args.pos
        .first()
        .map(|s| s.as_str())
        .ok_or_else(|| format!("falta la ruta del mapa para {}", what))
}

fn cmd_info(args: &ArgParser) -> Result<(), String> {
    let path = load_map_arg(args, "info")?;
    let map = MapDoc::load(path)?;
    println!("Mapa: {}", path);
    if let Some(n) = map.world_name() {
        println!("Nombre: {}", n);
    }
    println!(
        "Formato MCBS v{} (origen v{}), semilla {}, tamaño {}×{}×{} (Y 0..{})",
        mapdoc::FORMAT_VERSION,
        map.source_version,
        map.seed,
        MAP_SIZE_X,
        MAP_SIZE_Z,
        MAP_HEIGHT,
        MAP_HEIGHT - 1
    );
    if let Some((sp, pos, yaw, pitch)) = map.spawn_and_pos() {
        println!(
            "Spawn: ({:.1},{:.1},{:.1}) · Jugador: ({:.1},{:.1},{:.1}) · yaw {:.2} pitch {:.2}",
            sp.0, sp.1, sp.2, pos.0, pos.1, pos.2, yaw, pitch
        );
    }
    let hist = map.block_histogram(12);
    let total: usize = hist.iter().map(|(_, n)| *n).sum();
    println!("Bloques no vacíos (principales): {} (suma top 12: {})", total, total);
    for (id, n) in &hist {
        println!("  {:>3}  {:<24} {}", id, blocks::block_name(*id), n);
    }
    Ok(())
}

fn cmd_preview(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 2 {
        return Err("preview requiere <mapa.mcworld> y <salida.png>".into());
    }
    let map = MapDoc::load(&args.pos[0])?;
    let view = match args.val("view").unwrap_or("top").to_lowercase().as_str() {
        "top" => preview::View::Top,
        "front" => preview::View::Front,
        "side" => preview::View::Side,
        other => return Err(format!("--view debe ser top, front o side (recibido '{}')", other)),
    };
    let scale = parse_usize_opt(args, "scale", 3, 1, 8)?;
    let (w, h, rgb) = preview::render_map(&map, view, scale);
    image::write_png(&args.pos[1], w, h, &rgb)?;
    println!("Vista previa {:?} {}×{} guardada en {}", view, w, h, args.pos[1]);
    Ok(())
}

fn cmd_blank(args: &ArgParser) -> Result<(), String> {
    let out = args
        .val("out")
        .ok_or_else(|| "blank requiere --out <mapa.mcworld>".to_string())?;
    let name = args.val("name").unwrap_or("Mundo");
    let seed = parse_u32_opt(args, "seed", 1337)?;
    let map = MapDoc::new_flat(name, seed);
    map.save(out)?;
    println!(
        "Mapa plano creado: {} — 192×192×128, suelo en y=4, construye desde y=5, spawn (96.5,5.0,168.5), nombre «{}»",
        out, name
    );
    Ok(())
}

fn cmd_spawn(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 4 {
        return Err("spawn requiere <mapa.mcworld> <x> <y> <z> [yaw_grados]".into());
    }
    let path = &args.pos[0];
    let x: f32 = args.pos[1].parse().map_err(|_| "x inválida")?;
    let y: f32 = args.pos[2].parse().map_err(|_| "y inválida")?;
    let z: f32 = args.pos[3].parse().map_err(|_| "z inválida")?;
    let yaw_deg: f32 = if args.pos.len() >= 5 {
        args.pos[4].parse().map_err(|_| "yaw inválido")?
    } else {
        0.0
    };
    let mut map = MapDoc::load(path)?;
    map.set_spawn(x, y, z, yaw_deg.to_radians(), 0.0);
    map.save(path)?;
    println!(
        "Spawn de {} fijado en ({:.2},{:.2},{:.2}) yaw {:.1}° (mirando al norte con yaw 0)",
        path, x, y, z, yaw_deg
    );
    Ok(())
}

fn cmd_place(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 5 {
        return Err("place requiere <mapa.mcworld> <estructura.mcstruct> <x> <y> <z>".into());
    }
    let map_path = &args.pos[0];
    let struct_path = &args.pos[1];
    let x: i32 = args.pos[2].parse().map_err(|_| "x inválida")?;
    let y: i32 = args.pos[3].parse().map_err(|_| "y inválida")?;
    let z: i32 = args.pos[4].parse().map_err(|_| "z inválida")?;
    let (name, vol) = mapdoc::load_structure(struct_path)?;
    let mut map = MapDoc::load(map_path)?;
    let (placed, overwritten) = map.stamp(&vol, x, y, z, false)?;
    map.save(map_path)?;
    println!(
        "Estructura '{}' ({}×{}×{}) colocada en {} en ({},{},{}): {} bloques, {} sobrescritos",
        name, vol.sx, vol.sy, vol.sz, map_path, x, y, z, placed, overwritten
    );
    Ok(())
}

fn cmd_set(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 5 {
        return Err("set requiere <mapa.mcworld> <x> <y> <z> <bloque>".into());
    }
    let path = &args.pos[0];
    let x: i32 = args.pos[1].parse().map_err(|_| "x inválida")?;
    let y: i32 = args.pos[2].parse().map_err(|_| "y inválida")?;
    let z: i32 = args.pos[3].parse().map_err(|_| "z inválida")?;
    let block = blocks::parse_block(&args.pos[4])?;
    let mut map = MapDoc::load(path)?;
    map.set_block(x, y, z, block)?;
    map.save(path)?;
    println!(
        "{} en ({},{},{}) = {} ({}) — guardado {}",
        path, x, y, z, blocks::block_name(block), block, path
    );
    Ok(())
}

fn cmd_fill(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 8 {
        return Err("fill requiere <mapa.mcworld> <x1> <y1> <z1> <x2> <y2> <z2> <bloque>".into());
    }
    let path = &args.pos[0];
    let mut c = [0i32; 6];
    for i in 0..6 {
        c[i] = args.pos[1 + i].parse().map_err(|_| format!("coordenada inválida: {}", args.pos[1 + i]))?;
    }
    let block = blocks::parse_block(&args.pos[7])?;
    let mut map = MapDoc::load(path)?;
    let n = map.fill_box(c[0], c[1], c[2], c[3], c[4], c[5], block)?;
    map.save(path)?;
    println!(
        "Rellenados {} bloques con {} ({}) en {}",
        n, blocks::block_name(block), block, path
    );
    Ok(())
}

fn cmd_extract(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 8 {
        return Err("extract requiere <mapa.mcworld> <x1> <y1> <z1> <x2> <y2> <z2> <salida.mcstruct>".into());
    }
    let path = &args.pos[0];
    let mut c = [0i32; 6];
    for i in 0..6 {
        c[i] = args.pos[1 + i].parse().map_err(|_| format!("coordenada inválida: {}", args.pos[1 + i]))?;
    }
    let out = &args.pos[7];
    let map = MapDoc::load(path)?;
    let vol = map.extract(c[0], c[1], c[2], c[3], c[4], c[5])?;
    let name = args.val("name").unwrap_or("Region extraida").to_string();
    mapdoc::save_structure(out, &name, &vol)?;
    println!(
        "Extraída región {}×{}×{} ({} bloques) a {}",
        vol.sx, vol.sy, vol.sz, vol.non_air(), out
    );
    Ok(())
}

fn cmd_design(args: &ArgParser) -> Result<(), String> {
    let path = args
        .pos
        .first()
        .ok_or_else(|| "design requiere la ruta de un plan JSON".to_string())?;
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("no se pudo leer el plan '{}': {}", path, e))?;
    let val = json::Value::parse(&raw)
        .map_err(|e| format!("plan JSON inválido en '{}': {}", path, e))?;
    let plan = design::DesignPlan::from_json(&val)?;
    let name = args.val("name").unwrap_or(&plan.name).to_string();
    let vol = design::generate(&plan)?;
    println!(
        "Diseño '{}' (tipo {}, estilo '{}', {}×{}×{}): {} bloques no vacíos",
        name,
        plan.kind,
        if plan.style.is_empty() { "clásico" } else { &plan.style },
        vol.sx,
        vol.sy,
        vol.sz,
        vol.non_air()
    );
    let want_emit = args.val("out").is_some()
        || args.val("into").is_some()
        || args.val("structure").is_some();
    let want_obj = args.val("obj");
    let want_prev = args.val("preview");
    if !want_emit && want_obj.is_none() && want_prev.is_none() {
        return Err(
            "design necesita alguna salida: --out <mapa.mcworld>, --into <mapa.mcworld>, --structure <s.mcstruct>, --obj <modelo.obj> o --preview <vista.png>".into(),
        );
    }
    if let Some(obj) = want_obj {
        let stats = design::export_obj_mtl(&vol, obj, &name)?;
        let mtl = std::path::Path::new(obj).with_extension("mtl");
        println!(
            "Malla 3D exportada: {} — {} vértices, {} caras (greedy), {} materiales; MTL: {}",
            obj, stats.vertices, stats.faces, stats.materials, mtl.display()
        );
    }
    if let Some(prev) = want_prev {
        let rw = parse_usize_opt(args, "preview-width", 960, 64, 4096)?;
        let rh = parse_usize_opt(args, "preview-height", 720, 64, 4096)?;
        let yaw = parse_f32_opt(args, "yaw", 35.0)?;
        let pitch = parse_f32_opt(args, "pitch", 27.0)?;
        let opts = render::RenderOptions {
            width: rw,
            height: rh,
            yaw_deg: yaw,
            pitch_deg: pitch,
        };
        let (w, h, rgb) = render::render_volume_iso(&vol, &opts)?;
        image::write_png(prev, w, h, &rgb)?;
        println!(
            "Render 3D isométrico {}×{} guardado en {} (yaw {:.0}°, pitch {:.0}°)",
            w, h, prev, yaw, pitch
        );
    }
    if want_emit {
        emit_volume(vol, &name, args)?;
    }
    Ok(())
}

fn volume_from_map(map: &MapDoc) -> Result<Volume, String> {
    let mut vol = Volume::new(
        mapdoc::MAP_SIZE_X,
        mapdoc::MAP_HEIGHT,
        mapdoc::MAP_SIZE_Z,
    );
    for y in 0..mapdoc::MAP_HEIGHT as i32 {
        for z in 0..mapdoc::MAP_SIZE_Z as i32 {
            for x in 0..mapdoc::MAP_SIZE_X as i32 {
                let b = map.get_block(x, y, z);
                if b != blocks::AIR {
                    vol.set(x as usize, y as usize, z as usize, b);
                }
            }
        }
    }
    Ok(vol)
}

fn cmd_render(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 2 {
        return Err("render requiere <archivo.mcworld|.mcstruct> y <salida.png>".into());
    }
    let input = &args.pos[0];
    let out = &args.pos[1];
    let view = args.val("view").unwrap_or("iso").to_lowercase();
    let is_struct = input.to_ascii_lowercase().ends_with(".mcstruct");
    if matches!(view.as_str(), "top" | "front" | "side") && !is_struct {
        let map = MapDoc::load(input)?;
        let v = match view.as_str() {
            "top" => preview::View::Top,
            "front" => preview::View::Front,
            _ => preview::View::Side,
        };
        let scale = parse_usize_opt(args, "scale", 3, 1, 8)?;
        let (w, h, rgb) = preview::render_map(&map, v, scale);
        image::write_png(out, w, h, &rgb)?;
        println!("Vista {:?} {}×{} guardada en {}", v, w, h, out);
        return Ok(());
    }
    if !matches!(view.as_str(), "iso" | "top" | "front" | "side") {
        return Err(format!("--view debe ser iso, top, front o side (recibido '{}')", view));
    }
    let vol = if is_struct {
        let (_name, v) = mapdoc::load_structure(input)?;
        v
    } else {
        let map = MapDoc::load(input)?;
        volume_from_map(&map)?
    };
    let rw = parse_usize_opt(args, "width", 960, 64, 4096)?;
    let rh = parse_usize_opt(args, "height", 720, 64, 4096)?;
    let yaw = parse_f32_opt(args, "yaw", 35.0)?;
    let pitch = parse_f32_opt(args, "pitch", 27.0)?;
    let opts = render::RenderOptions {
        width: rw,
        height: rh,
        yaw_deg: yaw,
        pitch_deg: pitch,
    };
    let (w, h, rgb) = render::render_volume_iso(&vol, &opts)?;
    image::write_png(out, w, h, &rgb)?;
    println!(
        "Render isométrico {}×{} de '{}' guardado en {} (yaw {:.0}°, pitch {:.0}°)",
        w, h, input, out, yaw, pitch
    );
    Ok(())
}

fn cmd_obj(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 2 {
        return Err("obj requiere <archivo.mcworld|.mcstruct> y <salida.obj>".into());
    }
    let input = &args.pos[0];
    let out = &args.pos[1];
    let is_struct = input.to_ascii_lowercase().ends_with(".mcstruct");
    let (default_n, vol) = if is_struct {
        mapdoc::load_structure(input)?
    } else {
        let map = MapDoc::load(input)?;
        (default_name(input), volume_from_map(&map)?)
    };
    let name = args.val("name").unwrap_or(&default_n).to_string();
    let stats = design::export_obj_mtl(&vol, out, &name)?;
    let mtl = std::path::Path::new(out).with_extension("mtl");
    println!(
        "Malla OBJ '{}' exportada a {} — {} vértices, {} caras, {} materiales; MTL: {}",
        name, out, stats.vertices, stats.faces, stats.materials, mtl.display()
    );
    Ok(())
}

fn cmd_image_info(args: &ArgParser) -> Result<(), String> {
    let path = args
        .pos
        .first()
        .ok_or_else(|| "image-info requiere la ruta de una imagen".to_string())?;
    let img = image::load_image(path)?;
    let max_side = 64usize;
    let scale = max_side as f32 / img.w.max(img.h).max(1) as f32;
    let nw = ((img.w as f32 * scale).round() as usize).clamp(1, max_side);
    let nh = ((img.h as f32 * scale).round() as usize).clamp(1, max_side);
    let small = image::resize(&img, nw, nh);
    let mut counts = [0usize; 197];
    let mut total = 0usize;
    let mut luma_sum = 0f64;
    for p in &small.px {
        if p[3] < 24 {
            continue;
        }
        let b = blocks::nearest_block([p[0], p[1], p[2]]);
        if (b as usize) < counts.len() {
            counts[b as usize] += 1;
        }
        luma_sum += 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
        total += 1;
    }
    let brightness = if total > 0 {
        luma_sum / total as f64 / 255.0
    } else {
        0.0
    };
    let mut items: Vec<(usize, u8)> = counts
        .iter()
        .enumerate()
        .filter(|(i, &n)| *i != 0 && n > 0)
        .map(|(i, &n)| (n, i as u8))
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut palette = Vec::new();
    for (n, id) in items.into_iter().take(8) {
        let share = if total > 0 { n as f64 / total as f64 } else { 0.0 };
        palette.push(format!(
            "{{\"id\":{},\"name\":\"{}\",\"share\":{:.4}}}",
            id,
            json_escape(&blocks::block_name(id)),
            share
        ));
    }
    println!(
        "{{\"path\":\"{}\",\"width\":{},\"height\":{},\"brightness\":{:.4},\"palette\":[{}]}}",
        json_escape(path),
        img.w,
        img.h,
        brightness,
        palette.join(",")
    );
    Ok(())
}

fn cmd_image_resize(args: &ArgParser) -> Result<(), String> {
    if args.pos.len() < 2 {
        return Err("image-resize requiere <imagen> y <salida.png>".into());
    }
    let input = &args.pos[0];
    let out = &args.pos[1];
    let max_side = parse_usize_opt(args, "max", 1024, 16, 8192)?;
    let img = image::load_image(input)?;
    let max_cur = img.w.max(img.h);
    let (nw, nh) = if max_cur > max_side {
        let s = max_side as f32 / max_cur as f32;
        (
            ((img.w as f32 * s).round() as usize).max(1),
            ((img.h as f32 * s).round() as usize).max(1),
        )
    } else {
        (img.w, img.h)
    };
    let resized = image::resize(&img, nw, nh);
    let mut rgb = Vec::with_capacity(nw * nh * 3);
    for p in &resized.px {
        let a = p[3] as f32 / 255.0;
        let mix = |c: u8, bg: u8| -> u8 { (c as f32 * a + bg as f32 * (1.0 - a)).round() as u8 };
        rgb.push(mix(p[0], 30));
        rgb.push(mix(p[1], 38));
        rgb.push(mix(p[2], 54));
    }
    image::write_png(out, nw, nh, &rgb)?;
    println!(
        "Imagen reescalada: {} ({}×{}) -> {} ({}×{})",
        input, img.w, img.h, out, nw, nh
    );
    Ok(())
}

fn cmd_list_blocks() -> Result<(), String> {
    for b in blocks::BLOCKS {
        println!("{:>3}  {:<24} rgb({:>3},{:>3},{:>3}){}", b.id, b.name, b.rgb[0], b.rgb[1], b.rgb[2], if b.build { "" } else { "  [no construcción]" });
    }
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    if args.is_empty() || args[0] == "help" || args[0] == "--help" || args[0] == "-h" {
        print!("{}", USAGE);
        return Ok(());
    }
    let cmd = args[0].as_str();
    let rest = &args[1..];
    if cmd == "list-blocks" {
        return cmd_list_blocks();
    }
    let p = ArgParser::parse(rest)?;
    if p.flag("help") {
        print!("{}", USAGE);
        return Ok(());
    }
    match cmd {
        "info" => cmd_info(&p),
        "preview" => cmd_preview(&p),
        "model" => cmd_model(&p),
        "photo" => cmd_photo(&p),
        "design" => cmd_design(&p),
        "render" => cmd_render(&p),
        "image-info" => cmd_image_info(&p),
        "image-resize" => cmd_image_resize(&p),
        "obj" => cmd_obj(&p),
        "colosseum" => cmd_colosseum(&p),
        "blank" => cmd_blank(&p),
        "spawn" => cmd_spawn(&p),
        "place" => cmd_place(&p),
        "set" => cmd_set(&p),
        "fill" => cmd_fill(&p),
        "extract" => cmd_extract(&p),
        other => Err(format!("comando desconocido '{}'; usa `mapforge help`", other)),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {}", e);
            eprintln!("Usa `mapforge help` para ver la ayuda.");
            ExitCode::FAILURE
        }
    }
}
