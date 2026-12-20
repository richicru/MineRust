//! Decodificador de imágenes sin dependencias externas (PNG, BMP, PPM) con
//! respaldo opcional para JPEG/otros formatos mediante ImageMagick o ffmpeg
//! si están instalados. Incluye reescalado de área y escritor PNG mínimo
//! (DEFLATE sin compresión) para las vistas previas de MapForge.

use std::fs;
use std::process::Command;

#[derive(Clone, Debug)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    /// RGBA no premultiplicado, fila superior primero.
    pub px: Vec<[u8; 4]>,
}

impl Image {
    pub fn new(w: usize, h: usize) -> Self {
        Image { w, h, px: vec![[0, 0, 0, 0]; w * h] }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> [u8; 4] {
        if x < self.w && y < self.h {
            self.px[x + y * self.w]
        } else {
            [0, 0, 0, 0]
        }
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, p: [u8; 4]) {
        if x < self.w && y < self.h {
            let i = x + y * self.w;
            self.px[i] = p;
        }
    }

}

/// Carga cualquier imagen soportada. JPEG y formatos exóticos usan
/// ImageMagick (`magick`/`convert`) o `ffmpeg` si están disponibles.
pub fn load_image(path: &str) -> Result<Image, String> {
    let data = fs::read(path).map_err(|e| format!("no se pudo leer '{}': {}", path, e))?;
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return decode_png(&data);
    }
    if data.starts_with(b"BM") {
        return decode_bmp(&data);
    }
    if data.starts_with(b"P6") || data.starts_with(b"P3") {
        return decode_ppm(&data);
    }
    // Respaldo para JPEG y otros formatos mediante conversión externa a PPM.
    let note = if data.starts_with(&[0xFF, 0xD8]) {
        "JPEG"
    } else {
        "formato de imagen no reconocido"
    };
    match convert_external(path) {
        Ok(img) => Ok(img),
        Err(e) => Err(format!(
            "{}: no se pudo decodificar '{}' internamente ({}). Instala ImageMagick (magick/convert) o ffmpeg, o convierte la foto a PNG/BMP/PPM. Detalle: {}",
            note, path, note, e
        )),
    }
}

fn convert_external(path: &str) -> Result<Image, String> {
    let mut last = String::new();
    for tool in ["magick", "convert", "ffmpeg"] {
        let output = if tool == "ffmpeg" {
            Command::new("ffmpeg")
                .args(["-v", "error", "-i", path, "-frames:v", "1", "-f", "image2pipe", "-vcodec", "ppm", "-"])
                .output()
        } else {
            Command::new(tool)
                .args([path, "-auto-orient", "-colorspace", "sRGB", "-depth", "8", "ppm:-"])
                .output()
        };
        match output {
            Ok(o) if o.status.success() && !o.stdout.is_empty() => {
                if let Ok(img) = decode_ppm(&o.stdout) {
                    return Ok(img);
                }
                last = format!("{} produjo una salida no válida", tool);
            }
            Ok(o) => {
                last = format!(
                    "{} falló: {}",
                    tool,
                    String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("")
                );
            }
            Err(e) => last = format!("{} no disponible ({})", tool, e),
        }
    }
    Err(last)
}

/// Reescalado por caja (área) para reducir fotos, con muestreo bilineal
/// cuando se amplía. Mantiene alfa.
pub fn resize(img: &Image, nw: usize, nh: usize) -> Image {
    if img.w == nw && img.h == nh {
        return img.clone();
    }
    let mut out = Image::new(nw, nh);
    if img.w >= nw && img.h >= nh {
        for oy in 0..nh {
            let y0 = oy as f64 * img.h as f64 / nh as f64;
            let y1 = (oy + 1) as f64 * img.h as f64 / nh as f64;
            let iy0 = y0.floor() as usize;
            let iy1 = (y1.ceil() as usize).clamp(iy0 + 1, img.h);
            for ox in 0..nw {
                let x0 = ox as f64 * img.w as f64 / nw as f64;
                let x1 = (ox + 1) as f64 * img.w as f64 / nw as f64;
                let ix0 = x0.floor() as usize;
                let ix1 = (x1.ceil() as usize).clamp(ix0 + 1, img.w);
                let mut acc = [0f64; 4];
                let mut total = 0f64;
                for iy in iy0..iy1 {
                    let wy = (y1.min(iy as f64 + 1.0) - y0.max(iy as f64)).max(0.0);
                    for ix in ix0..ix1 {
                        let wx = (x1.min(ix as f64 + 1.0) - x0.max(ix as f64)).max(0.0);
                        let w = wx * wy;
                        if w <= 0.0 {
                            continue;
                        }
                        let p = img.get(ix, iy);
                        let a = p[3] as f64 / 255.0;
                        acc[0] += p[0] as f64 * a * w;
                        acc[1] += p[1] as f64 * a * w;
                        acc[2] += p[2] as f64 * a * w;
                        acc[3] += a * w;
                        total += w;
                    }
                }
                if total > 0.0 {
                    let a = acc[3] / total;
                    if a > 0.001 {
                        out.set(
                            ox,
                            oy,
                            [
                                (acc[0] / acc[3]).round().clamp(0.0, 255.0) as u8,
                                (acc[1] / acc[3]).round().clamp(0.0, 255.0) as u8,
                                (acc[2] / acc[3]).round().clamp(0.0, 255.0) as u8,
                                (a * 255.0).round().clamp(0.0, 255.0) as u8,
                            ],
                        );
                    }
                }
            }
        }
    } else {
        for oy in 0..nh {
            let sy = ((oy as f64 + 0.5) * img.h as f64 / nh as f64 - 0.5).max(0.0);
            let y0 = sy.floor() as usize;
            let y1 = (y0 + 1).min(img.h - 1);
            let fy = sy - y0 as f64;
            for ox in 0..nw {
                let sx = ((ox as f64 + 0.5) * img.w as f64 / nw as f64 - 0.5).max(0.0);
                let x0 = sx.floor() as usize;
                let x1 = (x0 + 1).min(img.w - 1);
                let fx = sx - x0 as f64;
                let mut p = [0f64; 4];
                for (yy, wy) in [(y0, 1.0 - fy), (y1, fy)] {
                    for (xx, wx) in [(x0, 1.0 - fx), (x1, fx)] {
                        let c = img.get(xx, yy);
                        let w = wx * wy;
                        p[0] += c[0] as f64 * w;
                        p[1] += c[1] as f64 * w;
                        p[2] += c[2] as f64 * w;
                        p[3] += c[3] as f64 * w;
                    }
                }
                out.set(
                    ox,
                    oy,
                    [
                        p[0].round().clamp(0.0, 255.0) as u8,
                        p[1].round().clamp(0.0, 255.0) as u8,
                        p[2].round().clamp(0.0, 255.0) as u8,
                        p[3].round().clamp(0.0, 255.0) as u8,
                    ],
                );
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// PPM / BMP
// ---------------------------------------------------------------------------

fn decode_ppm(data: &[u8]) -> Result<Image, String> {
    fn next_token<'a>(data: &'a [u8], off: &mut usize) -> Option<&'a [u8]> {
        loop {
            while *off < data.len() && data[*off].is_ascii_whitespace() {
                *off += 1;
            }
            if *off < data.len() && data[*off] == b'#' {
                while *off < data.len() && data[*off] != b'\n' {
                    *off += 1;
                }
                continue;
            }
            break;
        }
        if *off >= data.len() {
            return None;
        }
        let s = *off;
        while *off < data.len() && !data[*off].is_ascii_whitespace() && data[*off] != b'#' {
            *off += 1;
        }
        Some(&data[s..*off])
    }
    let mut off = 0usize;
    let magic = next_token(data, &mut off).ok_or("PPM vacío")?;
    let w: usize = std::str::from_utf8(next_token(data, &mut off).ok_or("PPM sin ancho")?)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or("PPM ancho inválido")?;
    let h: usize = std::str::from_utf8(next_token(data, &mut off).ok_or("PPM sin alto")?)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or("PPM alto inválido")?;
    let maxv: u32 = std::str::from_utf8(next_token(data, &mut off).ok_or("PPM sin maxval")?)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or("PPM maxval inválido")?;
    if w == 0 || h == 0 || w > 20000 || h > 20000 || maxv == 0 || maxv > 255 {
        return Err("cabecera PPM fuera de rango".into());
    }
    let mut img = Image::new(w, h);
    if magic == b"P6" {
        // Tras maxval hay exactamente un byte de espacio antes de los datos.
        if off >= data.len() {
            return Err("PPM truncado".into());
        }
        off += 1;
        let need = w * h * 3;
        if data.len() < off + need {
            return Err("PPM truncado en los píxeles".into());
        }
        for i in 0..w * h {
            let r = data[off + i * 3];
            let g = data[off + i * 3 + 1];
            let b = data[off + i * 3 + 2];
            img.px[i] = [
                (r as u32 * 255 / maxv) as u8,
                (g as u32 * 255 / maxv) as u8,
                (b as u32 * 255 / maxv) as u8,
                255,
            ];
        }
    } else {
        for i in 0..w * h {
            let mut ch = [0u8; 3];
            for c in &mut ch {
                let tok = next_token(data, &mut off).ok_or("PPM ASCII truncado")?;
                let v: u32 = std::str::from_utf8(tok)
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .ok_or("PPM ASCII valor inválido")?;
                *c = (v * 255 / maxv).min(255) as u8;
            }
            img.px[i] = [ch[0], ch[1], ch[2], 255];
        }
    }
    Ok(img)
}

fn decode_bmp(data: &[u8]) -> Result<Image, String> {
    if data.len() < 54 {
        return Err("BMP truncado".into());
    }
    let pix_off = u32::from_le_bytes(data[10..14].try_into().unwrap()) as usize;
    let dib = u32::from_le_bytes(data[14..18].try_into().unwrap());
    if dib < 40 {
        return Err("BMP con cabecera DIB no soportada".into());
    }
    let w = i32::from_le_bytes(data[18..22].try_into().unwrap());
    let h_raw = i32::from_le_bytes(data[22..26].try_into().unwrap());
    let bpp = u16::from_le_bytes(data[28..30].try_into().unwrap());
    let compression = u32::from_le_bytes(data[30..34].try_into().unwrap());
    if w <= 0 || h_raw == 0 || w > 20000 || h_raw.unsigned_abs() > 20000 {
        return Err("dimensiones BMP inválidas".into());
    }
    if compression != 0 || (bpp != 24 && bpp != 32) {
        return Err("BMP no soportado (solo 24/32 bits sin compresión)".into());
    }
    let top_down = h_raw < 0;
    let h = h_raw.unsigned_abs() as usize;
    let w = w as usize;
    let bytes_pp = bpp as usize / 8;
    let stride = (w * bytes_pp + 3) & !3;
    if data.len() < pix_off + stride * h {
        return Err("BMP truncado en los píxeles".into());
    }
    let mut img = Image::new(w, h);
    for row in 0..h {
        let src_row = if top_down { row } else { h - 1 - row };
        let base = pix_off + src_row * stride;
        for x in 0..w {
            let p = base + x * bytes_pp;
            let b = data[p];
            let g = data[p + 1];
            let r = data[p + 2];
            let a = if bytes_pp == 4 { data[p + 3] } else { 255 };
            img.set(x, row, [r, g, b, a]);
        }
    }
    Ok(img)
}

// ---------------------------------------------------------------------------
// PNG: decoder (8/16 bits y paleta) + inflate + unfilter
// ---------------------------------------------------------------------------

fn be_u32(d: &[u8], off: usize) -> u32 {
    u32::from_be_bytes(d[off..off + 4].try_into().unwrap())
}

fn decode_png(data: &[u8]) -> Result<Image, String> {
    let mut off = 8usize;
    let mut width = 0usize;
    let mut height = 0usize;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    while off + 12 <= data.len() {
        let len = be_u32(data, off) as usize;
        let typ = &data[off + 4..off + 8];
        let body_start = off + 8;
        let body_end = body_start.checked_add(len).ok_or("PNG longitud desbordada")?;
        if body_end + 4 > data.len() {
            return Err("PNG truncado".into());
        }
        let body = &data[body_start..body_end];
        match typ {
            b"IHDR" => {
                if len < 13 {
                    return Err("PNG IHDR inválido".into());
                }
                width = be_u32(body, 0) as usize;
                height = be_u32(body, 4) as usize;
                bit_depth = body[8];
                color_type = body[9];
                if body[10] != 0 || body[11] != 0 {
                    return Err("PNG comprimido con método no soportado".into());
                }
                interlace = body[12];
            }
            b"PLTE" => {
                palette.clear();
                for ch in body.chunks_exact(3) {
                    palette.push([ch[0], ch[1], ch[2]]);
                }
            }
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        off = body_end + 4;
    }
    if width == 0 || height == 0 || width > 20000 || height > 20000 {
        return Err("dimensiones PNG inválidas".into());
    }
    if interlace != 0 {
        return Err("PNG entrelazado (Adam7) no soportado; conviértelo a PNG no entrelazado".into());
    }
    let channels = match color_type {
        0 => 1usize,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(format!("tipo de color PNG {} no soportado", color_type)),
    };
    let depth = bit_depth as usize;
    if !matches!(bit_depth, 1 | 2 | 4 | 8 | 16) {
        return Err(format!("profundidad PNG {} no soportada", bit_depth));
    }
    let bits_pp = channels * depth;
    let row_bytes = (width * bits_pp + 7) / 8;
    let bpp = ((bits_pp + 7) / 8).max(1);
    let raw = inflate_zlib(&idat)?;
    let need = (row_bytes + 1) * height;
    if raw.len() < need {
        return Err(format!("PNG IDAT corto ({} < {})", raw.len(), need));
    }
    let mut prev = vec![0u8; row_bytes];
    let mut cur = vec![0u8; row_bytes];
    let mut img = Image::new(width, height);
    for y in 0..height {
        let f = raw[y * (row_bytes + 1)];
        let src = &raw[y * (row_bytes + 1) + 1..y * (row_bytes + 1) + 1 + row_bytes];
        cur.copy_from_slice(src);
        match f {
            0 => {}
            1 => {
                for i in 0..row_bytes {
                    let left = if i >= bpp { cur[i - bpp] } else { 0 };
                    cur[i] = cur[i].wrapping_add(left);
                }
            }
            2 => {
                for i in 0..row_bytes {
                    cur[i] = cur[i].wrapping_add(prev[i]);
                }
            }
            3 => {
                for i in 0..row_bytes {
                    let left = if i >= bpp { cur[i - bpp] as u16 } else { 0 };
                    let up = prev[i] as u16;
                    cur[i] = cur[i].wrapping_add(((left + up) / 2) as u8);
                }
            }
            4 => {
                for i in 0..row_bytes {
                    let a = if i >= bpp { cur[i - bpp] as i32 } else { 0 };
                    let b = prev[i] as i32;
                    let c = if i >= bpp { prev[i - bpp] as i32 } else { 0 };
                    let p = a + b - c;
                    let pa = (p - a).abs();
                    let pb = (p - b).abs();
                    let pc = (p - c).abs();
                    let pred = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    cur[i] = cur[i].wrapping_add(pred as u8);
                }
            }
            _ => return Err(format!("filtro PNG {} inválido", f)),
        }
        // Extraer muestras de la fila.
        let sample_max = ((1u32 << depth) - 1) as f32;
        let read_sample = |idx: usize| -> u16 {
            match depth {
                8 => cur[idx] as u16,
                16 => u16::from_be_bytes([cur[idx * 2], cur[idx * 2 + 1]]),
                1 | 2 | 4 => {
                    let bit_pos = idx * depth;
                    let byte = cur[bit_pos / 8];
                    let shift = 8 - depth - (bit_pos % 8);
                    ((byte >> shift) & ((1u16 << depth) - 1) as u8) as u16
                }
                _ => 0,
            }
        };
        for x in 0..width {
            let base = x * channels;
            let to8 = |v: u16| -> u8 {
                if depth == 16 {
                    (v >> 8) as u8
                } else if depth == 8 {
                    v as u8
                } else {
                    (v as f32 * 255.0 / sample_max).round() as u8
                }
            };
            let px = match color_type {
                0 => {
                    let g = to8(read_sample(base));
                    let a = if trns.len() >= 2 && read_sample(base) == u16::from_be_bytes([trns[0], trns[1]]) { 0 } else { 255 };
                    [g, g, g, a]
                }
                2 => {
                    let r = to8(read_sample(base));
                    let g = to8(read_sample(base + 1));
                    let b = to8(read_sample(base + 2));
                    [r, g, b, 255]
                }
                3 => {
                    let idx = read_sample(base) as usize;
                    let c = palette.get(idx).copied().unwrap_or([0, 0, 0]);
                    let a = trns.get(idx).copied().unwrap_or(255);
                    [c[0], c[1], c[2], a]
                }
                4 => {
                    let g = to8(read_sample(base));
                    let a = to8(read_sample(base + 1));
                    [g, g, g, a]
                }
                6 => {
                    let r = to8(read_sample(base));
                    let g = to8(read_sample(base + 1));
                    let b = to8(read_sample(base + 2));
                    let a = to8(read_sample(base + 3));
                    [r, g, b, a]
                }
                _ => unreachable!(),
            };
            img.set(x, y, px);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    Ok(img)
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bitbuf: u32,
    bitcnt: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader { data, pos: 0, bitbuf: 0, bitcnt: 0 }
    }
    fn ensure(&mut self, n: u32) -> Result<(), String> {
        while self.bitcnt < n {
            if self.pos >= self.data.len() {
                return Err("flujo DEFLATE truncado".into());
            }
            self.bitbuf |= (self.data[self.pos] as u32) << self.bitcnt;
            self.pos += 1;
            self.bitcnt += 8;
        }
        Ok(())
    }
    fn bits(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure(n)?;
        let v = self.bitbuf & ((1u32 << n) - 1);
        self.bitbuf >>= n;
        self.bitcnt -= n;
        Ok(v)
    }
    fn align_byte(&mut self) {
        let drop = self.bitcnt % 8;
        if drop > 0 {
            self.bitbuf >>= drop;
            self.bitcnt -= drop;
        }
    }
    fn read_byte_aligned(&mut self) -> Result<u8, String> {
        if self.bitcnt >= 8 {
            let v = (self.bitbuf & 0xff) as u8;
            self.bitbuf >>= 8;
            self.bitcnt -= 8;
            Ok(v)
        } else {
            if self.pos >= self.data.len() {
                return Err("flujo DEFLATE truncado".into());
            }
            let v = self.data[self.pos];
            self.pos += 1;
            Ok(v)
        }
    }
}

struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize > 15 {
                return Err("longitud Huffman inválida".into());
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..=15 {
            offsets[bits] = total;
            total += counts[bits];
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize] as usize;
                symbols[idx] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Ok(Huffman { counts, symbols })
    }

    fn decode(&self, br: &mut BitReader) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for len in 1..=15 {
            code |= br.bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                return Ok(self.symbols[index + (code - first) as usize]);
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("código Huffman inválido".into())
    }
}

fn fixed_tables() -> (Huffman, Huffman) {
    let mut lit = [0u8; 288];
    lit[..144].fill(8);
    lit[144..256].fill(9);
    lit[256..280].fill(7);
    lit[280..288].fill(8);
    let dist = [5u8; 32];
    (
        Huffman::from_lengths(&lit).unwrap(),
        Huffman::from_lengths(&dist).unwrap(),
    )
}

fn inflate_zlib(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 6 {
        return Err("zlib truncado".into());
    }
    let cmf = data[0];
    let flg = data[1];
    if cmf & 0x0f != 8 || ((cmf as u16) * 256 + flg as u16) % 31 != 0 {
        return Err("cabecera zlib inválida".into());
    }
    if flg & 0x20 != 0 {
        return Err("zlib con diccionario no soportado".into());
    }
    let payload = &data[2..data.len() - 4];
    let mut br = BitReader::new(payload);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let bfinal = br.bits(1)?;
        let btype = br.bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_byte_aligned()? as u16 | ((br.read_byte_aligned()? as u16) << 8);
                let nlen = br.read_byte_aligned()? as u16 | ((br.read_byte_aligned()? as u16) << 8);
                if len != !nlen {
                    return Err("bloque DEFLATE almacenado inválido".into());
                }
                for _ in 0..len {
                    out.push(br.read_byte_aligned()?);
                }
            }
            1 | 2 => {
                let (lit, dist) = if btype == 1 {
                    fixed_tables()
                } else {
                    let hlit = br.bits(5)? as usize + 257;
                    let hdist = br.bits(5)? as usize + 1;
                    let hclen = br.bits(4)? as usize + 4;
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for i in 0..hclen {
                        cl[ORDER[i]] = br.bits(3)? as u8;
                    }
                    if hlit > 286 || hdist > 30 {
                        return Err("tabla dinámica DEFLATE fuera de rango".into());
                    }
                    let clh = Huffman::from_lengths(&cl)?;
                    let mut lengths = Vec::with_capacity(hlit + hdist);
                    while lengths.len() < hlit + hdist {
                        let sym = clh.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths.last().ok_or("repetición DEFLATE sin anterior")?;
                                let n = br.bits(2)? as usize + 3;
                                for _ in 0..n {
                                    lengths.push(prev);
                                }
                            }
                            17 => {
                                let n = br.bits(3)? as usize + 3;
                                for _ in 0..n {
                                    lengths.push(0);
                                }
                            }
                            18 => {
                                let n = br.bits(7)? as usize + 11;
                                for _ in 0..n {
                                    lengths.push(0);
                                }
                            }
                            _ => return Err("símbolo de longitud DEFLATE inválido".into()),
                        }
                    }
                    if lengths.len() != hlit + hdist {
                        return Err("tabla dinámica DEFLATE con longitud incorrecta".into());
                    }
                    (
                        Huffman::from_lengths(&lengths[..hlit])?,
                        Huffman::from_lengths(&lengths[hlit..])?,
                    )
                };
                const LEN_BASE: [u16; 29] = [
                    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83,
                    99, 115, 131, 163, 195, 227, 258,
                ];
                const LEN_EXTRA: [u8; 29] = [
                    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5,
                    5, 5, 0,
                ];
                const DIST_BASE: [u16; 30] = [
                    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769,
                    1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
                ];
                const DIST_EXTRA: [u8; 30] = [
                    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11,
                    11, 12, 12, 13, 13,
                ];
                loop {
                    let sym = lit.decode(&mut br)?;
                    match sym {
                        0..=255 => out.push(sym as u8),
                        256 => break,
                        257..=285 => {
                            let li = (sym - 257) as usize;
                            let len = LEN_BASE[li] as usize + br.bits(LEN_EXTRA[li] as u32)? as usize;
                            let dsym = dist.decode(&mut br)? as usize;
                            if dsym >= 30 {
                                return Err("código de distancia DEFLATE inválido".into());
                            }
                            let dist = DIST_BASE[dsym] as usize + br.bits(DIST_EXTRA[dsym] as u32)? as usize;
                            if dist == 0 || dist > out.len() {
                                return Err("distancia DEFLATE fuera de rango".into());
                            }
                            for _ in 0..len {
                                let b = out[out.len() - dist];
                                out.push(b);
                            }
                        }
                        _ => return Err("símbolo literal DEFLATE inválido".into()),
                    }
                }
            }
            _ => return Err("tipo de bloque DEFLATE inválido".into()),
        }
        if bfinal != 0 {
            break;
        }
    }
    // Adler-32 al final del zlib.
    let expected = u32::from_be_bytes(data[data.len() - 4..].try_into().unwrap());
    let mut a = 1u32;
    let mut b = 0u32;
    for &x in &out {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    let got = (b << 16) | a;
    if got != expected {
        return Err("checksum Adler-32 de PNG incorrecto".into());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Escritor PNG mínimo (sin compresión DEFLATE) para vistas previas
// ---------------------------------------------------------------------------

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn png_chunk(out: &mut Vec<u8>, typ: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(typ);
    out.extend_from_slice(body);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Escribe una imagen RGB/RGBA como PNG válido sin compresión.
pub fn write_png(path: &str, w: usize, h: usize, rgb: &[u8]) -> Result<(), String> {
    if rgb.len() != w * h * 3 {
        return Err("búfer RGB de tamaño incorrecto".into());
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.push(8); // bits
    ihdr.push(2); // RGB
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    png_chunk(&mut out, b"IHDR", &ihdr);
    let mut raw = Vec::with_capacity((w * 3 + 1) * h);
    for y in 0..h {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
    }
    // zlib con bloques almacenados (sin compresión).
    let mut z = Vec::new();
    z.push(0x78);
    z.push(0x01);
    let mut pos = 0usize;
    while pos < raw.len() {
        let chunk = (raw.len() - pos).min(65535);
        let last = pos + chunk >= raw.len();
        z.push(if last { 1 } else { 0 });
        z.extend_from_slice(&(chunk as u16).to_le_bytes());
        z.extend_from_slice(&(!(chunk as u16)).to_le_bytes());
        z.extend_from_slice(&raw[pos..pos + chunk]);
        pos += chunk;
    }
    let mut a = 1u32;
    let mut b = 0u32;
    for &x in &raw {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&(((b << 16) | a) as u32).to_be_bytes());
    png_chunk(&mut out, b"IDAT", &z);
    png_chunk(&mut out, b"IEND", &[]);
    fs::write(path, out).map_err(|e| format!("no se pudo escribir '{}': {}", path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn png_roundtrip_and_resize() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let path = format!("/tmp/mapforge_png_test_{}.png", n);
        let rgb = vec![
            255, 0, 0, 0, 255, 0, 0, 0, 255,
            255, 255, 255, 10, 20, 30, 40, 50, 60,
        ];
        write_png(&path, 3, 2, &rgb).unwrap();
        let img = load_image(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!((img.w, img.h), (3, 2));
        assert_eq!(img.get(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.get(2, 1), [40, 50, 60, 255]);
        let small = resize(&img, 2, 1);
        assert_eq!((small.w, small.h), (2, 1));
        assert!(small.get(0, 0)[3] > 0);
    }

    #[test]
    fn ppm_y_bmp_basicos() {
        let ppm = b"P6\n2 1\n255\n\xff\x00\x00\x00\xff\x00";
        let img = decode_ppm(ppm).unwrap();
        assert_eq!(img.get(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.get(1, 0), [0, 255, 0, 255]);
        let p3 = b"P3\n1 1\n255\n10 20 30\n";
        let img3 = decode_ppm(p3).unwrap();
        assert_eq!(img3.get(0, 0), [10, 20, 30, 255]);
        // BMP 1×1 24 bits: cabecera 54 + fila rellena a 4 bytes.
        let mut bmp = vec![0u8; 54 + 4];
        bmp[0..2].copy_from_slice(b"BM");
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&1i32.to_le_bytes());
        bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        bmp[54..57].copy_from_slice(&[10, 20, 30]); // B,G,R
        let img = decode_bmp(&bmp).unwrap();
        assert_eq!(img.get(0, 0), [30, 20, 10, 255]);
    }
}
