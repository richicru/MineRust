//! Vistas previas ortográficas (planta, alzado frontal y lateral) a PNG para
//! comprobar visualmente los mapas generados sin abrir el juego.

use crate::blocks::{self, AIR};
use crate::mapdoc::{MapDoc, MAP_HEIGHT, MAP_SIZE_X, MAP_SIZE_Z};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Top,
    Front,
    Side,
}

pub fn render_map(map: &MapDoc, view: View, scale: usize) -> (usize, usize, Vec<u8>) {
    let scale = scale.clamp(1, 8);
    let (bw, bh) = match view {
        View::Top => (MAP_SIZE_X, MAP_SIZE_Z),
        View::Front | View::Side => (MAP_SIZE_X, MAP_HEIGHT),
    };
    let mut base = vec![[18u8, 22u8, 30u8]; bw * bh];
    match view {
        View::Top => {
            for z in 0..MAP_SIZE_Z {
                for x in 0..MAP_SIZE_X {
                    let mut found = None;
                    for y in (0..MAP_HEIGHT as i32).rev() {
                        let b = map.get_block(x as i32, y, z as i32);
                        if b != AIR {
                            found = Some((y, b));
                            break;
                        }
                    }
                    if let Some((y, b)) = found {
                        let c = blocks::block_rgb(b);
                        let shade = 0.52 + 0.48 * (y as f32 / 60.0).min(1.0);
                        base[x + z * bw] = [
                            (c[0] as f32 * shade).min(255.0) as u8,
                            (c[1] as f32 * shade).min(255.0) as u8,
                            (c[2] as f32 * shade).min(255.0) as u8,
                        ];
                    }
                }
            }
        }
        View::Front => {
            // Vista desde +Z hacia -Z (fachada sur): primer bloque no-AIR
            // recorriendo z de mayor a menor.
            for x in 0..MAP_SIZE_X {
                for y in 0..MAP_HEIGHT {
                    let mut found = None;
                    for z in (0..MAP_SIZE_Z as i32).rev() {
                        let b = map.get_block(x as i32, y as i32, z);
                        if b != AIR {
                            found = Some((z, b));
                            break;
                        }
                    }
                    let py = MAP_HEIGHT - 1 - y;
                    if let Some((z, b)) = found {
                        let c = blocks::block_rgb(b);
                        let shade = 0.72 + 0.28 * (z as f32 / MAP_SIZE_Z as f32);
                        base[x + py * bw] = [
                            (c[0] as f32 * shade).min(255.0) as u8,
                            (c[1] as f32 * shade).min(255.0) as u8,
                            (c[2] as f32 * shade).min(255.0) as u8,
                        ];
                    }
                }
            }
        }
        View::Side => {
            // Vista desde +X hacia -X: primer bloque recorriendo x descendente.
            for z in 0..MAP_SIZE_Z {
                for y in 0..MAP_HEIGHT {
                    let mut found = None;
                    for x in (0..MAP_SIZE_X as i32).rev() {
                        let b = map.get_block(x, y as i32, z as i32);
                        if b != AIR {
                            found = Some((x, b));
                            break;
                        }
                    }
                    let py = MAP_HEIGHT - 1 - y;
                    if let Some((x, b)) = found {
                        let c = blocks::block_rgb(b);
                        let shade = 0.72 + 0.28 * (x as f32 / MAP_SIZE_X as f32);
                        base[z + py * bw] = [
                            (c[0] as f32 * shade).min(255.0) as u8,
                            (c[1] as f32 * shade).min(255.0) as u8,
                            (c[2] as f32 * shade).min(255.0) as u8,
                        ];
                    }
                }
            }
        }
    }
    let ow = bw * scale;
    let oh = bh * scale;
    let mut rgb = Vec::with_capacity(ow * oh * 3);
    for sy in 0..oh {
        let by = sy / scale;
        for sx in 0..ow {
            let bx = sx / scale;
            let c = base[bx + by * bw];
            rgb.extend_from_slice(&c);
        }
    }
    (ow, oh, rgb)
}
