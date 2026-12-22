//! Comandos del modo 1 jugador (trucos, formato v28).
//!
//! Inspirado en los comandos de Minecraft: con los trucos activados
//! (al crear el mundo o desde el menú de pausa) la tecla T abre el chat
//! local y las líneas que empiezan por `/` ejecutan comandos como
//! `/gamemode creative`, `/give`, `/tp`, `/time`, `/weather`,
//! `/difficulty`, `/seed` o `/clear`.
//!
//! El parser es puro (sin GL ni mundo) para poder testearlo; la
//! ejecución muta el `Boot` del juego a través de [`execute_sp`].

use macroquad::math::vec3;

use crate::difficulty::Difficulty;
use crate::inventory::Slot;
use crate::items;
use crate::player::GameMode;
use crate::time::{clock_string, DAY_TICKS};
use crate::weather::Kind as WeatherKind;
use crate::world::{Dim, WORLD_HEIGHT, WORLD_SIZE_X, WORLD_SIZE_Z};

/// Coordenada de `/tp`: absoluta o relativa con `~` (p. ej. `~`, `~5`,
/// `~-3`). Se resuelve respecto a la posición actual del jugador.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coord {
    Abs(f32),
    Rel(f32),
}

impl Coord {
    pub fn resolve(self, base: f32) -> f32 {
        match self {
            Coord::Abs(v) => v,
            Coord::Rel(d) => base + d,
        }
    }
}

/// Comando de chat `/...` ya parseado.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Help,
    Gamemode(Option<GameMode>),
    Give { item: u16, count: u32 },
    Tp { x: Coord, y: Coord, z: Coord },
    TimeSet(u32),
    TimeAdd(i64),
    TimeGet,
    WeatherSet(WeatherKind),
    WeatherGet,
    DifficultySet(Difficulty),
    DifficultyGet,
    Seed,
    Clear(Option<u16>),
}

const HELP_LINES: &[&str] = &[
    "Comandos (trucos activados): /gamemode <survival|creative> · /give <@s|@p> <ítem> [cantidad]",
    "  /tp <x> <y> <z> (admite ~relativo) · /time <set day|noon|night|midnight|sunrise|ticks | add N | query time>",
    "  /weather <clear|rain|storm> · /difficulty <peaceful|easy|normal|hard> · /seed · /clear [ítem] · /help",
];

/// Parsea una línea de chat que empieza por `/` (el `/` es opcional en
/// esta función para comodidad de tests; el chat exige que esté).
pub fn parse_command(line: &str) -> Result<Command, String> {
    let s = line.trim();
    let s = s.strip_prefix('/').unwrap_or(s).trim();
    let mut it = s.split_whitespace();
    let verb = it.next().unwrap_or("");
    if verb.is_empty() {
        return Ok(Command::Help);
    }
    let key = crate::ai::normalize_name(verb);
    match key.as_str() {
        "help" | "ayuda" | "?" => Ok(Command::Help),
        "gamemode" | "gm" | "mododejuego" => parse_gamemode(&mut it),
        "give" | "dar" => parse_give(&mut it),
        "tp" | "teleport" | "teletransportar" => parse_tp(&mut it),
        "time" | "tiempo" => parse_time(&mut it),
        "weather" | "clima" => parse_weather(&mut it),
        "difficulty" | "dificultad" => parse_difficulty(&mut it),
        "seed" | "semilla" => Ok(Command::Seed),
        "clear" | "limpiar" => parse_clear(&mut it),
        _ => Err(format!(
            "comando desconocido: /.{} (usa /help)",
            verb
        )),
    }
}

fn valid_self_target(tok: &str) -> bool {
    matches!(tok.to_ascii_lowercase().as_str(), "@s" | "@p" | "@a" | "yo")
}

fn parse_gamemode<'a>(it: &mut impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let Some(first) = it.next() else {
        return Err(
            "uso: /gamemode <survival|creative|s|c|0|1|toggle> [@s|@p]".to_string(),
        );
    };
    let (target, mode_tok) = if valid_self_target(first) {
        let Some(second) = it.next() else {
            return Err("uso: /gamemode <survival|creative> [@s|@p]".to_string());
        };
        (Some(first), second)
    } else {
        (None, first)
    };
    if let Some(t) = target {
        if !valid_self_target(t) {
            return Err(format!("destino no válido en 1 jugador: {}", t));
        }
    }
    let norm = crate::ai::normalize_name(mode_tok);
    let mode = if matches!(norm.as_str(), "toggle" | "alternar") {
        None
    } else {
        Some(GameMode::from_token(mode_tok).ok_or_else(|| {
            format!(
                "modo desconocido '{}' (usa survival|creative|s|c|0|1|toggle)",
                mode_tok
            )
        })?)
    };
    Ok(Command::Gamemode(mode))
}

fn parse_give<'a>(it: &mut impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let mut toks: Vec<&str> = it.collect();
    if toks.is_empty() {
        return Err("uso: /give <@s|@p> <ítem> [cantidad] (o /give <ítem> [cantidad])".to_string());
    }
    if toks[0].starts_with('@') || toks[0].eq_ignore_ascii_case("yo") {
        if !valid_self_target(toks[0]) {
            return Err(format!("destino no válido en 1 jugador: {}", toks[0]));
        }
        toks.remove(0);
    }
    if toks.is_empty() {
        return Err("uso: /give <@s|@p> <ítem> [cantidad]".to_string());
    }
    let (item_words, count) = if toks.len() >= 2 && toks.last().unwrap().parse::<i64>().is_ok() {
        let tok = toks.pop().unwrap();
        let n = tok
            .parse::<u32>()
            .ok()
            .filter(|&n| (1..=2304).contains(&n))
            .ok_or_else(|| format!("cantidad inválida '{}' (1..=2304)", tok))?;
        (toks, n)
    } else {
        (toks, 1u32)
    };
    let item_tok = item_words.join(" ");
    let item = items::parse(&item_tok).ok_or_else(|| format!("ítem desconocido: {}", item_tok))?;
    Ok(Command::Give { item, count })
}

fn parse_coord(tok: &str, axis: char) -> Result<Coord, String> {
    if let Some(rest) = tok.strip_prefix('~') {
        if rest.is_empty() {
            return Ok(Coord::Rel(0.0));
        }
        let d = rest
            .parse::<f32>()
            .map_err(|_| format!("coordenada {} inválida: '{}'", axis, tok))?;
        if !d.is_finite() {
            return Err(format!("coordenada {} inválida: '{}'", axis, tok));
        }
        return Ok(Coord::Rel(d));
    }
    let v = tok
        .parse::<f32>()
        .map_err(|_| format!("coordenada {} inválida: '{}'", axis, tok))?;
    if !v.is_finite() {
        return Err(format!("coordenada {} inválida: '{}'", axis, tok));
    }
    Ok(Coord::Abs(v))
}

fn parse_tp<'a>(it: &mut impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let toks: Vec<&str> = it.collect();
    let toks = if toks.first().map_or(false, |t| t.starts_with('@') || t.eq_ignore_ascii_case("yo")) {
        if !valid_self_target(toks[0]) {
            return Err(format!("destino no válido en 1 jugador: {}", toks[0]));
        }
        &toks[1..]
    } else {
        &toks[..]
    };
    if toks.len() != 3 {
        return Err("uso: /tp <x> <y> <z> (admite ~, ~5, ~-2)".to_string());
    }
    let x = parse_coord(toks[0], 'X')?;
    let y = parse_coord(toks[1], 'Y')?;
    let z = parse_coord(toks[2], 'Z')?;
    Ok(Command::Tp { x, y, z })
}

fn time_value(tok: &str) -> Result<u32, String> {
    let named = match crate::ai::normalize_name(tok).as_str() {
        "day" | "dia" | "amanecer_tarde" => Some(1000),
        "noon" | "mediodia" => Some(6000),
        "sunset" | "atardecer" => Some(12000),
        "night" | "noche" => Some(13000),
        "midnight" | "medianoche" => Some(18000),
        "sunrise" | "dawn" | "amanecer" => Some(23000),
        _ => None,
    };
    if let Some(v) = named {
        return Ok(v);
    }
    tok.parse::<u32>()
        .map(|v| v % DAY_TICKS)
        .map_err(|_| format!("valor de tiempo inválido: '{}'", tok))
}

fn parse_time<'a>(it: &mut impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let sub = it.next().unwrap_or("");
    match crate::ai::normalize_name(sub).as_str() {
        "set" | "fijar" | "poner" => {
            let tok = it
                .next()
                .ok_or_else(|| "uso: /time set <day|noon|sunset|night|midnight|sunrise|ticks>".to_string())?;
            Ok(Command::TimeSet(time_value(tok)?))
        }
        "add" | "sumar" | "anadir" => {
            let tok = it
                .next()
                .ok_or_else(|| "uso: /time add <ticks> (admite negativos)".to_string())?;
            let d = tok
                .parse::<i64>()
                .map_err(|_| format!("valor para /time add inválido: '{}'", tok))?;
            Ok(Command::TimeAdd(d))
        }
        "query" | "get" | "consultar" => {
            let _ = it.next(); // time|day|gametime opcionales
            Ok(Command::TimeGet)
        }
        "" => Ok(Command::TimeGet),
        other => Err(format!(
            "uso: /time <set ...|add N|query time> (recibido '{}')",
            other
        )),
    }
}

fn parse_weather<'a>(it: &mut impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let sub = it.next().unwrap_or("");
    match crate::ai::normalize_name(sub).as_str() {
        "clear" | "despejado" | "stop" | "sol" => Ok(Command::WeatherSet(WeatherKind::Clear)),
        "rain" | "lluvia" | "snow" | "nieve" | "precip" => Ok(Command::WeatherSet(WeatherKind::Precip)),
        "storm" | "tormenta" | "thunderstorm" | "thunder" => Ok(Command::WeatherSet(WeatherKind::Storm)),
        "get" | "query" => Ok(Command::WeatherGet),
        "" => Err("uso: /weather <clear|rain|storm>".to_string()),
        other => Err(format!(
            "clima desconocido '{}' (usa clear|rain|storm)",
            other
        )),
    }
}

fn parse_difficulty<'a>(it: &mut impl Iterator<Item = &'a str>) -> Result<Command, String> {
    let sub = it.next().unwrap_or("");
    if matches!(crate::ai::normalize_name(sub).as_str(), "get" | "query") {
        return Ok(Command::DifficultyGet);
    }
    let d = Difficulty::from_token(sub).ok_or_else(|| {
        format!(
            "dificultad desconocida '{}' (usa peaceful|easy|normal|hard)",
            sub
        )
    })?;
    Ok(Command::DifficultySet(d))
}

fn parse_clear<'a>(it: &mut impl Iterator<Item = &'a str>) -> Result<Command, String> {
    match it.next() {
        None => Ok(Command::Clear(None)),
        Some(tok) => {
            let item = items::parse(tok).ok_or_else(|| format!("ítem desconocido: {}", tok))?;
            Ok(Command::Clear(Some(item)))
        }
    }
}

fn mode_label(mode: GameMode) -> &'static str {
    match mode {
        GameMode::Survival => "Supervivencia",
        GameMode::Creative => "Creativo",
    }
}

fn weather_label(kind: WeatherKind) -> &'static str {
    match kind {
        WeatherKind::Clear => "despejado",
        WeatherKind::Precip => "lluvia/nieve",
        WeatherKind::Storm => "tormenta",
    }
}

/// Ejecuta una línea de chat del modo 1 jugador. Si es un comando (`/...`)
/// devuelve las líneas de respuesta para el chat local; si no es un
/// comando devuelve un vector vacío. Respeta el flag `cheats_enabled`:
/// sin trucos, cualquier comando se rechaza con un mensaje explicativo.
pub fn execute_sp(boot: &mut crate::Boot, line: &str) -> Vec<String> {
    let s = line.trim();
    if !s.starts_with('/') {
        return Vec::new();
    }
    if !boot.cheats_enabled {
        return vec![
            "Los trucos no están activados en este mundo. Actívalos en el menú de pausa (Trucos: SÍ) o al crear un mundo."
                .to_string(),
        ];
    }
    let cmd = match parse_command(s) {
        Ok(c) => c,
        Err(e) => return vec![format!("Error: {}", e)],
    };
    match cmd {
        Command::Help => help_lines(),
        Command::Gamemode(want) => {
            if boot.player.dead {
                return vec!["No puedes cambiar de modo de juego estando muerto.".to_string()];
            }
            let mode = want.unwrap_or_else(|| boot.player.mode.other());
            boot.player.set_mode(mode);
            vec![format!(
                "Modo de juego cambiado a {}.",
                mode_label(boot.player.mode)
            )]
        }
        Command::Give { item, count } => {
            let mut remaining = count;
            let mut given = 0u32;
            while remaining > 0 {
                let chunk = remaining.min(64) as u8;
                let left = boot.inventory.add(item, chunk);
                let added = (chunk - left) as u32;
                given += added;
                remaining -= added;
                if added == 0 || left > 0 {
                    break;
                }
            }
            let name = items::name(item);
            if given == 0 {
                vec!["El inventario está lleno: no se ha podido dar el objeto.".to_string()]
            } else if remaining > 0 {
                vec![format!(
                    "Se han dado {} × {} (no cupieron {} más: inventario lleno).",
                    given, name, remaining
                )]
            } else {
                vec![format!("Se han dado {} × {}.", given, name)]
            }
        }
        Command::Tp { x, y, z } => {
            let p = boot.player.pos;
            let nx = x.resolve(p.x);
            let ny = y.resolve(p.y);
            let nz = z.resolve(p.z);
            if !nx.is_finite() || !ny.is_finite() || !nz.is_finite() {
                return vec!["Coordenadas inválidas.".to_string()];
            }
            let horizontal_ok = if boot.dim == Dim::Overworld {
                // El Overworld genera chunks dinámicos más allá de 192×192.
                nx.abs() <= 10_000.0 && nz.abs() <= 10_000.0
            } else {
                nx >= 0.0
                    && nz >= 0.0
                    && nx < WORLD_SIZE_X as f32
                    && nz < WORLD_SIZE_Z as f32
            };
            if !horizontal_ok || ny < 0.0 || ny >= WORLD_HEIGHT as f32 {
                return vec![format!(
                    "Coordenadas fuera del mundo (y 0..{}).",
                    WORLD_HEIGHT - 1
                )];
            }
            boot.player.pos = vec3(nx, ny, nz);
            boot.player.vel = vec3(0.0, 0.0, 0.0);
            boot.player.fall_distance = 0.0;
            boot.player.on_ground = false;
            boot.portal_charge = 0.0;
            vec![format!("Teletransportado a ({:.1}, {:.1}, {:.1}).", nx, ny, nz)]
        }
        Command::TimeSet(t) => {
            boot.time.set_tick(t);
            boot.relight_queue.clear();
            boot.relight_queue.extend(0..boot.world.chunk_count());
            vec![format!(
                "Hora fijada a {} ({}).",
                boot.time.tick,
                clock_string(boot.time.tick)
            )]
        }
        Command::TimeAdd(delta) => {
            let cur = boot.time.tick as i64;
            let wrapped = ((cur + delta) % DAY_TICKS as i64 + DAY_TICKS as i64) % DAY_TICKS as i64;
            boot.time.set_tick(wrapped as u32);
            boot.relight_queue.clear();
            boot.relight_queue.extend(0..boot.world.chunk_count());
            vec![format!(
                "Hora sumada {} ticks -> {} ({}).",
                delta,
                boot.time.tick,
                clock_string(boot.time.tick)
            )]
        }
        Command::TimeGet => vec![format!(
            "Hora actual: {} ({}).",
            boot.time.tick,
            clock_string(boot.time.tick)
        )],
        Command::WeatherSet(kind) => {
            boot.weather.force(kind);
            vec![format!("Clima cambiado a {}.", weather_label(kind))]
        }
        Command::WeatherGet => vec![format!(
            "Clima actual: {}.",
            weather_label(boot.weather.kind)
        )],
        Command::DifficultySet(d) => {
            boot.player.difficulty = d;
            vec![format!("Dificultad cambiada a {}.", d.label())]
        }
        Command::DifficultyGet => vec![format!(
            "Dificultad actual: {}.",
            boot.player.difficulty.label()
        )],
        Command::Seed => {
            let seed = if boot.dim == Dim::Overworld {
                boot.world.seed()
            } else {
                boot.parks[Dim::Overworld.index()]
                    .as_ref()
                    .map(|w| w.seed())
                    .unwrap_or_else(|| boot.world.seed())
            };
            vec![format!("Semilla: {}", seed)]
        }
        Command::Clear(None) => {
            let mut removed = 0u32;
            for s in boot.inventory.slots.iter_mut() {
                if !s.is_empty() {
                    removed += s.count as u32;
                    *s = Slot::EMPTY;
                }
            }
            if !boot.inventory.cursor.is_empty() {
                removed += boot.inventory.cursor.count as u32;
                boot.inventory.cursor = Slot::EMPTY;
            }
            vec![format!("Inventario vaciado ({} objetos eliminados).", removed)]
        }
        Command::Clear(Some(item)) => {
            let mut removed = 0u32;
            for s in boot.inventory.slots.iter_mut() {
                if s.item == item && !s.is_empty() {
                    removed += s.count as u32;
                    *s = Slot::EMPTY;
                }
            }
            if boot.inventory.cursor.item == item && !boot.inventory.cursor.is_empty() {
                removed += boot.inventory.cursor.count as u32;
                boot.inventory.cursor = Slot::EMPTY;
            }
            vec![format!(
                "Eliminados {} × {} del inventario.",
                removed,
                items::name(item)
            )]
        }
    }
}

/// Texto de ayuda para el chat (líneas para el overlay local).
pub fn help_lines() -> Vec<String> {
    HELP_LINES.iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_gamemode_y_aliases() {
        assert_eq!(parse_command("/gamemode creative"), Ok(Command::Gamemode(Some(GameMode::Creative))));
        assert_eq!(parse_command("gamemode 1"), Ok(Command::Gamemode(Some(GameMode::Creative))));
        assert_eq!(parse_command("/gm s"), Ok(Command::Gamemode(Some(GameMode::Survival))));
        assert_eq!(
            parse_command("/gamemode @s creative"),
            Ok(Command::Gamemode(Some(GameMode::Creative)))
        );
        assert_eq!(parse_command("/gm toggle"), Ok(Command::Gamemode(None)));
        assert!(parse_command("/gamemode").is_err());
        assert!(parse_command("/gamemode raro").is_err());
        assert!(parse_command("/gamemode otro creative").is_err());
    }

    #[test]
    fn parsea_give_tp_time_weather_y_dificultad() {
        assert_eq!(
            parse_command("/give diamond 5"),
            Ok(Command::Give { item: items::DIAMOND, count: 5 })
        );
        assert_eq!(
            parse_command("/give @s 5 64"),
            Ok(Command::Give { item: 5, count: 64 })
        );
        assert_eq!(
            parse_command("/give @p Stone Brick 2"),
            Ok(Command::Give { item: items::parse("Stone Brick").unwrap(), count: 2 })
        );
        assert!(parse_command("/give nope 1").is_err());
        assert!(parse_command("/give @s diamond 0").is_err());
        assert_eq!(
            parse_command("/tp 10 20 30"),
            Ok(Command::Tp { x: Coord::Abs(10.0), y: Coord::Abs(20.0), z: Coord::Abs(30.0) })
        );
        assert_eq!(
            parse_command("/tp ~ ~5 ~-2"),
            Ok(Command::Tp { x: Coord::Rel(0.0), y: Coord::Rel(5.0), z: Coord::Rel(-2.0) })
        );
        assert_eq!(Coord::Rel(3.0).resolve(10.0), 13.0);
        assert_eq!(parse_command("/time set day"), Ok(Command::TimeSet(1000)));
        assert_eq!(parse_command("/time set noon"), Ok(Command::TimeSet(6000)));
        assert_eq!(parse_command("/time set 13000"), Ok(Command::TimeSet(13000)));
        assert_eq!(parse_command("/time add -6500"), Ok(Command::TimeAdd(-6500)));
        assert_eq!(parse_command("/time query time"), Ok(Command::TimeGet));
        assert_eq!(parse_command("/weather rain"), Ok(Command::WeatherSet(WeatherKind::Precip)));
        assert_eq!(parse_command("/weather storm"), Ok(Command::WeatherSet(WeatherKind::Storm)));
        assert_eq!(parse_command("/weather clear"), Ok(Command::WeatherSet(WeatherKind::Clear)));
        assert_eq!(
            parse_command("/difficulty peaceful"),
            Ok(Command::DifficultySet(Difficulty::Peaceful))
        );
        assert_eq!(parse_command("/difficulty hard"), Ok(Command::DifficultySet(Difficulty::Hard)));
        assert_eq!(parse_command("/seed"), Ok(Command::Seed));
        assert_eq!(parse_command("/clear"), Ok(Command::Clear(None)));
        assert_eq!(
            parse_command("/clear diamond"),
            Ok(Command::Clear(Some(items::DIAMOND)))
        );
        assert_eq!(parse_command("/help"), Ok(Command::Help));
        assert!(parse_command("/inventado").is_err());
    }

    #[test]
    fn ayuda_y_tp_invalido() {
        assert!(!help_lines().is_empty());
        assert!(parse_command("/tp 1 2").is_err());
        assert!(parse_command("/tp 1 hola 3").is_err());
        assert!(parse_command("/time set nunca").is_err());
        assert!(parse_command("/weather tornado").is_err());
        assert!(parse_command("/difficulty imposible").is_err());
    }
}
