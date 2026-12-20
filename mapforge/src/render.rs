//! Render isométrico sombreado (estilo visor 3D/Blender) de un volumen de
//! bloques a PNG RGB: proyección ortográfica, z-buffer, iluminación por
//! cara y oclusión ambiental por vértice. Sin dependencias externas.

use crate::blocks::{self, AIR};
use crate::volume::Volume;

pub struct RenderOptions {
    pub width: usize,
    pub height: usize,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            width: 960,
            height: 720,
            yaw_deg: 35.0,
            pitch_deg: 27.0,
        }
    }
}

#[inline]
fn hash3(x: i32, y: i32, z: i32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ (z as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

#[inline]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-9 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[inline]
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn mul(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn face_dirs() -> [([i32; 3], [f32; 3], [[f32; 3]; 4]); 6] {
    [
        // +X
        (
            [1, 0, 0],
            [1.0, 0.0, 0.0],
            [
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
        ),
        // -X
        (
            [-1, 0, 0],
            [-1.0, 0.0, 0.0],
            [
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 1.0, 0.0],
            ],
        ),
        // +Y
        (
            [0, 1, 0],
            [0.0, 1.0, 0.0],
            [
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 0.0],
            ],
        ),
        // -Y
        (
            [0, -1, 0],
            [0.0, -1.0, 0.0],
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
        ),
        // +Z
        (
            [0, 0, 1],
            [0.0, 0.0, 1.0],
            [
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
        ),
        // -Z
        (
            [0, 0, -1],
            [0.0, 0.0, -1.0],
            [
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
            ],
        ),
    ]
}

/// Devuelve (ancho, alto, rgb) con la vista isométrica del volumen.
pub fn render_volume_iso(
    vol: &Volume,
    opts: &RenderOptions,
) -> Result<(usize, usize, Vec<u8>), String> {
    if vol.sx == 0 || vol.sy == 0 || vol.sz == 0 {
        return Err("volumen vacío".into());
    }
    let w = opts.width.clamp(32, 4096);
    let h = opts.height.clamp(32, 4096);
    let pitch = opts.pitch_deg.clamp(5.0, 85.0).to_radians();
    let yaw = opts.yaw_deg.to_radians();

    // Caja ajustada al contenido real (sin aire alrededor).
    let mut min = [i32::MAX; 3];
    let mut max = [i32::MIN; 3];
    for y in 0..vol.sy {
        for z in 0..vol.sz {
            for x in 0..vol.sx {
                if vol.get(x, y, z) != AIR {
                    let p = [x as i32, y as i32, z as i32];
                    for k in 0..3 {
                        min[k] = min[k].min(p[k]);
                        max[k] = max[k].max(p[k]);
                    }
                }
            }
        }
    }
    if min[0] == i32::MAX {
        return Err("el volumen no contiene bloques".into());
    }
    let bmin = [min[0] as f32, min[1] as f32, min[2] as f32];
    let bmax = [
        (max[0] + 1) as f32,
        (max[1] + 1) as f32,
        (max[2] + 1) as f32,
    ];
    let center = [
        (bmin[0] + bmax[0]) * 0.5,
        (bmin[1] + bmax[1]) * 0.5,
        (bmin[2] + bmax[2]) * 0.5,
    ];

    // Cámara ortográfica mirando al centro desde (+X,+Y,+Z) según yaw/pitch.
    let dir = norm([
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        yaw.cos() * pitch.cos(),
    ]);
    let forward = mul(dir, -1.0);
    let world_up = [0.0, 1.0, 0.0];
    let right = norm(cross(forward, world_up));
    let up = norm(cross(right, forward));
    let light = norm([-0.5, 0.9, 0.6]);

    // Ajuste de escala a partir de las 8 esquinas de la caja.
    let mut umin = f32::INFINITY;
    let mut umax = f32::NEG_INFINITY;
    let mut vmin = f32::INFINITY;
    let mut vmax = f32::NEG_INFINITY;
    for &cx in &[bmin[0], bmax[0]] {
        for &cy in &[bmin[1], bmax[1]] {
            for &cz in &[bmin[2], bmax[2]] {
                let p = sub([cx, cy, cz], center);
                let u = dot(p, right);
                let v = dot(p, up);
                umin = umin.min(u);
                umax = umax.max(u);
                vmin = vmin.min(v);
                vmax = vmax.max(v);
            }
        }
    }
    let ur = (umax - umin).max(0.001);
    let vr = (vmax - vmin).max(0.001);
    let scale = ((w as f32 * 0.84) / ur).min((h as f32 * 0.84) / vr);
    let umid = (umin + umax) * 0.5;
    let vmid = (vmin + vmax) * 0.5;
    let cx_pix = w as f32 * 0.5;
    let cy_pix = h as f32 * 0.5;

    // Fondo degradado con viñeta suave.
    let mut rgb = vec![0u8; w * h * 3];
    let top_bg = [30.0f32, 38.0, 54.0];
    let bot_bg = [64.0f32, 70.0, 82.0];
    for py in 0..h {
        let t = py as f32 / (h.max(2) - 1) as f32;
        for px in 0..w {
            let nx = (px as f32 / w as f32 - 0.5) * 2.0;
            let ny = (py as f32 / h as f32 - 0.5) * 2.0;
            let vign = (1.0 - 0.18 * (nx * nx + ny * ny)).clamp(0.55, 1.0);
            let i = (px + py * w) * 3;
            for c in 0..3 {
                rgb[i + c] = ((top_bg[c] + (bot_bg[c] - top_bg[c]) * t) * vign).clamp(0.0, 255.0) as u8;
            }
        }
    }
    let mut zbuf = vec![f32::INFINITY; w * h];

    let faces = face_dirs();
    // Proyección de un punto del mundo a pantalla/depth.
    let project = |p: [f32; 3]| -> (f32, f32, f32) {
        let q = sub(p, center);
        let u = dot(q, right);
        let v = dot(q, up);
        let d = dot(q, forward);
        (
            cx_pix + (u - umid) * scale,
            cy_pix - (v - vmid) * scale,
            d,
        )
    };
    let solid = |x: i32, y: i32, z: i32| -> bool {
        x >= 0
            && y >= 0
            && z >= 0
            && (x as usize) < vol.sx
            && (y as usize) < vol.sy
            && (z as usize) < vol.sz
            && vol.get(x as usize, y as usize, z as usize) != AIR
    };

    let mut tri = |a: (f32, f32, f32, f32),
                   b: (f32, f32, f32, f32),
                   c: (f32, f32, f32, f32),
                   col: [f32; 3],
                   ao: [f32; 3]| {
        // a,b,c = (sx, sy, depth, ao)
        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if area.abs() < 1e-6 {
            return;
        }
        let minx = a.0.min(b.0).min(c.0).floor().max(0.0) as i32;
        let maxx = a.0.max(b.0).max(c.0).ceil().min(w as f32 - 1.0) as i32;
        let miny = a.1.min(b.1).min(c.1).floor().max(0.0) as i32;
        let maxy = a.1.max(b.1).max(c.1).ceil().min(h as f32 - 1.0) as i32;
        if minx > maxx || miny > maxy {
            return;
        }
        let inv_area = 1.0 / area;
        for py in miny..=maxy {
            let fy = py as f32 + 0.5;
            for px in minx..=maxx {
                let fx = px as f32 + 0.5;
                let w0 = ((b.0 - fx) * (c.1 - fy) - (b.1 - fy) * (c.0 - fx)) * inv_area;
                let w1 = ((c.0 - fx) * (a.1 - fy) - (c.1 - fy) * (a.0 - fx)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-5 || w1 < -1e-5 || w2 < -1e-5 {
                    continue;
                }
                let depth = w0 * a.2 + w1 * b.2 + w2 * c.2;
                let idx = px as usize + py as usize * w;
                if depth >= zbuf[idx] {
                    continue;
                }
                let aov = (w0 * ao[0] + w1 * ao[1] + w2 * ao[2]).clamp(0.5, 1.0);
                zbuf[idx] = depth;
                let o = idx * 3;
                rgb[o] = (col[0] * aov).clamp(0.0, 255.0) as u8;
                rgb[o + 1] = (col[1] * aov).clamp(0.0, 255.0) as u8;
                rgb[o + 2] = (col[2] * aov).clamp(0.0, 255.0) as u8;
            }
        }
    };

    for y in min[1]..=max[1] {
        for z in min[2]..=max[2] {
            for x in min[0]..=max[0] {
                let b = vol.get(x as usize, y as usize, z as usize);
                if b == AIR {
                    continue;
                }
                let base = blocks::block_rgb(b);
                let var = 0.95
                    + 0.09 * ((hash3(x, y, z) & 0xff) as f32 / 255.0);
                for &(nd, normal, quad) in &faces {
                    let nx = x + nd[0];
                    let ny = y + nd[1];
                    let nz = z + nd[2];
                    if solid(nx, ny, nz) {
                        continue;
                    }
                    // Backface culling: solo caras que miran a la cámara.
                    if dot(normal, forward) >= -1e-4 {
                        continue;
                    }
                    let ndotl = dot(normal, light).max(0.0);
                    let shade = (0.43 + 0.57 * ndotl) * var;
                    // Ejes locales de la cara para la oclusión ambiental.
                    let u_axis: [i32; 3] = if nd[0] != 0 {
                        [0, 1, 0]
                    } else {
                        [1, 0, 0]
                    };
                    let v_axis: [i32; 3] = if nd[2] != 0 {
                        [0, 1, 0]
                    } else {
                        [0, 0, 1]
                    };
                    let mut scr = [(0.0f32, 0.0f32, 0.0f32, 1.0f32); 4];
                    let mut ao_vals = [1.0f32; 4];
                    for (k, &lp) in quad.iter().enumerate() {
                        let p = [x as f32 + lp[0], y as f32 + lp[1], z as f32 + lp[2]];
                        let (sx, sy, depth) = project(p);
                        // Esquinas du/dv = -1 o +1 según el vértice en los ejes u/v.
                        let du = if u_axis[0] != 0 {
                            if lp[0] > 0.5 { 1 } else { -1 }
                        } else if lp[1] > 0.5 {
                            1
                        } else {
                            -1
                        };
                        let dv = if v_axis[2] != 0 {
                            if lp[2] > 0.5 { 1 } else { -1 }
                        } else if lp[1] > 0.5 {
                            1
                        } else {
                            -1
                        };
                        let side1 = solid(
                            nx + u_axis[0] * du,
                            ny + u_axis[1] * du,
                            nz + u_axis[2] * du,
                        );
                        let side2 = solid(
                            nx + v_axis[0] * dv,
                            ny + v_axis[1] * dv,
                            nz + v_axis[2] * dv,
                        );
                        let corner = solid(
                            nx + u_axis[0] * du + v_axis[0] * dv,
                            ny + u_axis[1] * du + v_axis[1] * dv,
                            nz + u_axis[2] * du + v_axis[2] * dv,
                        );
                        let occ = if side1 && side2 {
                            0
                        } else {
                            3 - (side1 as i32 + side2 as i32 + corner as i32)
                        };
                        let ao = match occ {
                            0 => 0.56,
                            1 => 0.72,
                            2 => 0.87,
                            _ => 1.0,
                        };
                        ao_vals[k] = ao;
                        scr[k] = (sx, sy, depth, ao);
                    }
                    let col = [
                        base[0] as f32 * shade,
                        base[1] as f32 * shade,
                        base[2] as f32 * shade,
                    ];
                    tri(scr[0], scr[1], scr[2], col, [ao_vals[0], ao_vals[1], ao_vals[2]]);
                    tri(scr[0], scr[2], scr[3], col, [ao_vals[0], ao_vals[2], ao_vals[3]]);
                }
            }
        }
    }
    Ok((w, h, rgb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderiza_cubo_y_fondo() {
        let mut v = Volume::new(3, 3, 3);
        v.set(1, 1, 1, 1);
        let (w, h, rgb) = render_volume_iso(&v, &RenderOptions { width: 96, height: 96, ..Default::default() }).unwrap();
        assert_eq!(rgb.len(), w * h * 3);
        // El cubo de piedra gris debe cubrir píxeles del centro.
        let mut gray = 0usize;
        let mut bg = 0usize;
        for y in 0..h {
            for x in 0..w {
                let i = (x + y * w) * 3;
                let (r, g, b) = (rgb[i], rgb[i + 1], rgb[i + 2]);
                if r.abs_diff(g) < 12 && g.abs_diff(b) < 16 && r > 70 {
                    gray += 1;
                }
                if b > r + 8 {
                    bg += 1;
                }
            }
        }
        assert!(gray > 200, "el cubo debe verse ({} px grises)", gray);
        assert!(bg > 1000, "el fondo degradado azulado debe existir");
        assert!(render_volume_iso(&Volume::new(2, 2, 2), &RenderOptions::default()).is_err());
    }

    #[test]
    fn render_distingue_colores_y_angulos() {
        let mut v = Volume::new(4, 4, 4);
        for x in 0..4 {
            for y in 0..4 {
                for z in 0..4 {
                    v.set(x, y, z, if y == 3 { 180 } else if x == 3 { 10 } else { 2 });
                }
            }
        }
        let (_, _, a) = render_volume_iso(&v, &RenderOptions { width: 64, height: 64, yaw_deg: 35.0, pitch_deg: 27.0 }).unwrap();
        let (_, _, b) = render_volume_iso(&v, &RenderOptions { width: 64, height: 64, yaw_deg: 125.0, pitch_deg: 40.0 }).unwrap();
        assert_ne!(a, b);
        let red = a.chunks(3).filter(|c| c[0] > c[2] + 60).count();
        assert!(red > 20, "debe haber píxeles rojos (lana roja)");
    }
}
