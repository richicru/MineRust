//! Lectura de modelos 3D OBJ/STL y voxelización fiable (intersección
//! triángulo-caja por SAT) para convertirlos en construcciones de bloques.

use crate::blocks::{self, AIR};
use crate::volume::Volume;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

type V3 = [f32; 3];
#[inline]
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub struct Model {
    pub triangles: Vec<[[f32; 3]; 3]>,
    /// Bloque por triángulo tras resolver materiales.
    pub materials: Vec<u8>,
    pub material_names: HashMap<String, usize>,
}

fn parse_obj(path: &str, forced: Option<u8>, default_block: u8) -> Result<Model, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("no se pudo leer OBJ '{}': {}", path, e))?;
    let mut verts: Vec<V3> = Vec::new();
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    let mut mat_names: Vec<String> = Vec::new();
    let mut mtllibs: Vec<String> = Vec::new();
    let mut cur_mat = String::from("default");
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let Some(tag) = it.next() else { continue };
        match tag {
            "v" => {
                let x: f32 = it.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("OBJ línea {}: vértice inválido", ln + 1))?;
                let y: f32 = it.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("OBJ línea {}: vértice inválido", ln + 1))?;
                let z: f32 = it.next().and_then(|s| s.parse().ok()).ok_or_else(|| format!("OBJ línea {}: vértice inválido", ln + 1))?;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err(format!("OBJ línea {}: coordenada no finita", ln + 1));
                }
                verts.push([x, y, z]);
            }
            "f" => {
                let mut idxs = Vec::new();
                for tok in it {
                    let first = tok.split('/').next().unwrap_or("");
                    let v: isize = first
                        .parse()
                        .map_err(|_| format!("OBJ línea {}: índice de cara inválido '{}'", ln + 1, tok))?;
                    let resolved = if v < 0 {
                        verts.len() as isize + v
                    } else if v > 0 {
                        v - 1
                    } else {
                        -1
                    };
                    if resolved < 0 || resolved as usize >= verts.len() {
                        return Err(format!("OBJ línea {}: índice de vértice fuera de rango", ln + 1));
                    }
                    idxs.push(verts[resolved as usize]);
                }
                if idxs.len() < 3 {
                    return Err(format!("OBJ línea {}: cara con menos de 3 vértices", ln + 1));
                }
                for i in 1..idxs.len() - 1 {
                    tris.push([idxs[0], idxs[i], idxs[i + 1]]);
                    mat_names.push(cur_mat.clone());
                }
            }
            "usemtl" => {
                cur_mat = it.collect::<Vec<_>>().join(" ");
                if cur_mat.is_empty() {
                    cur_mat = "default".into();
                }
            }
            "mtllib" => {
                for f in it {
                    mtllibs.push(f.to_string());
                }
            }
            _ => {}
        }
    }
    if tris.is_empty() {
        return Err(format!("el OBJ '{}' no contiene caras", path));
    }
    // Leer archivos MTL relativos al OBJ.
    let parent = Path::new(path).parent().unwrap_or_else(|| Path::new("."));
    let mut kd: HashMap<String, [f32; 3]> = HashMap::new();
    for lib in &mtllibs {
        let p = parent.join(lib);
        if let Ok(txt) = fs::read_to_string(&p) {
            let mut name = String::new();
            for line in txt.lines() {
                let l = line.split('#').next().unwrap_or("").trim();
                let mut it = l.split_whitespace();
                match it.next() {
                    Some("newmtl") => name = it.collect::<Vec<_>>().join(" "),
                    Some("Kd") => {
                        let vals: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                        if vals.len() >= 3 {
                            kd.insert(name.clone(), [vals[0], vals[1], vals[2]]);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    let mut materials = Vec::with_capacity(tris.len());
    let mut distinct = HashMap::new();
    for name in &mat_names {
        let color = kd.get(name).copied();
        let block = blocks::resolve_material(name, color, forced, default_block);
        *distinct.entry(name.clone()).or_insert(0usize) += 1;
        materials.push(block);
    }
    Ok(Model {
        triangles: tris,
        materials,
        material_names: distinct,
    })
}

fn parse_stl(path: &str, forced: Option<u8>, default_block: u8) -> Result<Model, String> {
    let data = fs::read(path).map_err(|e| format!("no se pudo leer STL '{}': {}", path, e))?;
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    if data.len() >= 84 {
        let n = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
        if 84usize.checked_add(n.saturating_mul(50)) == Some(data.len()) && n > 0 {
            // STL binario.
            let mut off = 84usize;
            for _ in 0..n {
                let f = |k: usize| f32::from_le_bytes(data[off + k * 4..off + k * 4 + 4].try_into().unwrap());
                // 3 floats de normal + 9 de los tres vértices.
                let tri = [[f(3), f(4), f(5)], [f(6), f(7), f(8)], [f(9), f(10), f(11)]];
                if tri.iter().flatten().all(|v| v.is_finite()) {
                    tris.push(tri);
                }
                off += 50;
            }
            if tris.is_empty() {
                return Err("STL binario sin triángulos válidos".into());
            }
            let block = forced.unwrap_or(default_block);
            let mut names = HashMap::new();
            names.insert("stl".to_string(), tris.len());
            let materials = vec![block; tris.len()];
            return Ok(Model { triangles: tris, materials, material_names: names });
        }
    }
    // STL ASCII.
    let text = String::from_utf8_lossy(&data);
    let mut cur: Vec<V3> = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if let Some(tag) = it.next() {
            if tag.eq_ignore_ascii_case("vertex") {
                let x: f32 = it.next().and_then(|s| s.parse().ok()).ok_or("STL ASCII: vértice inválido")?;
                let y: f32 = it.next().and_then(|s| s.parse().ok()).ok_or("STL ASCII: vértice inválido")?;
                let z: f32 = it.next().and_then(|s| s.parse().ok()).ok_or("STL ASCII: vértice inválido")?;
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err("STL ASCII: coordenada no finita".into());
                }
                cur.push([x, y, z]);
                if cur.len() == 3 {
                    tris.push([cur[0], cur[1], cur[2]]);
                    cur.clear();
                }
            }
        }
    }
    if tris.is_empty() {
        return Err(format!("'{}' no es un STL binario ni ASCII válido", path));
    }
    let block = forced.unwrap_or(default_block);
    let mut names = HashMap::new();
    names.insert("stl".to_string(), tris.len());
    let materials = vec![block; tris.len()];
    Ok(Model { triangles: tris, materials, material_names: names })
}

pub fn load_model(
    path: &str,
    forced: Option<u8>,
    default_block: u8,
) -> Result<Model, String> {
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let bytes = fs::read(path).map_err(|e| format!("no se pudo leer '{}': {}", path, e))?;
    if bytes.len() >= 6 && &bytes[..6] == b"solid " && ext == "stl" {
        return parse_stl(path, forced, default_block);
    }
    match ext.as_str() {
        "obj" => parse_obj(path, forced, default_block),
        "stl" => parse_stl(path, forced, default_block),
        _ => {
            if bytes.starts_with(b"solid ") {
                parse_stl(path, forced, default_block)
            } else {
                parse_obj(path, forced, default_block)
            }
        }
    }
}

/// Intersección triángulo-caja centrada en el origen (SAT de 13 ejes).
fn tri_box_overlap(a: V3, b: V3, c: V3, half: V3) -> bool {
    let ab = sub(b, a);
    let bc = sub(c, b);
    let ca = sub(a, c);
    // 3 ejes de la caja.
    for axis in 0..3 {
        let mn = a[axis].min(b[axis]).min(c[axis]);
        let mx = a[axis].max(b[axis]).max(c[axis]);
        if mn > half[axis] || mx < -half[axis] {
            return false;
        }
    }
    // Normal del triángulo.
    let n = cross(ab, bc);
    let r = half[0] * n[0].abs() + half[1] * n[1].abs() + half[2] * n[2].abs();
    if dot(a, n).abs() > r {
        return false;
    }
    // 9 ejes cruz: arista del triángulo × eje de la caja.
    let edges = [ab, bc, ca];
    let axes = [
        [1.0f32, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    for e in &edges {
        for bx in &axes {
            let axis = cross(*e, *bx);
            let len2 = dot(axis, axis);
            if len2 < 1e-12 {
                continue;
            }
            let p0 = dot(a, axis);
            let p1 = dot(b, axis);
            let p2 = dot(c, axis);
            let mn = p0.min(p1).min(p2);
            let mx = p0.max(p1).max(p2);
            let r = half[0] * axis[0].abs()
                + half[1] * axis[1].abs()
                + half[2] * axis[2].abs();
            if mn > r || mx < -r {
                return false;
            }
        }
    }
    true
}

pub struct VoxelResult {
    pub volume: Volume,
    pub scale: f32,
    pub source_tris: usize,
    pub removed_voxels: usize,
    pub filled_voxels: usize,
}

/// Voxeliza el modelo en una rejilla de `size` bloques en su lado mayor
/// horizontal (limitado a `max_height` de alto), con opciones de relleno
/// macizo y limpieza de fragmentos.
pub fn voxelize_model(
    model: &Model,
    size: usize,
    max_height: usize,
    up_z: bool,
    solid: bool,
    fill_block: u8,
    clean: bool,
) -> Result<VoxelResult, String> {
    let size = size.clamp(4, 190);
    let max_height = max_height.clamp(4, 251);
    let transform = |p: V3| -> V3 {
        if up_z {
            [p[0], p[2], -p[1]]
        } else {
            p
        }
    };
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for tri in &model.triangles {
        for &v in tri {
            let p = transform(v);
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
    }
    let dx = (max[0] - min[0]).max(1e-5);
    let dy = (max[1] - min[1]).max(1e-5);
    let dz = (max[2] - min[2]).max(1e-5);
    let footprint = dx.max(dz);
    let mut scale = size as f32 / footprint;
    if dy * scale > max_height as f32 {
        scale = max_height as f32 / dy;
    }
    let nx = ((dx * scale).ceil() as usize).clamp(1, 192);
    let ny = ((dy * scale).ceil() as usize).clamp(1, 251);
    let nz = ((dz * scale).ceil() as usize).clamp(1, 192);
    if nx > 192 || nz > 192 || ny > 251 {
        return Err(format!(
            "el modelo voxelizado mide {}×{}×{} y no cabe en 192×251×192; reduce --size",
            nx, ny, nz
        ));
    }
    let cx = (min[0] + max[0]) * 0.5;
    let cz = (min[2] + max[2]) * 0.5;
    let to_grid = |orig: V3| -> V3 {
        let p = transform(orig);
        [
            (p[0] - cx) * scale + nx as f32 * 0.5,
            (p[1] - min[1]) * scale,
            (p[2] - cz) * scale + nz as f32 * 0.5,
        ]
    };
    let mut vol = Volume::new(nx, ny, nz);
    let half = [0.5 + 0.02, 0.5 + 0.02, 0.5 + 0.02];
    let mut tested_cells = 0u64;
    for (ti, tri) in model.triangles.iter().enumerate() {
        let a = to_grid(tri[0]);
        let b = to_grid(tri[1]);
        let c = to_grid(tri[2]);
        let mn = [
            a[0].min(b[0]).min(c[0]),
            a[1].min(b[1]).min(c[1]),
            a[2].min(b[2]).min(c[2]),
        ];
        let mx = [
            a[0].max(b[0]).max(c[0]),
            a[1].max(b[1]).max(c[1]),
            a[2].max(b[2]).max(c[2]),
        ];
        let i0 = (mn[0].floor() as i32).clamp(0, nx as i32 - 1);
        let i1 = (mx[0].floor() as i32).clamp(0, nx as i32 - 1);
        let j0 = (mn[1].floor() as i32).clamp(0, ny as i32 - 1);
        let j1 = (mx[1].floor() as i32).clamp(0, ny as i32 - 1);
        let k0 = (mn[2].floor() as i32).clamp(0, nz as i32 - 1);
        let k1 = (mx[2].floor() as i32).clamp(0, nz as i32 - 1);
        let block = model.materials.get(ti).copied().unwrap_or(blocks::STONE_BRICK);
        for y in j0..=j1 {
            for z in k0..=k1 {
                for x in i0..=i1 {
                    if vol.get(x as usize, y as usize, z as usize) != AIR {
                        continue;
                    }
                    tested_cells += 1;
                    let center = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                    let ta = sub(a, center);
                    let tb = sub(b, center);
                    let tc = sub(c, center);
                    if tri_box_overlap(ta, tb, tc, half) {
                        vol.set(x as usize, y as usize, z as usize, block);
                    }
                }
            }
        }
    }
    let shell_count = vol.non_air();
    if shell_count == 0 {
        return Err("la voxelización no produjo bloques (modelo demasiado pequeño o degenerado)".into());
    }
    let mut filled = 0usize;
    if solid {
        filled = vol.fill_interior(fill_block);
    }
    let mut removed = 0usize;
    if clean {
        removed = vol.remove_small_components(4);
    }
    let _ = tested_cells;
    let (vol, _) = vol.trimmed();
    Ok(VoxelResult {
        volume: vol,
        scale,
        source_tris: model.triangles.len(),
        removed_voxels: removed,
        filled_voxels: filled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_model() -> Model {
        let p = [
            [0.0f32, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0],
            [0.0, 0.0, 2.0], [2.0, 0.0, 2.0], [2.0, 2.0, 2.0], [0.0, 2.0, 2.0],
        ];
        let quads = [
            [0, 1, 2, 3], [4, 7, 6, 5], [0, 4, 5, 1],
            [3, 2, 6, 7], [0, 3, 7, 4], [1, 5, 6, 2],
        ];
        let mut tris = Vec::new();
        for q in quads {
            tris.push([p[q[0]], p[q[1]], p[q[2]]]);
            tris.push([p[q[0]], p[q[2]], p[q[3]]]);
        }
        let n = tris.len();
        Model { triangles: tris, materials: vec![blocks::SANDSTONE; n], material_names: HashMap::new() }
    }

    #[test]
    fn voxeliza_cubo_hueco_y_macizo() {
        let m = cube_model();
        let shell = voxelize_model(&m, 16, 40, false, false, blocks::STONE, true).unwrap();
        assert_eq!((shell.volume.sx, shell.volume.sy, shell.volume.sz), (16, 16, 16));
        assert_eq!(shell.volume.get(8, 8, 8), blocks::AIR, "cubo hueco por defecto");
        let solid = voxelize_model(&m, 16, 40, false, true, blocks::STONE, true).unwrap();
        assert_eq!(solid.volume.get(8, 8, 8), blocks::STONE, "relleno interior");
        assert!(solid.filled_voxels > 100);
        assert_eq!(solid.volume.get(0, 0, 0), blocks::SANDSTONE);
        assert_eq!(solid.volume.non_air(), 16 * 16 * 16);
    }
}
