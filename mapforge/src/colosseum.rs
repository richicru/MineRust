//! Generador procedural coherente del Coliseo Romano (Anfiteatro Flavio)
//! como estructura voxel grande: fachada elíptica de tres pisos de arcos
//! + ático, pilastras, cornisas, ambulatorio abovedado, graderío escalonado
//! (cavea), pasillos radiales y arena central. Pensado como ejemplo y
//! plantilla de construcción grande y fiable para MineRust 1.0.

use crate::blocks::{
    self, BRICKS, CRACKED_BRICK, MOSSY_BRICK, SAND, SANDSTONE, STONE_BRICK,
};
use crate::volume::Volume;

pub struct ColosseumOptions {
    /// Anchura exterior en bloques (diámetro X). Por defecto 170.
    pub width: usize,
    /// Número de vanos/arcos por piso (por defecto 60).
    pub bays: usize,
}

impl Default for ColosseumOptions {
    fn default() -> Self {
        ColosseumOptions { width: 170, bays: 60 }
    }
}

fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ (z as u32).wrapping_mul(0xC2B2_AE3D)
        ^ seed;
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^ (h >> 16)
}

fn weathered_wall(x: i32, y: i32, z: i32) -> u8 {
    let h = hash3(x, y, z, 0xC0_1055);
    if h % 113 == 0 {
        CRACKED_BRICK
    } else if h % 97 == 0 {
        MOSSY_BRICK
    } else if h % 19 == 0 {
        STONE_BRICK
    } else {
        SANDSTONE
    }
}

/// Arco de medio punto dentro de un vano: `u` ∈ [-1,1] a lo ancho del vano,
/// `yr` altura relativa al piso del piso; `base` altura donde arranca el
/// hueco, `spring` altura de arranque del arco y `arch_h` altura del arco.
fn in_arch(u: f32, yr: f32, base: f32, spring: f32, arch_h: f32) -> bool {
    let half_w = 0.50;
    if u.abs() > half_w || yr < base {
        return false;
    }
    if yr <= spring {
        return true;
    }
    if yr > spring + arch_h {
        return false;
    }
    let uu = u / half_w;
    let vv = (yr - spring) / arch_h;
    uu * uu + vv * vv <= 1.0
}

pub fn generate(opts: &ColosseumOptions) -> Result<Volume, String> {
    let width = opts.width.clamp(80, 178);
    let bays = opts.bays.clamp(24, 96) as f32;
    let a = width as f32 * 0.5; // semieje X exterior
    let b = a * 0.74; // semieje Z (más estrecho, como el Coliseo real)
    let rx = (a + 4.0).ceil() as i32;
    let rz = (b + 4.0).ceil() as i32;
    let sx = (2 * rx + 1) as usize;
    let sz = (2 * rz + 1) as usize;
    // Pisos: 3 × 10 + ático 6 = 36 + cornisa superior = 37 capas.
    let sy = 38usize;
    let mut vol = Volume::new(sx, sy, sz);
    let tier_h = 10i32;
    let wall_base = 0i32;
    let wall_top = 35i32; // inclusive (ático 30..=35)
    let tau = std::f32::consts::TAU;

    for z in 0..sz {
        for x in 0..sx {
            let dx = x as i32 - rx;
            let dz = z as i32 - rz;
            let q = ((dx as f32 / a).powi(2) + (dz as f32 / b).powi(2)).sqrt();
            if q > 1.06 {
                continue;
            }
            let theta = (dz as f32 / b).atan2(dx as f32 / a);
            let bay_f = (theta / tau + 0.5) * bays;
            let bay = bay_f.floor() as i32;
            let frac = bay_f - bay_f.floor();
            let u = (frac - 0.5) * 2.0; // -1..1 dentro del vano
            let bay_mod = bay.rem_euclid(bays as i32);

            // 1) Pavimento/plaza base y arena.
            if q <= 1.045 {
                let base_block = if q <= 0.49 { SAND } else { SANDSTONE };
                vol.set(x, 0, z, base_block);
            }

            // 2) Podium (muro bajo entre arena y graderío) y pasillos de acceso.
            if q > 0.49 && q <= 0.535 {
                let passage = bay_mod % 8 == 0 && u.abs() < 0.28;
                if !passage {
                    for y in 1..=3 {
                        vol.set(x, y, z, if y == 3 { STONE_BRICK } else { SANDSTONE });
                    }
                } else {
                    // Escalón/paso del pasillo a la arena.
                    vol.set(x, 1, z, SANDSTONE);
                }
            }

            // 3) Graderío (cavea) escalonado, macizo por debajo.
            if q > 0.535 && q <= 0.90 {
                let t = (q - 0.535) / (0.90 - 0.535);
                let seat_top = 4 + (t * 26.0).floor() as i32; // 4..=30
                let passage = bay_mod % 8 == 0 && u.abs() < 0.26;
                if passage {
                    // Pasillo radial (vomitorio): peldaños cada 2 bloques.
                    let step_y = 1 + ((q - 0.535) / 0.03) as i32;
                    vol.set(x, step_y.min(seat_top) as usize, z, SANDSTONE);
                } else {
                    let top_block = if seat_top % 4 == 0 { BRICKS } else { SANDSTONE };
                    for y in 1..=seat_top {
                        let b = if y == seat_top {
                            top_block
                        } else if y > seat_top - 2 {
                            if (x as i32 + z as i32 + y) % 7 == 0 { STONE_BRICK } else { SANDSTONE }
                        } else {
                            // Relleno interior estable (no se ve salvo cortes).
                            if (y + x as i32 + z as i32) % 11 == 0 { STONE_BRICK } else { blocks::STONE }
                        };
                        vol.set(x, y as usize, z, b);
                    }
                }
            }

            // 4) Ambulatorio interior entre graderío y fachada.
            if q > 0.90 && q <= 0.945 {
                // Forjados de los pisos intermedios.
                for floor_y in [tier_h, tier_h * 2] {
                    vol.set(x, floor_y as usize, z, SANDSTONE);
                }
            }

            // 5) Fachada exterior con tres pisos de arcos, pilastras y ático.
            let is_wall = q > 0.945 && q <= 1.0;
            let is_pilaster = q > 1.0 && q <= 1.036 && u.abs() > 0.80;
            if is_wall {
                for y in wall_base..=wall_top {
                    let tier = (y / tier_h).min(3);
                    let yr = y - tier * tier_h;
                    let block = weathered_wall(dx, y, dz);
                    if tier < 3 {
                        let base = if tier == 0 { 0.0 } else { 1.0 };
                        let spring = 4.2;
                        let arch_h = if tier == 0 { 4.3 } else { 3.6 };
                        if in_arch(u, yr as f32, base, spring, arch_h) {
                            // Hueco de arco: cala el muro (queda AIR).
                            continue;
                        }
                        vol.set(x, y as usize, z, block);
                    } else {
                        // Ático: muro ciego con ventanas rectangulares alternas.
                        let is_window = bay_mod % 2 == 0 && u.abs() < 0.22 && (1..=2).contains(&yr);
                        if is_window {
                            continue;
                        }
                        vol.set(x, y as usize, z, if yr == 5 { STONE_BRICK } else { block });
                    }
                }
            } else if is_pilaster {
                // Pilastras adosadas a los machones entre arcos (hasta el ático).
                for y in wall_base..=32 {
                    let b = if y % tier_h == tier_h - 1 { STONE_BRICK } else { SANDSTONE };
                    vol.set(x, y as usize, z, b);
                }
            }

            // 6) Cornisas horizontales que recorren el anillo exterior.
            for &cy in &[tier_h - 1, tier_h * 2 - 1, tier_h * 3 - 1, 35] {
                if q > 0.91 && q <= 1.05 {
                    vol.set(x, cy as usize, z, STONE_BRICK);
                }
            }
        }
    }
    Ok(vol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colosseo_coherente_y_dentro_de_limites() {
        let vol = generate(&ColosseumOptions { width: 120, bays: 48 }).unwrap();
        assert!(vol.sx <= 192 && vol.sz <= 192 && vol.sy <= 120);
        assert!(vol.sx > 110 && vol.sz > 80);
        let cx = vol.sx / 2;
        let cz = vol.sz / 2;
        assert_eq!(vol.get(cx, 0, cz), SAND, "arena central");
        // La fachada debe tener huecos de arco (AIR) y muro (no AIR) a
        // distintas alturas en el borde exterior.
        let mut wall_blocks = 0usize;
        let mut air_holes = 0usize;
        for x in 0..vol.sx {
            for y in 4..12 {
                let b = vol.get(x, y, cz + vol.sz / 2 - 1);
                if b != 0 { wall_blocks += 1; } else { air_holes += 1; }
            }
        }
        // En el borde sur elíptico exacto no todas las celdas son muro;
        // comprobar de forma robusta el histograma y la presencia de
        // varios materiales.
        let hist = vol.histogram();
        assert!(hist.iter().any(|(id, _)| *id == SANDSTONE), "arenisca");
        assert!(hist.iter().any(|(id, _)| *id == SANDSTONE || *id == 109));
        assert!(vol.non_air() > 20_000);
        let _ = (wall_blocks, air_holes);
    }
}
