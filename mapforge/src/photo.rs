//! Convierte una fotografía o ilustración en una escultura-relieve de
//! bloques (estilo `relief`/`facade`) o un mosaico plano (`mosaic`).

use crate::blocks::{self, AIR};
use crate::image::{resize, Image};
use crate::volume::Volume;

pub struct PhotoOptions {
    pub width: usize,
    pub max_height: usize,
    /// "relief" (bajorrelieve), "facade" (relieve más profundo) o "mosaic".
    pub style: String,
    /// Capas extra de profundidad para el relieve (0 = mosaico).
    pub depth: usize,
    pub dither: bool,
    pub plinth: bool,
}

fn target_size(img: &Image, opts: &PhotoOptions) -> Result<(usize, usize), String> {
    if img.w == 0 || img.h == 0 {
        return Err("imagen vacía".into());
    }
    let max_w = 184usize;
    let plinth_extra = if opts.plinth { 1 } else { 0 };
    // 251 capas construibles desde y=5 hasta y=255 (el zócalo ocupa una).
    let max_h = opts
        .max_height
        .clamp(8, 251usize.saturating_sub(plinth_extra))
        .min(251usize.saturating_sub(plinth_extra));
    let w0 = opts.width.clamp(8, max_w);
    let aspect = img.h as f64 / img.w as f64;
    let mut w = w0;
    let mut h = ((w as f64 * aspect).round() as usize).max(1);
    if h > max_h {
        h = max_h;
        w = ((h as f64 / aspect).round() as usize).clamp(1, max_w);
    }
    if h == 0 || w == 0 {
        return Err("dimensiones de imagen resultantes inválidas".into());
    }
    Ok((w, h))
}

/// Convierte la imagen en un volumen de bloques (ancho X, alto Y, fondo Z;
/// el frente del relieve mira hacia +Z).
pub fn photo_to_volume(img: &Image, opts: &PhotoOptions) -> Result<Volume, String> {
    let (w, h) = target_size(img, opts)?;
    let sm = resize(img, w, h);
    let style = opts.style.to_lowercase();
    let mosaic = style == "mosaic";
    let depth_extra = if mosaic { 0 } else { opts.depth.clamp(0, 20) } ;
    let plinth = opts.plinth;
    let off = if plinth { 1usize } else { 0usize };

    // Cuantización con dithering opcional (Floyd–Steinberg).
    let mut work: Vec<[f32; 3]> = sm.px.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    let mut chosen = vec![0u8; w * h];
    let mut max_layers = 1usize;
    for y in 0..h {
        for x in 0..w {
            let i = x + y * w;
            let p = sm.px[i];
            if p[3] < 32 && opts.dither {
                continue;
            }
            let cur = work[i];
            let q = [
                cur[0].clamp(0.0, 255.0) as u8,
                cur[1].clamp(0.0, 255.0) as u8,
                cur[2].clamp(0.0, 255.0) as u8,
            ];
            let block = blocks::nearest_block(q);
            chosen[i] = block;
            if opts.dither && p[3] >= 32 {
                let pal = blocks::block_rgb(block);
                let err = [
                    cur[0] - pal[0] as f32,
                    cur[1] - pal[1] as f32,
                    cur[2] - pal[2] as f32,
                ];
                let mut add = |xx: isize, yy: isize, f: f32| {
                    if xx >= 0 && yy >= 0 && xx < w as isize && yy < h as isize {
                        let j = xx as usize + yy as usize * w;
                        for c in 0..3 {
                            work[j][c] = (work[j][c] + err[c] * f).clamp(0.0, 255.0);
                        }
                    }
                };
                add(x as isize + 1, y as isize, 7.0 / 16.0);
                add(x as isize - 1, y as isize + 1, 3.0 / 16.0);
                add(x as isize, y as isize + 1, 5.0 / 16.0);
                add(x as isize + 1, y as isize + 1, 1.0 / 16.0);
            }
        }
    }
    // Calcular capas por píxel a partir de la luminancia original.
    let mut layers = vec![1usize; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = x + y * w;
            let p = sm.px[i];
            if p[3] < 32 {
                layers[i] = 0;
                continue;
            }
            if depth_extra > 0 {
                let lum = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                let t = (lum / 255.0).clamp(0.0, 1.0).powf(1.15);
                let d = 1 + (t * depth_extra as f32).round() as usize;
                layers[i] = d.clamp(1, depth_extra + 1);
            }
            max_layers = max_layers.max(layers[i]);
        }
    }
    let sx = w + if plinth { 2 } else { 0 };
    let sy = h + off;
    let sz = max_layers + if plinth { 2 } else { 0 };
    if sy > 251 {
        return Err(format!("la imagen ocupa {} bloques de alto; reduce --width/--max-height", sy));
    }
    let mut vol = Volume::new(sx, sy, sz);
    if plinth {
        for x in 0..sx {
            for z in 0..sz {
                vol.set(x, 0, z, blocks::STONE_BRICK);
            }
        }
    }
    for row in 0..h {
        let y = off + (h - 1 - row); // fila superior arriba
        for x in 0..w {
            let i = x + row * w;
            let b = chosen[i];
            if b == AIR || layers[i] == 0 {
                continue;
            }
            for d in 0..layers[i] {
                vol.set(x + off, y, d + off, b);
            }
        }
    }
    let _ = style;
    Ok(vol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Image;

    #[test]
    fn foto_a_relieve_y_mosaico() {
        let mut img = Image::new(16, 12);
        for y in 0..12 {
            for x in 0..16 {
                img.set(x, y, [(x * 16) as u8, (y * 20) as u8, 128, 255]);
            }
        }
        let opts = PhotoOptions {
            width: 32,
            max_height: 40,
            style: "relief".into(),
            depth: 3,
            dither: false,
            plinth: true,
        };
        let vol = photo_to_volume(&img, &opts).unwrap();
        assert_eq!((vol.sx, vol.sy), (34, 25));
        assert!(vol.sx > 10 && vol.sy > 10);
        assert!(vol.sz >= 3 && vol.sz <= 7);
        assert!(vol.non_air() > 100);
        let opts2 = PhotoOptions { style: "mosaic".into(), depth: 5, plinth: false, ..opts };
        let v2 = photo_to_volume(&img, &opts2).unwrap();
        assert_eq!((v2.sx, v2.sy, v2.sz), (32, 24, 1));
    }
}
