//! Mallado de chunks: recorre los voxels de un chunk y genera quads para las
//! caras expuestas (culling), con UVs del atlas de texturas y sombreado por
//! dirección horneado en el color del vértice. Devuelve una o varias `Mesh`
//! (parte la malla si supera el límite de vértices por draw-call).

use macroquad::color::Color;
use macroquad::math::{vec2, vec3, Vec3};
use macroquad::models::{Mesh, Vertex};
use macroquad::texture::Texture2D;

use crate::blocks::*;
use crate::textures::tile_uv;
use crate::world::{World, CHUNK_SIZE, WORLD_HEIGHT};

/// Máximo de vértices por malla (se parte al superarlo). Elegido por debajo
/// del capacity de draw-call y seguro para índices u16.
const MAX_VERTS_PER_MESH: usize = 50_000;

/// Direcciones de las 6 caras: (normal, sombra u8).
/// Orden: +X, -X, +Y, -Y, +Z, -Z.
const DIR_NORMALS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];
const DIR_SHADE: [u8; 6] = [150, 150, 255, 128, 200, 200];

/// Esquinas de cada cara como offsets (dx,dy,dz) en {0,1} y selección de UV
/// (fu, fv) en {0,1} donde 0 -> (u0,v0) y 1 -> (u1,v1). En las caras laterales,
/// fv=0 (v0, arriba de la textura) corresponde a Y alta (_arriba del bloque_).
const DIR_CORNERS: [[(u8, u8, u8, f32, f32); 4]; 6] = [
    // +X
    [
        (1, 0, 0, 0.0, 1.0),
        (1, 1, 0, 0.0, 0.0),
        (1, 1, 1, 1.0, 0.0),
        (1, 0, 1, 1.0, 1.0),
    ],
    // -X
    [
        (0, 0, 1, 0.0, 1.0),
        (0, 1, 1, 0.0, 0.0),
        (0, 1, 0, 1.0, 0.0),
        (0, 0, 0, 1.0, 1.0),
    ],
    // +Y (top)
    [
        (0, 1, 0, 0.0, 0.0),
        (1, 1, 0, 1.0, 0.0),
        (1, 1, 1, 1.0, 1.0),
        (0, 1, 1, 0.0, 1.0),
    ],
    // -Y (bottom)
    [
        (0, 0, 0, 0.0, 0.0),
        (1, 0, 0, 1.0, 0.0),
        (1, 0, 1, 1.0, 1.0),
        (0, 0, 1, 0.0, 1.0),
    ],
    // +Z
    [
        (0, 0, 1, 0.0, 1.0),
        (1, 0, 1, 1.0, 1.0),
        (1, 1, 1, 1.0, 0.0),
        (0, 1, 1, 0.0, 0.0),
    ],
    // -Z
    [
        (1, 0, 0, 0.0, 1.0),
        (0, 0, 0, 1.0, 1.0),
        (0, 1, 0, 1.0, 0.0),
        (1, 1, 0, 0.0, 0.0),
    ],
];

#[inline]
fn shade_color(shade: u8) -> Color {
    let s = shade as f32 / 255.0;
    Color::new(s, s, s, 1.0)
}

/// Factor de brillo por nivel de luz (0..15) (Fase 8; curva propia que
/// aproxima la de Minecraft: 8% de ambiente + lineal hasta el 100% con
/// luz 15). Se multiplica por el sombreado de dirección.
#[inline]
pub fn light_factor(level: u8) -> f32 {
    0.08 + 0.92 * (level as f32 / 15.0)
}

/// Color de vértice de una cara: sombreado por dirección × brillo por luz.
#[inline]
fn face_color(shade: u8, light: u8) -> Color {
    let s = shade as f32 / 255.0 * light_factor(light);
    Color::new(s, s, s, 1.0)
}

/// Oclusión de esquina para el AO horneado (0 = abierta, 3 = rincón
/// cerrado): los dos bloques laterales y el diagonal de la capa de aire
/// frente a la cara. Si ambos laterales están ocupados, el diagonal ya no
/// importa (siempre 3).
#[inline]
pub fn ao_occlusion(side1: bool, side2: bool, corner: bool) -> u8 {
    if side1 && side2 {
        3
    } else {
        side1 as u8 + side2 as u8 + corner as u8
    }
}

/// Factor multiplicativo de color para cada nivel de oclusión AO. Horneado
/// en el color del vértice al mallar: 0 coste por frame.
#[inline]
pub fn ao_factor(occ: u8) -> f32 {
    match occ {
        0 => 1.0,
        1 => 0.86,
        2 => 0.75,
        _ => 0.62,
    }
}

/// AO de una esquina de la cara `d` del bloque en (gx, gy, gz). Mira los
/// bloques opacos en la celda de aire delante de la cara y sus dos
/// tangentes hacia la esquina. `(dx, dy, dz)` son los offsets 0/1 de la
/// esquina dentro del bloque (como `DIR_CORNERS`).
#[inline]
fn vertex_ao(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    nx: i32,
    ny: i32,
    nz: i32,
    dx: i32,
    dy: i32,
    dz: i32,
) -> f32 {
    let bx = gx + nx;
    let by = gy + ny;
    let bz = gz + nz;
    let sx = if nx == 0 { dx * 2 - 1 } else { 0 };
    let sy = if ny == 0 { dy * 2 - 1 } else { 0 };
    let sz = if nz == 0 { dz * 2 - 1 } else { 0 };
    // Dos ejes tangentes (los no nulos de la dirección hacia la esquina).
    let mut axes: [(i32, i32, i32); 2] = [(0, 0, 0); 2];
    let mut k = 0usize;
    if sx != 0 {
        axes[k] = (sx, 0, 0);
        k += 1;
    }
    if sy != 0 {
        axes[k] = (0, sy, 0);
        k += 1;
    }
    if sz != 0 {
        axes[k] = (0, 0, sz);
        k += 1;
    }
    if k < 2 {
        return 1.0;
    }
    let a = axes[0];
    let b = axes[1];
    let side1 = crate::blocks::is_opaque(world.get(bx + a.0, by + a.1, bz + a.2));
    let side2 = crate::blocks::is_opaque(world.get(bx + b.0, by + b.1, bz + b.2));
    let corner = crate::blocks::is_opaque(world.get(
        bx + a.0 + b.0,
        by + a.1 + b.1,
        bz + a.2 + b.2,
    ));
    ao_factor(ao_occlusion(side1, side2, corner))
}

/// Peso de viento (0..1) para el vertex shader del preset Ultra: hojas y
/// plantas se mecen; el resto de bloques queda estático (0). El peso se
/// guarda en `Vertex.normal.x` (campo que macroquad no usa) y `world_gpu`
/// lo empaqueta como atributo `wind`. La base de la planta pesa 0 y la
/// punta el valor completo (ver `cross_geometry` y el cubo genérico).
pub fn wind_factor(block: u8) -> f32 {
    if block == OAK_LEAVES {
        0.36
    } else if block == TALL_GRASS {
        1.0
    } else if is_flower(block) {
        0.72
    } else if is_wheat_crop(block) {
        0.82
    } else if block == MUSHROOM_BROWN || block == MUSHROOM_RED {
        0.28
    } else if block == MELON_STEM || block == PUMPKIN_STEM {
        0.62
    } else if block == SUGAR_CANE {
        0.80
    } else {
        0.0
    }
}

/// ¿Se dibuja la cara del bloque `block` hacia un vecino `neighbor`?
#[inline]
fn face_visible(block: u8, neighbor: u8) -> bool {
    if is_fluid(block) {
        // Fase 11 (flujos): las caras de un fluido solo se dibujan hacia
        // aire o hacia bloques no opacos que NO sean fluido: agua-agua y
        // lava-lava quedan ocultas (cualquier nivel), la frontera
        // agua-lava también (la mezcla la resolverá), y hacia un sólido
        // opaco la cara la dibuja él (evitar z-fighting coplanar).
        is_air(neighbor) || (!is_opaque(neighbor) && !is_fluid(neighbor))
    } else {
        is_air(neighbor) || (!is_opaque(neighbor) && neighbor != block)
    }
}

/// Mallado de un chunk. Devuelve las `Mesh` (posiblemente varias si es grande).
/// `internal_sky` es la luz de cielo interna actual (Fase 8; wiki Light):
/// el brillo de cada cara se hornea en el color del vértice combinando el
/// sombreado por dirección con el nivel de luz final de la celda que mira
/// la cara.
pub fn mesh_chunk(world: &World, chunk_index: usize, atlas: &Texture2D, internal_sky: u8) -> Vec<Mesh> {
    let (cx, cz) = world.chunk_coords(chunk_index);
    let base_x = cx * CHUNK_SIZE as i32;
    let base_z = cz * CHUNK_SIZE as i32;

    let mut result: Vec<Mesh> = Vec::new();
    let mut cur_verts: Vec<Vertex> = Vec::with_capacity(4096);
    let mut cur_indices: Vec<u16> = Vec::with_capacity(6144);
    // Fase 12: mapa de potencia del cable (perezoso: solo se calcula si
    // el chunk contiene cable).
    let mut wire_power: Option<std::collections::BTreeMap<crate::redstone::Pos, u8>> = None;
    // Fase 12B: geometría de raíles (color de vértice SIN textura del
    // atlas: se emite en mallas propias con `texture: None`).
    let mut rail_verts: Vec<Vertex> = Vec::with_capacity(1024);
    let mut rail_indices: Vec<u16> = Vec::with_capacity(1536);

    for ly in 0..WORLD_HEIGHT {
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let gx = base_x + lx as i32;
                let gy = ly as i32;
                let gz = base_z + lz as i32;
                let block = world.get(gx, gy, gz);
                if block == AIR {
                    continue;
                }
                if is_fluid(block) {
                    // Fase 11: los fluidos se mallan por separado
                    // (`mesh_fluids`) para dibujarlos TODOS después de la
                    // geometría opaca (orden de transparencia correcto).
                    continue;
                }
                // 17-dic-2026 (pedido del usuario): puerta de madera con
                // panel FINO (cerrada y abierta girada 90°, nunca invisible)
                // y antorchas como palo fino con llama (no como bloque).
                if is_door(block) {
                    let variant = world.variant_at(gx, gy, gz);
                    door_geometry(
                        world, gx, gy, gz, block, variant,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == TORCH || is_rs_torch(block) {
                    torch_geometry(
                        world, gx, gy, gz, block,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_wire(block) {
                    // El mapa de potencia se calcula Perezosamente una
                    // sola vez por chunk (solo si hay cable).
                    let pw = wire_power
                        .get_or_insert_with(|| crate::redstone::wire_power_map(world));
                    let power = pw.get(&(gx, gy, gz)).copied().unwrap_or(0);
                    let arms = crate::redstone::wire_mesh_arms(world, (gx, gy, gz));
                    wire_arms_geometry(
                        world, gx, gy, gz, power, arms,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_plate(block) {
                    plate_slab_geometry(
                        world, gx, gy, gz, block,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_button(block) {
                    button_box_geometry(
                        world, gx, gy, gz, block,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_lever(block) {
                    lever_box_geometry(
                        world, gx, gy, gz, block,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_stair(block) {
                    // Fase 16E (wiki Stairs_2011): geometría de
                    // escalera (media celda + cuarto superior); la
                    // orientación vive en World.variants.
                    let variant = world.variant_at(gx, gy, gz);
                    stair_geometry(
                        world, gx, gy, gz, block, variant,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_slab_single(block) {
                    // Fase 16E (wiki Slab_2011): losa simple (media
                    // celda); la mitad vive en World.variants. Las
                    // LOSAS DOBLES no llegan aquí: son cubos completos
                    // y las mallaa el pase genérico.
                    let variant = world.variant_at(gx, gy, gz);
                    slab_geometry(
                        world, gx, gy, gz, block, variant,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_rail(block) {
                    // Fase 12B: los raíles se mallan con geometría
                    // procedural de color de vértice (brazos + traviesas
                    // + pendientes + placa del detector); los tiles 46..48
                    // del atlas solo se usan en el drop y el hotbar.
                    rail_geometry(
                        world, gx, gy, gz, block,
                        &mut rail_verts, &mut rail_indices, internal_sky,
                    );
                    if rail_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_plain_mesh(&mut rail_verts, &mut rail_indices));
                    }
                    continue;
                }
                if is_fire(block) {
                    // Fase 13A (wiki Fire): el fuego se dibuja como una
                    // CRUZ X de dos planos diagonales dobles (no como un
                    // cubo): el tile animado se actualiza in-place en el
                    // atlas (textures::update_fire_tile), así que la
                    // malla del chunk no necesita reconstruirse.
                    cross_geometry(
                        world, gx, gy, gz, tile::FIRE,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_nether_wart(block) {
                    // Fase 13D (wiki Nether Wart): la planta se dibuja
                    // como una CRUZ de dos planos diagonales (mismo
                    // mecanismo que el fuego) con su propio tile. Las
                    // etapas de crecimiento solo afectan a la cosecha
                    // (simplificación: un solo tile para las 4 etapas).
                    cross_geometry(
                        world, gx, gy, gz, tile::NETHER_WART,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == BREWING_STAND {
                    // Fase 15B (wiki Brewing Stand): "transparent=Yes"
                    // — el modelo vanilla (losa + 3 brazos) se
                    // aproxima con una CRUZ X de dos planos con el
                    // tile propio (fondo transparente, alpha cutout),
                    // mismo mecanismo que el fuego y el Moco del
                    // Nether. Colisión: cubo completo (def solid).
                    cross_geometry(
                        world, gx, gy, gz, tile::BREWING_STAND,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == MUSHROOM_BROWN
                    || block == MUSHROOM_RED
                    || block == MELON_STEM
                    // Fase 19 (ROADMAP 19 §3.4): el tallo de calabaza
                    // se dibuja igual que el de melón (CRUZ X, tile
                    // reutilizado — simplificación documentada).
                    || block == PUMPKIN_STEM
                    // Fase 18A (wiki Grass_Block_2011/Wheat_2011): la
                    // hierva alta y las 8 etapas del cultivo de trigo se
                    // dibujan como CRUZ X con su tile propio (cada etapa
                    // del trigo tiene tile distinto — la etapa viaja en
                    // el ID del bloque, face_tile lo resuelve vía el
                    // BlockDef de cada etapa).
                    || block == TALL_GRASS
                    // Fase 19 (wiki Flower_2011): rosa y diente de
                    // León — CRUZ X con su tile propio (mismo mecanismo).
                    || is_flower(block)
                    || is_wheat_crop(block)
                {
                    // Fase 16C (wiki Mushroom/Melon 2011): las setas
                    // ("plants that can grow in dark caves") y el tallo
                    // de melón se dibujan como CRUZ X con su propio
                    // tile (mismo mecanismo que el fuego, el Moco y la
                    // mesa de brewing). Las etapas del tallo (joven/
                    // maduro) comparten tile — simplificación
                    // documentada, igual que las etapas del Moco.
                    cross_geometry(
                        world, gx, gy, gz, face_tile(block, FaceType::Side),
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == NETHER_BRICK_FENCE {
                    // Fase 13D (wiki Nether Fortress): la valla se
                    // mallsea con poste procedural + brazos (ver
                    // fence_post_geometry). No colisiona (simplificación
                    // documentada en blocks.rs).
                    fence_post_geometry(
                        world, gx, gy, gz,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == FENCE {
                    // Fase 20 (wiki Fence_2011): poste procedural +
                    // brazos hacia CUALQUIER vecino no-aire («connects
                    // to any block placed next to it», 1.9pre+).
                    // Geometría hermana de fence_post_geometry pero con
                    // tile de madera y conexión universal.
                    wood_fence_geometry(
                        world, gx, gy, gz,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == GLASS_PANE {
                    // Fase 20 (wiki Glass_Pane_2011): losas finas (1/16)
                    // según conexiones — «connect to adjacent panes»;
                    // aislado = cruce ┼, un eje = plano, dos ejes =
                    // ┌/┬ (ROADMAP 20 §3.4).
                    pane_geometry(
                        world, gx, gy, gz,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == LADDER {
                    // Fase 21A (wiki Ladder_2011; ROADMAP 21A §3.4): caja
                    // FINA (espesor 1/8) pegada a la cara del soporte —
                    // la variante 0..3 es la dirección HACIA el soporte.
                    let variant = world.variant_at(gx, gy, gz);
                    ladder_geometry(
                        world, gx, gy, gz, variant,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == TRAPDOOR {
                    // Fase 21B (wiki Trapdoor_2011; ROADMAP 21B §3.5):
                    // caja FINA (3/16) según cara del soporte + estado
                    // abierto/cerrado + bisagra (variante).
                    let variant = world.variant_at(gx, gy, gz);
                    trapdoor_geometry(
                        world, gx, gy, gz, variant,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == FENCE_GATE {
                    // Fase 21B (wiki Fence_Gate_2011; ROADMAP 21B §3.5):
                    // postes + travesaños según eje/open/vaivén
                    // (variante).
                    let variant = world.variant_at(gx, gy, gz);
                    fence_gate_geometry(
                        world, gx, gy, gz, variant,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if block == SNOW_LAYER {
                    // Fase 16F (wiki Snow_2011 rev 202175): la capa de
                    // nieve es una caja FINA (0.125 de alto) — geometría
                    // propia de 5 quads SIN culling (ROADMAP 16F §3.9).
                    snow_layer_geometry(
                        world, gx, gy, gz, block,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }
                if is_pumpkin_family(block) {
                    // Fase 19 (ROADMAP 19 §3.7; wiki Pumpkin_2011:
                    // «When placed, pumpkins automatically face the
                    // player»): cubo completo con la cara tallada en el
                    // lado de la variante (misma codificación que
                    // escaleras).
                    let variant = world.variant_at(gx, gy, gz);
                    pumpkin_geometry(
                        world, gx, gy, gz, block, variant,
                        &mut cur_verts, &mut cur_indices, internal_sky,
                    );
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                    continue;
                }

                for d in 0..6 {
                    let (nx, ny, nz) = DIR_NORMALS[d];
                    let neighbor = world.get(gx + nx, gy + ny, gz + nz);
                    if !face_visible(block, neighbor) {
                        continue;
                    }

                    // Tipo de cara y tile correspondiente.
                    let face = if ny > 0 {
                        FaceType::Top
                    } else if ny < 0 {
                        FaceType::Bottom
                    } else {
                        FaceType::Side
                    };
                    let tile = face_tile(block, face);
                    let (u0, v0, u1, v1) = tile_uv(tile);
                    // Fase 8: la cara se ilumina con la luz FINAL de la celda
                    // que mira (wiki Light: max(luz de cielo interna, luz de
                    // bloque)); fuera del mundo se trata como cielo abierto.
                    let light = world.light_at(gx + nx, gy + ny, gz + nz, internal_sky);
                    let color = face_color(DIR_SHADE[d], light);

                    let base_idx = cur_verts.len() as u16;
                    let wind = wind_factor(block);
                    for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
                        let pos = vec3(
                            (gx + dx as i32) as f32,
                            (gy + dy as i32) as f32,
                            (gz + dz as i32) as f32,
                        );
                        let u = if fu == 0.0 { u0 } else { u1 };
                        let v = if fv == 0.0 { v0 } else { v1 };
                        // AO voxel horneado en el color del vértice (coste 0
                        // en tiempo de render): esquinas junto a paredes/techos
                        // se oscurecen de forma suave.
                        let ao = vertex_ao(
                            world,
                            gx,
                            gy,
                            gz,
                            nx,
                            ny,
                            nz,
                            dx as i32,
                            dy as i32,
                            dz as i32,
                        );
                        let col = Color::new(color.r * ao, color.g * ao, color.b * ao, color.a);
                        let mut vert = Vertex::new2(pos, vec2(u, v), col);
                        if wind > 0.0 {
                            // Hojas/caña: la cara superior pesa más que la base.
                            vert.normal.x = wind * (0.22 + 0.78 * dy as f32);
                        }
                        cur_verts.push(vert);
                    }
                    cur_indices.extend_from_slice(&[
                        base_idx,
                        base_idx + 1,
                        base_idx + 2,
                        base_idx,
                        base_idx + 2,
                        base_idx + 3,
                    ]);

                    // Partir la malla si crece demasiado.
                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
                    }
                }
            }
        }
    }

    if !cur_verts.is_empty() {
        result.push(finish_mesh(&mut cur_verts, &mut cur_indices, atlas));
    }
    // Fase 12B: volcar la geometría de raíles (malla propia SIN textura).
    if !rail_verts.is_empty() {
        result.push(finish_plain_mesh(&mut rail_verts, &mut rail_indices));
    }
    if result.is_empty() {
        // Chunk vacío: malla vacía válida (sin vértices).
        result.push(Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            texture: Some(atlas.weak_clone()),
        });
    }
    result
}

fn finish_mesh(verts: &mut Vec<Vertex>, indices: &mut Vec<u16>, atlas: &Texture2D) -> Mesh {
    Mesh {
        vertices: std::mem::take(verts),
        indices: std::mem::take(indices),
        texture: Some(atlas.weak_clone()),
    }
}

/// Malla SIN textura del atlas (Fase 12B): la geometría de los raíles
/// lleva el color horneado en los vértices (mismo enfoque que los
/// modelos de mobs/vagonetas de main.rs).
fn finish_plain_mesh(verts: &mut Vec<Vertex>, indices: &mut Vec<u16>) -> Mesh {
    Mesh {
        vertices: std::mem::take(verts),
        indices: std::mem::take(indices),
        texture: None,
    }
}

// ---------------------------------------------------------------------------
// Fase 12: geometría de los componentes de redstone.
// ---------------------------------------------------------------------------

/// Emite una caja pequeña alineada a los ejes (semiejes por eje) con un
/// solo tile y sombreado por dirección escalado por `light_mult`. La usan
/// el botón y la palanca (cajas que sobresalen de la pared de soporte).
/// Mismo winding que [`mini_cube`] (probado en el pipeline).
fn push_box(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    center: Vec3,
    half: (f32, f32, f32),
    tile: usize,
    light_mult: f32,
) {
    let (u0, v0, u1, v1) = tile_uv(tile);
    for d in 0..6 {
        let s = DIR_SHADE[d] as f32 / 255.0 * light_mult;
        let color = Color::new(s, s, s, 1.0);
        let base_idx = verts.len() as u16;
        for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
            let pos = vec3(
                center.x + (dx as f32 - 0.5) * 2.0 * half.0,
                center.y + (dy as f32 - 0.5) * 2.0 * half.1,
                center.z + (dz as f32 - 0.5) * 2.0 * half.2,
            );
            let u = if fu == 0.0 { u0 } else { u1 };
            let v = if fv == 0.0 { v0 } else { v1 };
            verts.push(Vertex::new2(pos, vec2(u, v), color));
        }
        indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    }
}

/// Geometría del cable en (gx,gy,gz): BRAZOS planos sobre la cara
/// superior de la celda (y + 1/16) hacia cada vecino conectado + cuadro
/// central si está aislado. Teñido por potencia con el color del vértice
/// (wiki Redstone Wire: "Unpowered wire will appear dark red, and
/// powered wire will appear in shades bright red"). Winding doble: el
/// cable delgado debe verse desde ambos lados.
fn wire_arms_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    power: u8,
    arms: [bool; 4],
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let tile = if power > 0 { tile::WIRE_ON } else { tile::WIRE_OFF };
    let (u0, v0, u1, v1) = tile_uv(tile);
    let light = world.light_at(gx, gy + 1, gz, internal_sky);
    // Brillo: el cable sin alimentar es oscuro; el alimentado se
    // enciende con el nivel (gradiente 1..15).
    let t = power as f32 / 15.0;
    let bright = if power == 0 { 1.0 } else { 0.55 + 0.45 * t };
    let s = light_factor(light) * bright; // sombra de cara superior = 255.
    let color = Color::new(s, s, s, 1.0);
    let y = gy as f32 + 0.0625;
    let a = 0.1875; // semiancho del brazo (6/16 de celda).
    let gx_f = gx as f32;
    let gz_f = gz as f32;
    // Cuadros (relativos a la celda): (x0, z0, x1, z1).
    let mut quads: [(f32, f32, f32, f32); 5] = [(0.0, 0.0, 0.0, 0.0); 5];
    let mut nq = 0usize;
    if arms[0] {
        quads[nq] = (0.5, 0.5 - a, 1.0, 0.5 + a); // +X
        nq += 1;
    }
    if arms[1] {
        quads[nq] = (0.0, 0.5 - a, 0.5, 0.5 + a); // −X
        nq += 1;
    }
    if arms[2] {
        quads[nq] = (0.5 - a, 0.5, 0.5 + a, 1.0); // +Z
        nq += 1;
    }
    if arms[3] {
        quads[nq] = (0.5 - a, 0.0, 0.5 + a, 0.5); // −Z
        nq += 1;
    }
    if nq == 0 {
        // Cable aislado: cuadro central.
        quads[0] = (0.5 - a, 0.5 - a, 0.5 + a, 0.5 + a);
        nq = 1;
    }
    for &(rx0, rz0, rx1, rz1) in &quads[..nq] {
        let x0 = gx_f + rx0;
        let z0 = gz_f + rz0;
        let x1 = gx_f + rx1;
        let z1 = gz_f + rz1;
        // Esquinas en el mismo orden que la cara superior (visibles
        // desde +Y); las UV se mapean contínuamente por la celda.
        let corners = [
            vec3(x0, y, z0),
            vec3(x1, y, z0),
            vec3(x1, y, z1),
            vec3(x0, y, z1),
        ];
        let base_idx = verts.len() as u16;
        for c in corners.iter() {
            let u = u0 + (c.x - gx_f) * (u1 - u0);
            let v = v0 + (c.z - gz_f) * (v1 - v0);
            verts.push(Vertex::new2(*c, vec2(u, v), color));
        }
        // Winding doble (visible desde arriba Y desde abajo).
        indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
            base_idx,
            base_idx + 2,
            base_idx + 1,
            base_idx,
            base_idx + 3,
            base_idx + 2,
        ]);
    }
}

/// Geometría de una placa de presión: losa baja (alto 1/8) sobre la
/// celda: cara superior a y+0.125 y cuatro tiras laterales. Las UV de
/// las caras laterales se comprimen verticalmente (detalle mínimo).
fn plate_slab_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let h = 0.125;
    let top_tile = face_tile(block, FaceType::Top);
    let side_tile = face_tile(block, FaceType::Side);
    // Cara superior (d=2) a y+h; caras laterales (0,1,4,5) de y..y+h.
    for d in [2usize, 0, 1, 4, 5] {
        let tile = if d == 2 { top_tile } else { side_tile };
        let (u0, v0, u1, v1) = tile_uv(tile);
        let (nx, ny, nz) = DIR_NORMALS[d];
        let light = world.light_at(gx + nx, gy + ny, gz + nz, internal_sky);
        let color = face_color(DIR_SHADE[d], light);
        let base_idx = verts.len() as u16;
        for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
            // Las caras laterales escalan dy a la altura de la losa; la
            // superior se eleva a h.
            let py = if d == 2 {
                gy as f32 + h
            } else {
                gy as f32 + dy as f32 * h
            };
            let pos = vec3(
                (gx + dx as i32) as f32,
                py,
                (gz + dz as i32) as f32,
            );
            let u = if fu == 0.0 { u0 } else { u1 };
            let v = if fv == 0.0 { v0 } else { v1 };
            verts.push(Vertex::new2(pos, vec2(u, v), color));
        }
        indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    }
}

/// Geometría de una CAPA DE NIEVE (Fase 16F; wiki Snow_2011 rev
/// 202175): caja FINA de 0.125 de alto — 5 quads (superior + 4
/// laterales) SIN culling (la capa es fina y siempre se ve desde
/// arriba; mismo trato que las placas de presión). El tile sale de
/// la tabla BLOCKS (top/side = tile 80). ROADMAP 16F §3.9.
fn snow_layer_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let h = 0.125f32;
    let top_tile = face_tile(block, FaceType::Top);
    let side_tile = face_tile(block, FaceType::Side);
    // 5 caras: superior (d=2) a y+h; laterales (0,1,4,5) de y..y+h
    // (el dy de cada esquina escala a la altura de la capa).
    for d in [2usize, 0, 1, 4, 5] {
        let tile = if d == 2 { top_tile } else { side_tile };
        let (nx, ny, nz) = DIR_NORMALS[d];
        let light = world.light_at(gx + nx, gy + ny, gz + nz, internal_sky);
        let mut q: [(Vec3, f32, f32); 4] = [(Vec3::ZERO, 0.0, 0.0); 4];
        for (k, &(dx, dy, dz, fu, fv)) in DIR_CORNERS[d].iter().enumerate() {
            let py = if d == 2 {
                gy as f32 + h
            } else {
                gy as f32 + dy as f32 * h
            };
            q[k] = (
                vec3((gx + dx as i32) as f32, py, (gz + dz as i32) as f32),
                fu,
                fv,
            );
        }
        push_tq(verts, indices, q, tile, DIR_SHADE[d], light);
    }
}

// ------------------------------------------------------------------
// Fase 16E (wiki Stairs_2011 rev 202173 / Slab_2011 rev 207870;
// ROADMAP 16E §4): geometría NO cúbica de escaleras y losas simples.
// La variante (orientación de escalera / mitad de losa) vive en
// `World.variants`. Las LOSAS DOBLES no necesitan función propia: son
// cubos completos y las mallaa el pase genérico.
// ------------------------------------------------------------------

/// Emite un quad texturizado arbitrario: 4 esquinas (posición +
/// selección UV fu/fv) con la luz/sombra de una cara. El orden de las
/// esquinas replica el de [`DIR_CORNERS`] de la cara correspondiente
/// (bobinado consistente con el pase genérico).
fn push_tq(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    q: [(Vec3, f32, f32); 4],
    tile: usize,
    shade: u8,
    light: u8,
) {
    let (u0, v0, u1, v1) = tile_uv(tile);
    let color = face_color(shade, light);
    let base = verts.len() as u16;
    for &(p, fu, fv) in &q {
        let u = if fu == 0.0 { u0 } else { u1 };
        let v = if fv == 0.0 { v0 } else { v1 };
        verts.push(Vertex::new2(p, vec2(u, v), color));
    }
    indices.extend_from_slice(&[
        base,
        base + 1,
        base + 2,
        base,
        base + 2,
        base + 3,
    ]);
}

/// Geometría de una LOSA SIMPLE (media celda): `variant` 0 = mitad
/// inferior (apoyada en el suelo de la celda), 1 = mitad superior
/// (cuelga del techo). La cara horizontal interior (la que mira la
/// media celda vacía propia) se dibuja SIEMPRE; las exteriores se
/// cullan por vecino opaco (face_visible). Las caras laterales
/// escalan su altura a 0.5 con el tile completo (estirado — mismo
/// trato que las placas).
#[allow(non_snake_case)] // X/Y/Z: coordenadas de celda (legibilidad).
fn slab_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    variant: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let top_tile = face_tile(block, FaceType::Top);
    let side_tile = face_tile(block, FaceType::Side);
    let bottom_tile = face_tile(block, FaceType::Bottom);
    let h = 0.5;
    // Base de la caja: 0 (mitad inferior) o 0.5 (mitad superior).
    let y0 = if variant == 1 { h } else { 0.0 };
    let X = gx as f32;
    let Y = gy as f32;
    let Z = gz as f32;

    // (a) Cara horizontal EXTERIOR: la inferior si variant==0 (cull
    //     por el vecino de abajo), la superior si variant==1 (cull por
    //     el de arriba).
    if variant == 0 {
        if face_visible(block, world.get(gx, gy - 1, gz)) {
            push_tq(verts, indices, [
                (vec3(X, Y, Z), 0.0, 0.0),
                (vec3(X + 1.0, Y, Z), 1.0, 0.0),
                (vec3(X + 1.0, Y, Z + 1.0), 1.0, 1.0),
                (vec3(X, Y, Z + 1.0), 0.0, 1.0),
            ], bottom_tile, DIR_SHADE[3], world.light_at(gx, gy - 1, gz, internal_sky));
        }
    } else if face_visible(block, world.get(gx, gy + 1, gz)) {
        push_tq(verts, indices, [
            (vec3(X, Y + 1.0, Z), 0.0, 0.0),
            (vec3(X + 1.0, Y + 1.0, Z), 1.0, 0.0),
            (vec3(X + 1.0, Y + 1.0, Z + 1.0), 1.0, 1.0),
            (vec3(X, Y + 1.0, Z + 1.0), 0.0, 1.0),
        ], top_tile, DIR_SHADE[2], world.light_at(gx, gy + 1, gz, internal_sky));
    }
    // (b) Cara horizontal INTERIOR (y0+h si inferior… no: la cara que
    //     mira la media celda vacía propia): variant 0 → superior de
    //     la caja (y=0.5); variant 1 → inferior de la caja (y=0.5).
    //     SIEMPRE visible (mira el hueco de la propia celda).
    {
        let y = Y + h;
        if variant == 0 {
            // tile superior (es la cara de pisar).
            push_tq(verts, indices, [
                (vec3(X, y, Z), 0.0, 0.0),
                (vec3(X + 1.0, y, Z), 1.0, 0.0),
                (vec3(X + 1.0, y, Z + 1.0), 1.0, 1.0),
                (vec3(X, y, Z + 1.0), 0.0, 1.0),
            ], top_tile, DIR_SHADE[2], world.light_at(gx, gy + 1, gz, internal_sky));
        } else {
            // tile inferior (cuelga del techo).
            push_tq(verts, indices, [
                (vec3(X, y, Z), 0.0, 0.0),
                (vec3(X + 1.0, y, Z), 1.0, 0.0),
                (vec3(X + 1.0, y, Z + 1.0), 1.0, 1.0),
                (vec3(X, y, Z + 1.0), 0.0, 1.0),
            ], bottom_tile, DIR_SHADE[3], world.light_at(gx, gy - 1, gz, internal_sky));
        }
    }
    // (c) Las 4 caras laterales (y0..y0+h), cull por vecino opaco.
    let (su0, sv0, su1, sv1) = tile_uv(side_tile);
    for d in [0usize, 1, 4, 5] {
        let (nx, ny, nz) = DIR_NORMALS[d];
        if !face_visible(block, world.get(gx + nx, gy + ny, gz + nz)) {
            continue;
        }
        let light = world.light_at(gx + nx, gy + ny, gz + nz, internal_sky);
        let shade = DIR_SHADE[d];
        let color = face_color(shade, light);
        let base = verts.len() as u16;
        for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
            // dy (0/1 de la celda unitaria) → altura y0..y0+h.
            let py = Y + y0 + dy as f32 * h;
            let pos = vec3(X + dx as f32, py, Z + dz as f32);
            let u = if fu == 0.0 { su0 } else { su1 };
            let v = if fv == 0.0 { sv0 } else { sv1 };
            verts.push(Vertex::new2(pos, vec2(u, v), color));
        }
        indices.extend_from_slice(&[
            base,
            base + 1,
            base + 2,
            base,
            base + 2,
            base + 3,
        ]);
    }
}

/// Geometría de una ESCALERA: caja inferior completa (y 0..0.5) +
/// cuarto superior (y 0.5..1) en la mitad CONTRARIA a la orientación
/// (`variant` 0=+X, 1=−X, 2=+Z, 3=−Z: la dirección hacia la que MIRA
/// el escalón — el lado bajo/abierto; wiki Stairs: "placed facing the
/// player"). Caras: inferior (cull), cara del peldaño (y=0.5, mitad
/// delantera, siempre visible), remate del respaldo (y=1, mitad
/// trasera, cull), respaldo (cara completa 1×1 en el borde del
/// respaldo, cull), frente inferior (1×0.5 en el borde de la
/// orientación, cull) y dos caras laterales en L (tira inferior
/// completa + tira superior de la mitad del respaldo; cull por
/// vecino). UV: tile completo por quad (estirado — documentado).
#[allow(non_snake_case)] // X/Y/Z: coordenadas de celda (legibilidad).
fn stair_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    variant: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let dir = variant % 4;
    let top_tile = face_tile(block, FaceType::Top);
    let side_tile = face_tile(block, FaceType::Side);
    let bottom_tile = face_tile(block, FaceType::Bottom);
    let X = gx as f32;
    let Y = gy as f32;
    let Z = gz as f32;
    // Mitad del respaldo (lado ALTO): contraria a la orientación.
    let (hx0, hx1, hz0, hz1) = match dir {
        0 => (0.0, 0.5, 0.0, 1.0), // mira +X → respaldo en −X
        1 => (0.5, 1.0, 0.0, 1.0), // mira −X → respaldo en +X
        2 => (0.0, 1.0, 0.0, 0.5), // mira +Z → respaldo en −Z
        _ => (0.0, 1.0, 0.5, 1.0), // mira −Z → respaldo en +Z
    };

    // (1) Cara inferior (y=0), cull por el vecino de abajo.
    if face_visible(block, world.get(gx, gy - 1, gz)) {
        push_tq(verts, indices, [
            (vec3(X, Y, Z), 0.0, 0.0),
            (vec3(X + 1.0, Y, Z), 1.0, 0.0),
            (vec3(X + 1.0, Y, Z + 1.0), 1.0, 1.0),
            (vec3(X, Y, Z + 1.0), 0.0, 1.0),
        ], bottom_tile, DIR_SHADE[3], world.light_at(gx, gy - 1, gz, internal_sky));
    }

    // (2) Cara del peldaño (y=0.5): la mitad DELANTERA (la de la
    //     orientación — la trasera la cubre el respaldo). Siempre
    //     visible (mira el hueco superior propio).
    {
        let y = Y + 0.5;
        let light = world.light_at(gx, gy + 1, gz, internal_sky);
        let q = match dir {
            0 => [
                (vec3(X + 0.5, y, Z), 0.0, 0.0),
                (vec3(X + 1.0, y, Z), 1.0, 0.0),
                (vec3(X + 1.0, y, Z + 1.0), 1.0, 1.0),
                (vec3(X + 0.5, y, Z + 1.0), 0.0, 1.0),
            ],
            1 => [
                (vec3(X, y, Z), 0.0, 0.0),
                (vec3(X + 0.5, y, Z), 1.0, 0.0),
                (vec3(X + 0.5, y, Z + 1.0), 1.0, 1.0),
                (vec3(X, y, Z + 1.0), 0.0, 1.0),
            ],
            2 => [
                (vec3(X, y, Z + 0.5), 0.0, 0.0),
                (vec3(X + 1.0, y, Z + 0.5), 1.0, 0.0),
                (vec3(X + 1.0, y, Z + 1.0), 1.0, 1.0),
                (vec3(X, y, Z + 1.0), 0.0, 1.0),
            ],
            _ => [
                (vec3(X, y, Z), 0.0, 0.0),
                (vec3(X + 1.0, y, Z), 1.0, 0.0),
                (vec3(X + 1.0, y, Z + 0.5), 1.0, 1.0),
                (vec3(X, y, Z + 0.5), 0.0, 1.0),
            ],
        };
        push_tq(verts, indices, q, top_tile, DIR_SHADE[2], light);
    }

    // (3) Remate superior del respaldo (y=1, mitad trasera), cull por
    //     el vecino de arriba.
    if face_visible(block, world.get(gx, gy + 1, gz)) {
        let light = world.light_at(gx, gy + 1, gz, internal_sky);
        push_tq(verts, indices, [
            (vec3(X + hx0, Y + 1.0, Z + hz0), 0.0, 0.0),
            (vec3(X + hx1, Y + 1.0, Z + hz0), 1.0, 0.0),
            (vec3(X + hx1, Y + 1.0, Z + hz1), 1.0, 1.0),
            (vec3(X + hx0, Y + 1.0, Z + hz1), 0.0, 1.0),
        ], top_tile, DIR_SHADE[2], light);
    }

    // (4) Respaldo: cara vertical COMPLETA (1×1) en el borde del lado
    //     alto. (5) Frente inferior (1×0.5) en el borde de la
    //     orientación. Ambos con cull por vecino.
    match dir {
        0 => {
            // −X (x=0): patrón DIR_CORNERS[1].
            if face_visible(block, world.get(gx - 1, gy, gz)) {
                let light = world.light_at(gx - 1, gy, gz, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X, Y, Z + 1.0), 0.0, 1.0),
                    (vec3(X, Y + 1.0, Z + 1.0), 0.0, 0.0),
                    (vec3(X, Y + 1.0, Z), 1.0, 0.0),
                    (vec3(X, Y, Z), 1.0, 1.0),
                ], side_tile, DIR_SHADE[1], light);
            }
        }
        1 => {
            // +X (x=1): patrón DIR_CORNERS[0].
            if face_visible(block, world.get(gx + 1, gy, gz)) {
                let light = world.light_at(gx + 1, gy, gz, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X + 1.0, Y, Z), 0.0, 1.0),
                    (vec3(X + 1.0, Y + 1.0, Z), 0.0, 0.0),
                    (vec3(X + 1.0, Y + 1.0, Z + 1.0), 1.0, 0.0),
                    (vec3(X + 1.0, Y, Z + 1.0), 1.0, 1.0),
                ], side_tile, DIR_SHADE[0], light);
            }
        }
        2 => {
            // −Z (z=0): patrón DIR_CORNERS[5].
            if face_visible(block, world.get(gx, gy, gz - 1)) {
                let light = world.light_at(gx, gy, gz - 1, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X + 1.0, Y, Z), 0.0, 1.0),
                    (vec3(X, Y, Z), 1.0, 1.0),
                    (vec3(X, Y + 1.0, Z), 1.0, 0.0),
                    (vec3(X + 1.0, Y + 1.0, Z), 0.0, 0.0),
                ], side_tile, DIR_SHADE[5], light);
            }
        }
        _ => {
            // +Z (z=1): patrón DIR_CORNERS[4].
            if face_visible(block, world.get(gx, gy, gz + 1)) {
                let light = world.light_at(gx, gy, gz + 1, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X, Y, Z + 1.0), 0.0, 1.0),
                    (vec3(X + 1.0, Y, Z + 1.0), 1.0, 1.0),
                    (vec3(X + 1.0, Y + 1.0, Z + 1.0), 1.0, 0.0),
                    (vec3(X, Y + 1.0, Z + 1.0), 0.0, 0.0),
                ], side_tile, DIR_SHADE[4], light);
            }
        }
    }
    match dir {
        0 => {
            // frente en +X (x=1), y 0..0.5.
            if face_visible(block, world.get(gx + 1, gy, gz)) {
                let light = world.light_at(gx + 1, gy, gz, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X + 1.0, Y, Z), 0.0, 1.0),
                    (vec3(X + 1.0, Y + 0.5, Z), 0.0, 0.0),
                    (vec3(X + 1.0, Y + 0.5, Z + 1.0), 1.0, 0.0),
                    (vec3(X + 1.0, Y, Z + 1.0), 1.0, 1.0),
                ], side_tile, DIR_SHADE[0], light);
            }
        }
        1 => {
            // frente en −X (x=0), y 0..0.5.
            if face_visible(block, world.get(gx - 1, gy, gz)) {
                let light = world.light_at(gx - 1, gy, gz, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X, Y, Z + 1.0), 0.0, 1.0),
                    (vec3(X, Y + 0.5, Z + 1.0), 0.0, 0.0),
                    (vec3(X, Y + 0.5, Z), 1.0, 0.0),
                    (vec3(X, Y, Z), 1.0, 1.0),
                ], side_tile, DIR_SHADE[1], light);
            }
        }
        2 => {
            // frente en +Z (z=1), y 0..0.5.
            if face_visible(block, world.get(gx, gy, gz + 1)) {
                let light = world.light_at(gx, gy, gz + 1, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X, Y, Z + 1.0), 0.0, 1.0),
                    (vec3(X + 1.0, Y, Z + 1.0), 1.0, 1.0),
                    (vec3(X + 1.0, Y + 0.5, Z + 1.0), 1.0, 0.0),
                    (vec3(X, Y + 0.5, Z + 1.0), 0.0, 0.0),
                ], side_tile, DIR_SHADE[4], light);
            }
        }
        _ => {
            // frente en −Z (z=0), y 0..0.5.
            if face_visible(block, world.get(gx, gy, gz - 1)) {
                let light = world.light_at(gx, gy, gz - 1, internal_sky);
                push_tq(verts, indices, [
                    (vec3(X + 1.0, Y, Z), 0.0, 1.0),
                    (vec3(X, Y, Z), 1.0, 1.0),
                    (vec3(X, Y + 0.5, Z), 1.0, 0.0),
                    (vec3(X + 1.0, Y + 0.5, Z), 0.0, 0.0),
                ], side_tile, DIR_SHADE[5], light);
            }
        }
    }

    // (6) Caras laterales (perpendiculares a la orientación) en forma
    //     de L: tira inferior (y 0..0.5, rango completo) + tira
    //     superior (y 0.5..1, rango de la mitad del respaldo).
    match dir {
        0 | 1 => {
            // laterales en z=0 (−Z) y z=1 (+Z).
            for (nz, shade, pat) in [
                (gz - 1, DIR_SHADE[5], 0u8),
                (gz + 1, DIR_SHADE[4], 1u8),
            ] {
                if !face_visible(block, world.get(gx, gy, nz)) {
                    continue;
                }
                let light = world.light_at(gx, gy, nz, internal_sky);
                let z = if pat == 0 { Z } else { Z + 1.0 };
                // Tira inferior: patrón −Z/+Z con y1=0.5.
                if pat == 0 {
                    push_tq(verts, indices, [
                        (vec3(X + 1.0, Y, z), 0.0, 1.0),
                        (vec3(X, Y, z), 1.0, 1.0),
                        (vec3(X, Y + 0.5, z), 1.0, 0.0),
                        (vec3(X + 1.0, Y + 0.5, z), 0.0, 0.0),
                    ], side_tile, shade, light);
                    // Tira superior (mitad del respaldo en X).
                    push_tq(verts, indices, [
                        (vec3(X + hx1, Y + 0.5, z), 0.0, 1.0),
                        (vec3(X + hx0, Y + 0.5, z), 1.0, 1.0),
                        (vec3(X + hx0, Y + 1.0, z), 1.0, 0.0),
                        (vec3(X + hx1, Y + 1.0, z), 0.0, 0.0),
                    ], side_tile, shade, light);
                } else {
                    push_tq(verts, indices, [
                        (vec3(X, Y, z), 0.0, 1.0),
                        (vec3(X + 1.0, Y, z), 1.0, 1.0),
                        (vec3(X + 1.0, Y + 0.5, z), 1.0, 0.0),
                        (vec3(X, Y + 0.5, z), 0.0, 0.0),
                    ], side_tile, shade, light);
                    push_tq(verts, indices, [
                        (vec3(X + hx0, Y + 0.5, z), 0.0, 1.0),
                        (vec3(X + hx1, Y + 0.5, z), 1.0, 1.0),
                        (vec3(X + hx1, Y + 1.0, z), 1.0, 0.0),
                        (vec3(X + hx0, Y + 1.0, z), 0.0, 0.0),
                    ], side_tile, shade, light);
                }
            }
        }
        _ => {
            // laterales en x=0 (−X) y x=1 (+X).
            for (nx, shade, pat) in [
                (gx - 1, DIR_SHADE[1], 0u8),
                (gx + 1, DIR_SHADE[0], 1u8),
            ] {
                if !face_visible(block, world.get(nx, gy, gz)) {
                    continue;
                }
                let light = world.light_at(nx, gy, gz, internal_sky);
                let x = if pat == 0 { X } else { X + 1.0 };
                // Tira inferior: patrón −X/+X con y1=0.5.
                if pat == 0 {
                    push_tq(verts, indices, [
                        (vec3(x, Y, Z + 1.0), 0.0, 1.0),
                        (vec3(x, Y + 0.5, Z + 1.0), 0.0, 0.0),
                        (vec3(x, Y + 0.5, Z), 1.0, 0.0),
                        (vec3(x, Y, Z), 1.0, 1.0),
                    ], side_tile, shade, light);
                    // Tira superior (mitad del respaldo en Z).
                    push_tq(verts, indices, [
                        (vec3(x, Y + 0.5, Z + hz1), 0.0, 1.0),
                        (vec3(x, Y + 1.0, Z + hz1), 0.0, 0.0),
                        (vec3(x, Y + 1.0, Z + hz0), 1.0, 0.0),
                        (vec3(x, Y + 0.5, Z + hz0), 1.0, 1.0),
                    ], side_tile, shade, light);
                } else {
                    push_tq(verts, indices, [
                        (vec3(x, Y, Z), 0.0, 1.0),
                        (vec3(x, Y + 0.5, Z), 0.0, 0.0),
                        (vec3(x, Y + 0.5, Z + 1.0), 1.0, 0.0),
                        (vec3(x, Y, Z + 1.0), 1.0, 1.0),
                    ], side_tile, shade, light);
                    push_tq(verts, indices, [
                        (vec3(x, Y + 0.5, Z + hz0), 0.0, 1.0),
                        (vec3(x, Y + 1.0, Z + hz0), 0.0, 0.0),
                        (vec3(x, Y + 1.0, Z + hz1), 1.0, 0.0),
                        (vec3(x, Y + 0.5, Z + hz1), 1.0, 1.0),
                    ], side_tile, shade, light);
                }
            }
        }
    }
}

/// ¿Hay un bloque sólido vecino en `pos`? Devuelve la dirección hacia él
/// (la pared de soporte del botón/palanca) o None.
fn solid_support_dir(world: &World, pos: (i32, i32, i32)) -> Option<(i32, i32, i32)> {
    for &(dx, dy, dz) in &DIR_NORMALS {
        let n = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
        if is_solid(world.get(n.0, n.1, n.2)) {
            return Some((dx, dy, dz));
        }
    }
    None
}

/// Geometría del botón de piedra: caja pequeña (5/16 de huella) que
/// sobresale de la pared de soporte. Suelta = 2/16 de profundidad;
/// presionado = 1/16 (wiki Button: el botón se hunde al pulsarlo).
fn button_box_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let Some((nx, ny, nz)) = solid_support_dir(world, (gx, gy, gz)) else {
        return;
    };
    let pressed = block == STONE_BUTTON_DOWN;
    let dep = if pressed { 0.0625 } else { 0.125 };
    let gap = 0.004; // separa la caja de la pared (sin z-fighting).
    let center = vec3(
        gx as f32 + 0.5 + nx as f32 * (0.5 - gap - dep / 2.0),
        gy as f32 + 0.5 + ny as f32 * (0.5 - gap - dep / 2.0),
        gz as f32 + 0.5 + nz as f32 * (0.5 - gap - dep / 2.0),
    );
    // Semiejes: dep/2 a lo largo de la normal, 1/4 en las tangentes.
    let half = if nx != 0 {
        (dep / 2.0, 0.25, 0.25)
    } else if ny != 0 {
        (0.25, dep / 2.0, 0.25)
    } else {
        (0.25, 0.25, dep / 2.0)
    };
    let light = world.light_at(gx, gy, gz, internal_sky);
    push_box(
        verts,
        indices,
        center,
        half,
        tile::BUTTON,
        light_factor(light),
    );
}

/// Geometría de la palanca: caja de 6/16 que sobresale de la pared de
/// soporte. El tile LEVER_OFF/LEVER_ON indica el estado (la perilla del
/// tile cambia de color: gris apagada, roja encendida — wiki Lever).
fn lever_box_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let Some((nx, ny, nz)) = solid_support_dir(world, (gx, gy, gz)) else {
        return;
    };
    let gap = 0.004;
    let h = 0.1875; // semilado de la caja (6/16 de celda).
    let center = vec3(
        gx as f32 + 0.5 + nx as f32 * (0.5 - gap - h),
        gy as f32 + 0.5 + ny as f32 * (0.5 - gap - h),
        gz as f32 + 0.5 + nz as f32 * (0.5 - gap - h),
    );
    let tile = if block == LEVER_ON {
        tile::LEVER_ON
    } else {
        tile::LEVER_OFF
    };
    let light = world.light_at(gx, gy, gz, internal_sky);
    push_box(
        verts,
        indices,
        center,
        (h, h, h),
        tile,
        light_factor(light),
    );
}

// ---------------------------------------------------------------------------
// Fase 12B: geometría de los raíles (wiki Rail / Powered Rail / Detector
// Rail). Geometría PROCEDURAL con color de vértice (los tiles 46..48 del
// atlas solo se usan en el drop y el hotbar): cama de balasto + traviesas
// de madera + dos tiras de acero por brazo horizontal. Las pendientes son
// rampas inclinadas 45°: el extremo entrante nace en el CENTRO de la celda
// (o en el borde opuesto a media altura si la rampa continúa desde ahí) y
// el saliente muere en el borde a media altura, de modo que las rampas
// son continuas entre celdas. El raíl propulsado ENCENDIDO tiñe el acero
// de dorado (wiki Powered Rail); apagado lleva un matiz rojizo (polvo de
// redstone). El detector lleva una placa central elevada.
// ---------------------------------------------------------------------------

/// Colores base de los raíles (rgb 0..1).
const RAIL_BED: [f32; 3] = [0.38, 0.36, 0.34];
const RAIL_SLEEPER: [f32; 3] = [0.49, 0.38, 0.23];
const RAIL_STEEL: [f32; 3] = [0.80, 0.80, 0.84];
const RAIL_STEEL_OFF: [f32; 3] = [0.74, 0.62, 0.58];
const RAIL_STEEL_LIT: [f32; 3] = [0.99, 0.85, 0.25];
const RAIL_PLATE: [f32; 3] = [0.82, 0.82, 0.86];

/// Quad con DOBLE winding (visible desde ambos lados, como el cable y
/// los fluidos: el raíl delgado debe verse desde cualquier ángulo).
fn push_quad_dbl(verts: &mut Vec<Vertex>, indices: &mut Vec<u16>, corners: [Vec3; 4], color: Color) {
    let base = verts.len() as u16;
    for c in corners.iter() {
        verts.push(Vertex::new2(*c, vec2(0.0, 0.0), color));
    }
    indices.extend_from_slice(&[
        base,
        base + 1,
        base + 2,
        base,
        base + 2,
        base + 3,
        base,
        base + 2,
        base + 1,
        base,
        base + 3,
        base + 2,
    ]);
}

/// Fase 13A (wiki Fire): cruz X de dos planos diagonales DOBLES que
/// llenan la celda del fuego, con UV del tile animado del atlas. El
/// brillo usa la luz FINAL de la propia celda (el fuego emite 15, así
/// que brilla de noche) SIN sombreado direccional: la llama es propia.
/// Geometría de CRUZ (dos planos diagonales dobles) para bloques
/// planos: Fuego (Fase 13A) y Moco del Nether (Fase 13D). `tile` elige
/// el tile del atlas (FIRE o NETHER_WART).
/// Fase 19 (ROADMAP 19 §3.7): geometría de la familia calabaza /
/// Jack-O-Lantern. Cubo COMPLETO con culling e iluminación idénticos
/// al pase genérico, pero la cara tallada va en el lado que indica
/// `variant` (wiki Pumpkin_2011: «When placed, pumpkins
/// automatically face the player»): topo = PUMPKIN_TOP (tallo),
/// fondo = PUMPKIN_SIDE y los 4 lados — la cara de la variante →
/// PUMPKIN_FACE (calabaza) o JACK_O_LANTERN_FACE (linterna), los
/// otros 3 → PUMPKIN_SIDE. El Jack-O-Lantern REUTILIZA los tiles
/// topo/lado de la calabaza (simplificación documentada: solo difiere
/// la cara + la luz 15). Codificación de variante = escaleras
/// (0=+X, 1=−X, 2=+Z, 3=−Z — `stair_dir_from_offsets`).
fn pumpkin_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    variant: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let face_tile_id = if block == JACK_O_LANTERN {
        tile::JACK_O_LANTERN_FACE
    } else {
        tile::PUMPKIN_FACE
    };
    // d de DIR_NORMALS (+X, −X, +Y, −Y, +Z, −Z) → dirección de
    // variante (0=+X, 1=−X, 2=+Z, 3=−Z); topo/fondo = None.
    const SIDE_DIR: [Option<u8>; 6] = [Some(0), Some(1), None, None, Some(2), Some(3)];
    for d in 0..6 {
        let (nx, ny, nz) = DIR_NORMALS[d];
        let neighbor = world.get(gx + nx, gy + ny, gz + nz);
        if !face_visible(block, neighbor) {
            continue;
        }
        let tile = if ny > 0 {
            tile::PUMPKIN_TOP
        } else if ny < 0 {
            tile::PUMPKIN_SIDE
        } else if SIDE_DIR[d] == Some(variant % 4) {
            face_tile_id
        } else {
            tile::PUMPKIN_SIDE
        };
        let (u0, v0, u1, v1) = tile_uv(tile);
        // Misma iluminación que el pase genérico: luz FINAL de la
        // celda que mira la cara.
        let light = world.light_at(gx + nx, gy + ny, gz + nz, internal_sky);
        let color = face_color(DIR_SHADE[d], light);

        let base_idx = verts.len() as u16;
        for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
            let pos = vec3(
                (gx + dx as i32) as f32,
                (gy + dy as i32) as f32,
                (gz + dz as i32) as f32,
            );
            let u = if fu == 0.0 { u0 } else { u1 };
            let v = if fv == 0.0 { v0 } else { v1 };
            verts.push(Vertex::new2(pos, vec2(u, v), color));
        }
        indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    }
}

fn cross_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    tile: usize,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let (u0, v0, u1, v1) = tile_uv(tile);
    let light = world.light_at(gx, gy, gz, internal_sky);
    let color = face_color(255, light);
    let x = gx as f32;
    let y = gy as f32;
    let z = gz as f32;
    // Plano 1: diagonal (x,z) -> (x+1,z+1). Esquina inferior-izq ->
    // inferior-der -> superior-der -> superior-izq (v1 = abajo de la
    // textura, v0 = arriba, convención de DIR_CORNERS).
    let quad1 = [
        vec3(x, y, z),
        vec3(x + 1.0, y, z + 1.0),
        vec3(x + 1.0, y + 1.0, z + 1.0),
        vec3(x, y + 1.0, z),
    ];
    let uv1 = [vec2(u0, v1), vec2(u1, v1), vec2(u1, v0), vec2(u0, v0)];
    let wind = wind_factor(world.get(gx, gy, gz));
    let base = verts.len() as u16;
    for (c, uv) in quad1.iter().zip(uv1.iter()) {
        let mut vert = Vertex::new2(*c, *uv, color);
        if wind > 0.0 && c.y > y {
            vert.normal.x = wind;
        }
        verts.push(vert);
    }
    indices.extend_from_slice(&[
        base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base,
        base + 3, base + 2,
    ]);
    // Plano 2: diagonal (x+1,z) -> (x,z+1).
    let quad2 = [
        vec3(x + 1.0, y, z),
        vec3(x, y, z + 1.0),
        vec3(x, y + 1.0, z + 1.0),
        vec3(x + 1.0, y + 1.0, z),
    ];
    let uv2 = [vec2(u0, v1), vec2(u1, v1), vec2(u1, v0), vec2(u0, v0)];
    let base = verts.len() as u16;
    for (c, uv) in quad2.iter().zip(uv2.iter()) {
        let mut vert = Vertex::new2(*c, *uv, color);
        if wind > 0.0 && c.y > y {
            vert.normal.x = wind;
        }
        verts.push(vert);
    }
    indices.extend_from_slice(&[
        base, base + 1, base + 2, base, base + 2, base + 3, base, base + 2, base + 1, base,
        base + 3, base + 2,
    ]);
}

/// Poste de valla de ladrillo del Nether (Fase 13D; wiki Nether
/// Fortress: "1x3 windows with Nether Brick Fences as the windowpanes.
/// The fences also form gate-like structures at the entrances").
/// Geometría procedural (como los raíles): poste central de 1.5 de
/// alto y brazo horizontal hacia cada valla vecina (las 4 direcciones
/// horizontales). Simplificación documentada: la valla NO colisiona.
fn fence_post_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let light = world.light_at(gx, gy, gz, internal_sky);
    let lf = light_factor(light);
    let x0 = gx as f32;
    let y0 = gy as f32;
    let z0 = gz as f32;
    // Poste central: 1/4 de ancho × 1.5 de alto.
    push_box(
        verts,
        indices,
        vec3(x0 + 0.5, y0 + 0.75, z0 + 0.5),
        (0.125, 0.75, 0.125),
        tile::NETHER_BRICK_FENCE,
        lf,
    );
    // Brazos hacia las vallas vecinas (altura 1.375, como el pasador
    // superior de la valla 1.0).
    const ARMS: [(f32, f32); 4] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    for &(dx, dz) in &ARMS {
        let nx = gx + dx as i32;
        let nz = gz + dz as i32;
        if world.get(nx, gy, nz) != NETHER_BRICK_FENCE {
            continue;
        }
        let half = if dx != 0.0 {
            (0.25, 0.125, 0.125)
        } else {
            (0.125, 0.125, 0.25)
        };
        push_box(
            verts,
            indices,
            vec3(x0 + 0.5 + dx * 0.25, y0 + 1.375, z0 + 0.5 + dz * 0.25),
            half,
            tile::NETHER_BRICK_FENCE,
            lf,
        );
    }
}

/// Fase 20 (wiki Fence_2011; ROADMAP 20 §3.2): valla de MADERA —
/// misma geometría que la valla del Nether (poste central 0.25 × 1.5 +
/// brazo horizontal a 1.375) pero con dos diferencias: tile de madera
/// y que los brazos se extienden hacia CUALQUIER vecino no-aire
/// («A fence ... automatically connects to any block that is placed
/// next to it» + History 1.9pre: «fences will also connect to blocks
/// they are placed next to»).
fn wood_fence_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let light = world.light_at(gx, gy, gz, internal_sky);
    let lf = light_factor(light);
    let x0 = gx as f32;
    let y0 = gy as f32;
    let z0 = gz as f32;
    // Poste central: 1/4 de ancho × 1.5 de alto (wiki: «one and a half
    // blocks tall»).
    push_box(
        verts,
        indices,
        vec3(x0 + 0.5, y0 + 0.75, z0 + 0.5),
        (0.125, 0.75, 0.125),
        tile::FENCE,
        lf,
    );
    // Brazos hacia CUALQUIER vecino no-aire.
    const ARMS: [(f32, f32); 4] = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    for &(dx, dz) in &ARMS {
        let nx = gx + dx as i32;
        let nz = gz + dz as i32;
        if world.get(nx, gy, nz) == AIR {
            continue;
        }
        let half = if dx != 0.0 {
            (0.25, 0.125, 0.125)
        } else {
            (0.125, 0.125, 0.25)
        };
        push_box(
            verts,
            indices,
            vec3(x0 + 0.5 + dx * 0.25, y0 + 1.375, z0 + 0.5 + dz * 0.25),
            half,
            tile::FENCE,
            lf,
        );
    }
}

/// Fase 20 (wiki Glass_Pane_2011; ROADMAP 20 §3.4): panel de vidrio —
/// losas FINAS (espesor 1/16 = 0.0625, centradas) según las conexiones
/// con paneles ADYACENTES (en 1.0 los paneles sólo se conectan a otros
/// paneles: «They connect to adjacent panes»).
/// - Sin conexiones: LAS DOS losas (cruce ┼ desde arriba — «it will
///   appear in the shape of a ┼»).
/// - Conexión en un eje: la losa de ese eje («become flat»).
/// - Conexión en los dos ejes: las dos losas (┌/┬ — «an ┌ shape or a
///   ┬ shape depending on the items surrounding it»).
/// La losa del eje X barre x 0..1 con z centrada; la del eje Z barre z
/// 0..1 con x centrada; ambas y 0..1. Tile reutilizado: GLASS («same
/// texture as Glass»).
fn pane_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let light = world.light_at(gx, gy, gz, internal_sky);
    let lf = light_factor(light);
    let x0 = gx as f32;
    let y0 = gy as f32;
    let z0 = gz as f32;
    let pane_at = |x: i32, z: i32| world.get(x, gy, z) == GLASS_PANE;
    let conn_x = pane_at(gx + 1, gz) || pane_at(gx - 1, gz);
    let conn_z = pane_at(gx, gz + 1) || pane_at(gx, gz - 1);
    const HALF_T: f32 = 0.031_25; // espesor 1/16 centrado.
    // Losa X (barre x 0..1, z centrada): se dibuja si hay conexión en
    // X o si no hay NINGUNA conexión (cruce ┼). Tabla de verdad:
    // (F,F)→┼ ambas; (T,F)→plana X; (F,T)→plana Z; (T,T)→┌ ambas.
    if conn_x || !conn_z {
        push_box(
            verts,
            indices,
            vec3(x0 + 0.5, y0 + 0.5, z0 + 0.5),
            (0.5, 0.5, HALF_T),
            tile::GLASS,
            lf,
        );
    }
    // Losa Z (barre z 0..1, x centrada): conexión en Z o sin conexiones.
    if conn_z || !conn_x {
        push_box(
            verts,
            indices,
            vec3(x0 + 0.5, y0 + 0.5, z0 + 0.5),
            (HALF_T, 0.5, 0.5),
            tile::GLASS,
            lf,
        );
    }
}

/// Fase 21A (wiki Ladder_2011; ROADMAP 21A §3.4): geometría de la
/// escalera — UNA caja FINA de espesor T=1/8 (0.125) pegada a la cara
/// del bloque de soporte. La `variant` es la dirección HACIA el
/// soporte (0=+X, 1=−X, 2=+Z, 3=−Z — codificación de escaleras 16E):
/// - variant 0 (soporte en +X): panel en la cara +X de la celda →
///   centro (x0+1−T/2, y0+0.5, z0+0.5), medias (T/2, 0.5, 0.5).
/// - variant 1 (soporte en −X): cara −X → centro (x0+T/2, …).
/// - variant 2 (soporte en +Z): cara +Z → centro (…, z0+1−T/2),
///   medias (0.5, 0.5, T/2).
/// - variant 3 (soporte en −Z): cara −Z → centro (…, z0+T/2).
/// Tile::LADDER con alfa (huecos entre travesaños — alpha cutout; el
/// pipeline funde alfa, precedente GLASS/IRON_BARS 20). Desviación 8:
/// «invisible desde atrás» NO se reproduce (la caja se ve por ambos
/// lados).
fn ladder_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    variant: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let light = world.light_at(gx, gy, gz, internal_sky);
    let lf = light_factor(light);
    let x0 = gx as f32;
    let y0 = gy as f32;
    let z0 = gz as f32;
    const T: f32 = 0.125; // espesor 1/8.
    const HT: f32 = T / 2.0;
    match variant % 4 {
        0 => push_box(
            verts,
            indices,
            vec3(x0 + 1.0 - HT, y0 + 0.5, z0 + 0.5),
            (HT, 0.5, 0.5),
            tile::LADDER,
            lf,
        ),
        1 => push_box(
            verts,
            indices,
            vec3(x0 + HT, y0 + 0.5, z0 + 0.5),
            (HT, 0.5, 0.5),
            tile::LADDER,
            lf,
        ),
        2 => push_box(
            verts,
            indices,
            vec3(x0 + 0.5, y0 + 0.5, z0 + 1.0 - HT),
            (0.5, 0.5, HT),
            tile::LADDER,
            lf,
        ),
        _ => push_box(
            verts,
            indices,
            vec3(x0 + 0.5, y0 + 0.5, z0 + HT),
            (0.5, 0.5, HT),
            tile::LADDER,
            lf,
        ),
    }
}

// ---------------------------------------------------------------------------
// 17-dic-2026 (pedido del usuario): geometría de antorchas y puertas.
// ---------------------------------------------------------------------------

/// Caja con una SUB-REGIÓN UV del tile (fracciones 0..1 dentro del tile)
/// en las 6 caras. Se usa para la antorcha: un palo fino (4/16 de ancho ×
/// 12/16 de alto) que mapea las columnas 6..10 del tile transparente.
fn push_box_subuv(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    center: Vec3,
    half: (f32, f32, f32),
    tile: usize,
    light_mult: f32,
    frac: (f32, f32, f32, f32),
) {
    let (u0, v0, u1, v1) = tile_uv(tile);
    let (fu0, fv0, fu1, fv1) = frac;
    let u_of = |f: f32| u0 + (u1 - u0) * (fu0 + (fu1 - fu0) * f);
    let v_of = |f: f32| v0 + (v1 - v0) * (fv0 + (fv1 - fv0) * f);
    for d in 0..6 {
        let s = DIR_SHADE[d] as f32 / 255.0 * light_mult;
        let color = Color::new(s, s, s, 1.0);
        let base_idx = verts.len() as u16;
        for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
            let pos = vec3(
                center.x + (dx as f32 - 0.5) * 2.0 * half.0,
                center.y + (dy as f32 - 0.5) * 2.0 * half.1,
                center.z + (dz as f32 - 0.5) * 2.0 * half.2,
            );
            verts.push(Vertex::new2(pos, vec2(u_of(fu), v_of(fv)), color));
        }
        indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    }
}

/// Antorcha (carbón o redstone): palo fino de 4/16 × 12/16 × 4/16 centrado
/// en la celda y apoyado en su suelo, usando las columnas 6..10 y filas
/// 1..16 del tile (el tile tiene fondo alfa 0; el alpha-test del material
/// «cutout» recorta los márgenes transparentes y deja ver el palo de 2 px
/// y la llama). Sustituye al cubo completo anterior.
fn torch_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let tile = if block == REDSTONE_TORCH_ON {
        tile::RS_TORCH_ON
    } else if block == REDSTONE_TORCH_OFF {
        tile::RS_TORCH_OFF
    } else {
        tile::TORCH
    };
    let light = world.light_at(gx, gy, gz, internal_sky);
    let lf = light_factor(light);
    // Dos cajas SÓLIDAS (sin huecos interiores):
    //  - palo: 2/16 × 9/16 × 2/16, de y=0 a y=9/16, UV columnas 7..9
    //    (palo opaco de 2 px) y filas 6..16.
    //  - llama: 4/16 × 3/16 × 4/16, de y=9/16 a y=12/16 (0.75 de alto
    //    total), UV columnas 6..10 y filas 2..6 (bloque 4×4 opaco).
    let stick_center = vec3(gx as f32 + 0.5, gy as f32 + 9.0 / 32.0, gz as f32 + 0.5);
    let stick_half = (1.0 / 16.0, 9.0 / 32.0, 1.0 / 16.0);
    let stick_frac = (7.0 / 16.0, 6.0 / 16.0, 9.0 / 16.0, 1.0);
    push_box_subuv(verts, indices, stick_center, stick_half, tile, lf, stick_frac);
    let flame_center = vec3(gx as f32 + 0.5, gy as f32 + 21.0 / 32.0, gz as f32 + 0.5);
    let flame_half = (2.0 / 16.0, 3.0 / 32.0, 2.0 / 16.0);
    let flame_frac = (6.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0, 6.0 / 16.0);
    push_box_subuv(verts, indices, flame_center, flame_half, tile, lf, flame_frac);
}

/// Puerta de madera: panel FINO de 3/16 de grosor.
/// - CERRADA: panel centrado en la celda, perpendicular a su cara frontal
///   (`door_facing`: 0..1 → normal en X → delgado en X; 2..3 → normal en
///   Z → delgado en Z).
/// - ABIERTA: el panel gira 90° y se APOYA EN UN LADO de la celda (junto
///   al bloque lateral, no en medio del hueco): delgado en el otro eje
///   horizontal y pegado al borde que marca `door_hinge` (0 = borde bajo,
///   1 = borde alto). El resto de la celda queda libre para pasar.
/// La variante se fija al colocar (mira hacia el jugador + bisagra) y se
/// conserva al abrir/cerrar (`needs_variant` incluye is_door).
fn door_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    variant: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let tile = if is_door_top(block) {
        tile::DOOR_TOP
    } else {
        tile::DOOR_BOTTOM
    };
    let open = block == WOOD_DOOR_OPEN_BOTTOM || block == WOOD_DOOR_OPEN_TOP;
    let facing = door_facing(variant);
    let hinge = crate::blocks::door_hinge(variant);
    const T: f32 = 0.1875; // 3/16 de grosor (igual que trapdoor).
    let ht = T * 0.5;
    let normal_x = facing < 2;
    let (center, half) = if !open {
        // Cerrada: centrada en la celda, delgada en el eje de la normal.
        if normal_x {
            (
                vec3(gx as f32 + 0.5, gy as f32 + 0.5, gz as f32 + 0.5),
                (ht, 0.5, 0.5),
            )
        } else {
            (
                vec3(gx as f32 + 0.5, gy as f32 + 0.5, gz as f32 + 0.5),
                (0.5, 0.5, ht),
            )
        }
    } else if normal_x {
        // Abierta con normal en X: hoja delgada en Z, pegada al borde
        // lateral Z (bisagra) — el centro de la celda queda libre.
        let z0 = if hinge == 0 {
            gz as f32
        } else {
            gz as f32 + 1.0 - T
        };
        (
            vec3(gx as f32 + 0.5, gy as f32 + 0.5, z0 + ht),
            (0.5, 0.5, ht),
        )
    } else {
        // Abierta con normal en Z: hoja delgada en X, pegada al borde
        // lateral X (bisagra).
        let x0 = if hinge == 0 {
            gx as f32
        } else {
            gx as f32 + 1.0 - T
        };
        (
            vec3(x0 + ht, gy as f32 + 0.5, gz as f32 + 0.5),
            (ht, 0.5, 0.5),
        )
    };
    let light = world.light_at(gx, gy, gz, internal_sky);
    push_box(
        verts,
        indices,
        center,
        half,
        tile,
        light_factor(light),
    );
}

/// Fase 21B (wiki Trapdoor_2011; ROADMAP 21B §3.5): geometría de la
/// TRAMPILLA — caja FINA de espesor T=3/16 según la variante:
/// - Cerrada: plano pegado a la cara del soporte (face 0=floor abajo,
///   1=ceiling arriba, 2..5=wall en la cara del soporte).
/// - Abierta floor/ceiling: panel VERTICAL de altura completa sobre la
///   arista de bisagra («flipping upwards toward the adjacent block»:
///   el extremo libre barre hacia el soporte — floor se para vertical,
///   ceiling cuelga vertical; misma caja vertical).
/// - Abierta wall: panel PERPENDICULAR a la pared (gira 90° sobre la
///   arista vertical de bisagra, hacia el lado de la bisagra).
/// Bits de variante (ROADMAP 21B §3.1): 0-2 = cara HACIA el soporte,
/// 3 = open, 4-5 = bisagra.
fn trapdoor_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    variant: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let light = world.light_at(gx, gy, gz, internal_sky);
    let lf = light_factor(light);
    let x0 = gx as f32;
    let y0 = gy as f32;
    let z0 = gz as f32;
    const T: f32 = 0.1875; // 3/16 — espesor de la trampilla.
    const HT: f32 = T / 2.0;
    let face = variant & 0x07;
    let open = variant & 0x08 != 0;
    let hinge = (variant >> 4) & 0x03;
    if !open {
        // Cerrada: plano pegado a la cara del soporte.
        match face {
            0 => push_box(
                verts,
                indices,
                vec3(x0 + 0.5, y0 + HT, z0 + 0.5),
                (0.5, HT, 0.5),
                tile::TRAPDOOR,
                lf,
            ),
            1 => push_box(
                verts,
                indices,
                vec3(x0 + 0.5, y0 + 1.0 - HT, z0 + 0.5),
                (0.5, HT, 0.5),
                tile::TRAPDOOR,
                lf,
            ),
            2 => push_box(
                verts,
                indices,
                vec3(x0 + 1.0 - HT, y0 + 0.5, z0 + 0.5),
                (HT, 0.5, 0.5),
                tile::TRAPDOOR,
                lf,
            ),
            3 => push_box(
                verts,
                indices,
                vec3(x0 + HT, y0 + 0.5, z0 + 0.5),
                (HT, 0.5, 0.5),
                tile::TRAPDOOR,
                lf,
            ),
            4 => push_box(
                verts,
                indices,
                vec3(x0 + 0.5, y0 + 0.5, z0 + 1.0 - HT),
                (0.5, 0.5, HT),
                tile::TRAPDOOR,
                lf,
            ),
            _ => push_box(
                verts,
                indices,
                vec3(x0 + 0.5, y0 + 0.5, z0 + HT),
                (0.5, 0.5, HT),
                tile::TRAPDOOR,
                lf,
            ),
        }
        return;
    }
    // Abierta.
    if face <= 1 {
        // Floor/ceiling: panel VERTICAL de altura completa sobre la
        // arista de bisagra (0=+X, 1=−X, 2=+Z, 3=−Z).
        match hinge {
            0 => push_box(
                verts,
                indices,
                vec3(x0 + 1.0 - HT, y0 + 0.5, z0 + 0.5),
                (HT, 0.5, 0.5),
                tile::TRAPDOOR,
                lf,
            ),
            1 => push_box(
                verts,
                indices,
                vec3(x0 + HT, y0 + 0.5, z0 + 0.5),
                (HT, 0.5, 0.5),
                tile::TRAPDOOR,
                lf,
            ),
            2 => push_box(
                verts,
                indices,
                vec3(x0 + 0.5, y0 + 0.5, z0 + 1.0 - HT),
                (0.5, 0.5, HT),
                tile::TRAPDOOR,
                lf,
            ),
            _ => push_box(
                verts,
                indices,
                vec3(x0 + 0.5, y0 + 0.5, z0 + HT),
                (0.5, 0.5, HT),
                tile::TRAPDOOR,
                lf,
            ),
        }
    } else if face <= 3 {
        // Wall con normal en X: panel perpendicular a la pared (fino en
        // Z) sobre la arista vertical de bisagra (0=−Z, 1=+Z).
        let cz = if hinge == 0 { z0 + HT } else { z0 + 1.0 - HT };
        push_box(
            verts,
            indices,
            vec3(x0 + 0.5, y0 + 0.5, cz),
            (0.5, 0.5, HT),
            tile::TRAPDOOR,
            lf,
        );
    } else {
        // Wall con normal en Z: panel perpendicular (fino en X) sobre
        // la arista vertical (0=−X, 1=+X).
        let cx = if hinge == 0 { x0 + HT } else { x0 + 1.0 - HT };
        push_box(
            verts,
            indices,
            vec3(cx, y0 + 0.5, z0 + 0.5),
            (HT, 0.5, 0.5),
            tile::TRAPDOOR,
            lf,
        );
    }
}

/// Fase 21B (wiki Fence_Gate_2011; ROADMAP 21B §3.5): geometría del
/// PORTÓN DE VALLA — DOS postes 0.25×1.5×0.25 (estilo poste de valla,
/// tile::FENCE) en las dos aristas del eje de extensión + panel = DOS
/// travesaños horizontales (0.25 de alto × 0.125 de espesor,
/// tile::FENCE_GATE).
/// - Cerrada: travesaños ENTRE postes (eje de extensión).
/// - Abierta: el panel gira 90° sobre el poste de bisagra (poste BAJO
///   del eje) y barre al lado de vaivén (perpendicular al eje, del
///   centro de la celda al borde de vaivén).
/// Bits de variante (ROADMAP 21B §3.1): 0-1 = eje (0=X, 1=Z),
/// 2 = open, 3 = lado de vaivén (0=−A, 1=+A).
fn fence_gate_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    variant: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    let light = world.light_at(gx, gy, gz, internal_sky);
    let lf = light_factor(light);
    let x0 = gx as f32;
    let y0 = gy as f32;
    let z0 = gz as f32;
    let axis = fence_gate_axis(variant);
    let open = variant & 0x04 != 0;
    let swing = (variant >> 3) & 0x01;
    // Postes (SIEMPRE visibles): 0.25×1.5×0.25 en las dos aristas del
    // eje de extensión. El poste BAJO es la bisagra. Portón doble
    // contiguo: los postes se tocan en el borde = «centre pole» visual
    // (wiki Fence_Gate_2011: «visually there is a centre pole»).
    if axis == 0 {
        // Panel a lo largo de X: postes en los bordes x0 y x0+1.
        for px in [x0 + 0.125, x0 + 0.875] {
            push_box(
                verts,
                indices,
                vec3(px, y0 + 0.75, z0 + 0.5),
                (0.125, 0.75, 0.125),
                tile::FENCE,
                lf,
            );
        }
    } else {
        // Panel a lo largo de Z: postes en los bordes z0 y z0+1.
        for pz in [z0 + 0.125, z0 + 0.875] {
            push_box(
                verts,
                indices,
                vec3(x0 + 0.5, y0 + 0.75, pz),
                (0.125, 0.75, 0.125),
                tile::FENCE,
                lf,
            );
        }
    }
    // Travesaños: dos barras (y0+0.5 y y0+1.25) de 0.25 de alto ×
    // 0.125 de espesor. Cerrada: entre postes (eje). Abierta: giran
    // 90° sobre el poste bisagra y barreas al lado de vaivén.
    const BARS: [f32; 2] = [0.5, 1.25];
    for &by in &BARS {
        if !open {
            if axis == 0 {
                // Entre postes: x0+0.25..x0+0.75.
                push_box(
                    verts,
                    indices,
                    vec3(x0 + 0.5, y0 + by, z0 + 0.5),
                    (0.25, 0.125, 0.0625),
                    tile::FENCE_GATE,
                    lf,
                );
            } else {
                push_box(
                    verts,
                    indices,
                    vec3(x0 + 0.5, y0 + by, z0 + 0.5),
                    (0.0625, 0.125, 0.25),
                    tile::FENCE_GATE,
                    lf,
                );
            }
        } else if axis == 0 {
            // Abierta: perpendicular (fina en X en el poste bisagra),
            // del centro de la celda al borde de vaivén en Z.
            let bz = if swing == 1 { z0 + 0.75 } else { z0 + 0.25 };
            push_box(
                verts,
                indices,
                vec3(x0 + 0.125, y0 + by, bz),
                (0.0625, 0.125, 0.25),
                tile::FENCE_GATE,
                lf,
            );
        } else {
            let bx = if swing == 1 { x0 + 0.75 } else { x0 + 0.25 };
            push_box(
                verts,
                indices,
                vec3(bx, y0 + by, z0 + 0.125),
                (0.25, 0.125, 0.0625),
                tile::FENCE_GATE,
                lf,
            );
        }
    }
}

/// Rampa inclinada de `s` a `e` (ambos ya a la altura de la cama): cama
/// de balasto + dos tiras de acero a ±3/16 del eje, 1/64 por encima de
/// la cama. `perp` = dirección perpendicular horizontal al eje de la
/// rampa.
fn push_ramp(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    s: Vec3,
    e: Vec3,
    perp: (f32, f32),
    bed: Color,
    steel: Color,
) {
    let (px, pz) = perp;
    let bw = 0.375; // semiancho de la cama (6/16).
    push_quad_dbl(
        verts,
        indices,
        [
            vec3(s.x - px * bw, s.y, s.z - pz * bw),
            vec3(e.x - px * bw, e.y, e.z - pz * bw),
            vec3(e.x + px * bw, e.y, e.z + pz * bw),
            vec3(s.x + px * bw, s.y, s.z + pz * bw),
        ],
        bed,
    );
    for sgn in [-1.0f32, 1.0] {
        let ox = px * 0.1875 * sgn;
        let oz = pz * 0.1875 * sgn;
        let w = 0.0625; // semiancho de la tira (1/16).
        let lift = 0.03125; // las tiras van 1/32 sobre la cama.
        push_quad_dbl(
            verts,
            indices,
            [
                vec3(s.x + ox - px * w, s.y + lift, s.z + oz - pz * w),
                vec3(e.x + ox - px * w, e.y + lift, e.z + oz - pz * w),
                vec3(e.x + ox + px * w, e.y + lift, e.z + oz + pz * w),
                vec3(s.x + ox + px * w, s.y + lift, s.z + oz + pz * w),
            ],
            steel,
        );
    }
}

/// Geometría de un raíl colocado en (gx,gy,gz).
fn rail_geometry(
    world: &World,
    gx: i32,
    gy: i32,
    gz: i32,
    block: u8,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u16>,
    internal_sky: u8,
) {
    use crate::minecarts::{rail_shape, rev_dir, DIR_XZ};
    let shape = rail_shape(world, (gx, gy, gz));
    let powered = is_powered_rail(block);
    let detector = block == DETECTOR_RAIL;
    let lit = powered && world.rs.rails_lit.contains(&(gx, gy, gz));
    let steel = if lit {
        RAIL_STEEL_LIT
    } else if powered {
        RAIL_STEEL_OFF
    } else {
        RAIL_STEEL
    };
    // Iluminación: la luz FINAL de la celda de encima (el raíl es plano
    // y se ve desde arriba; misma convención que el cable).
    let light = world.light_at(gx, gy + 1, gz, internal_sky);
    let lf = light_factor(light);
    let col = |base: [f32; 3]| Color::new(base[0] * lf, base[1] * lf, base[2] * lf, 1.0);

    let x0 = gx as f32;
    let y0 = gy as f32;
    let z0 = gz as f32;
    let cx = x0 + 0.5;
    let cz = z0 + 0.5;
    let y_bed = y0 + 0.03125;
    let y_steel = y0 + 0.0625;
    // Dirección perpendicular al brazo `d` (el eje del brazo es DIR_XZ).
    let perp = |d: usize| -> (f32, f32) {
        if DIR_XZ[d].0 != 0 {
            (0.0, 1.0)
        } else {
            (1.0, 0.0)
        }
    };

    // 1) Cama de balasto: quad completo de la celda.
    push_quad_dbl(
        verts,
        indices,
        [
            vec3(x0, y_bed, z0),
            vec3(x0 + 1.0, y_bed, z0),
            vec3(x0 + 1.0, y_bed, z0 + 1.0),
            vec3(x0, y_bed, z0 + 1.0),
        ],
        col(RAIL_BED),
    );

    if !shape.any() {
        // Raíl aislado: cuadro central de acero (como el cable aislado).
        let s = 0.1875;
        push_quad_dbl(
            verts,
            indices,
            [
                vec3(cx - s, y_steel, cz - s),
                vec3(cx + s, y_steel, cz - s),
                vec3(cx + s, y_steel, cz + s),
                vec3(cx - s, y_steel, cz + s),
            ],
            col(steel),
        );
    }

    // 2) Brazos horizontales: traviesas de madera + dos tiras de acero.
    for d in 0..4 {
        if !shape.horiz[d] {
            continue;
        }
        let (dx, dz) = DIR_XZ[d];
        let (px, pz) = perp(d);
        let (afx, afz) = (dx as f32, dz as f32);
        // Traviesas a 1/3 y 2/3 del brazo (perpendiculares al eje).
        for t in [0.35f32, 0.75] {
            let sx = cx + afx * t;
            let sz = cz + afz * t;
            let hl = 0.3125; // semilargo perpendicular (5/16).
            let hw = 0.0625; // semiancho a lo largo del brazo (1/16).
            push_quad_dbl(
                verts,
                indices,
                [
                    vec3(sx - px * hl - afx * hw, y_bed + 0.015625, sz - pz * hl - afz * hw),
                    vec3(sx + px * hl - afx * hw, y_bed + 0.015625, sz + pz * hl - afz * hw),
                    vec3(sx + px * hl + afx * hw, y_bed + 0.015625, sz + pz * hl + afz * hw),
                    vec3(sx - px * hl + afx * hw, y_bed + 0.015625, sz - pz * hl + afz * hw),
                ],
                col(RAIL_SLEEPER),
            );
        }
        // Tiras de acero: del centro al borde, a ±3/16 del eje.
        for sgn in [-1.0f32, 1.0] {
            let ox = px * 0.1875 * sgn;
            let oz = pz * 0.1875 * sgn;
            let w = 0.0625;
            push_quad_dbl(
                verts,
                indices,
                [
                    vec3(cx + ox - px * w, y_steel, cz + oz - pz * w),
                    vec3(cx + ox + afx * 0.5 - px * w, y_steel, cz + oz + afz * 0.5 - pz * w),
                    vec3(cx + ox + afx * 0.5 + px * w, y_steel, cz + oz + afz * 0.5 + pz * w),
                    vec3(cx + ox + px * w, y_steel, cz + oz + pz * w),
                ],
                col(steel),
            );
        }
    }

    // 3) Pendientes: rampas 45° (ver cabecera de la sección).
    for d in 0..4 {
        let (dx, dz) = DIR_XZ[d];
        let (px, pz) = perp(d);
        let (afx, afz) = (dx as f32, dz as f32);
        // Rampas SUBIENDO hacia d.
        if shape.up[d] {
            // Inicio: el borde opuesto a y−0.5 si la rampa continúa
            // desde ahí; si no, el centro de la celda.
            let start = if shape.down[rev_dir(d)] {
                vec3(cx - afx * 0.5, y0 - 0.5 + 0.0625, cz - afz * 0.5)
            } else {
                vec3(cx, y0 + 0.0625, cz)
            };
            let end = vec3(cx + afx * 0.5, y0 + 1.0 + 0.0625, cz + afz * 0.5);
            push_ramp(verts, indices, start, end, (px, pz), col(RAIL_BED), col(steel));
        }
        // Rampas BAJANDO hacia d: solo si la subida opuesta NO la dibujó
        // ya (up[rev(d)] es la MISMA rampa vista al revés).
        if shape.down[d] && !shape.up[rev_dir(d)] {
            let start = vec3(cx, y0 + 0.0625, cz);
            let end = vec3(cx + afx * 0.5, y0 - 1.0 + 0.0625, cz + afz * 0.5);
            push_ramp(verts, indices, start, end, (px, pz), col(RAIL_BED), col(steel));
        }
    }

    // 4) Placa central del detector (wiki Detector Rail): caja elevada
    // en el centro que el raíl rodea.
    if detector {
        let ph = 0.25;
        let y_top = y0 + 0.125;
        let y_bot = y0 + 0.0625;
        let pc = col(RAIL_PLATE);
        // Cara superior.
        push_quad_dbl(
            verts,
            indices,
            [
                vec3(cx - ph, y_top, cz - ph),
                vec3(cx + ph, y_top, cz - ph),
                vec3(cx + ph, y_top, cz + ph),
                vec3(cx - ph, y_top, cz + ph),
            ],
            pc,
        );
        // Los cuatro lados (dobles: visibles desde fuera y desde dentro).
        push_quad_dbl(
            verts,
            indices,
            [
                vec3(cx - ph, y_bot, cz - ph),
                vec3(cx + ph, y_bot, cz - ph),
                vec3(cx + ph, y_top, cz - ph),
                vec3(cx - ph, y_top, cz - ph),
            ],
            pc,
        );
        push_quad_dbl(
            verts,
            indices,
            [
                vec3(cx - ph, y_bot, cz + ph),
                vec3(cx + ph, y_bot, cz + ph),
                vec3(cx + ph, y_top, cz + ph),
                vec3(cx - ph, y_top, cz + ph),
            ],
            pc,
        );
        push_quad_dbl(
            verts,
            indices,
            [
                vec3(cx - ph, y_bot, cz - ph),
                vec3(cx - ph, y_bot, cz + ph),
                vec3(cx - ph, y_top, cz + ph),
                vec3(cx - ph, y_top, cz - ph),
            ],
            pc,
        );
        push_quad_dbl(
            verts,
            indices,
            [
                vec3(cx + ph, y_bot, cz - ph),
                vec3(cx + ph, y_bot, cz + ph),
                vec3(cx + ph, y_top, cz + ph),
                vec3(cx + ph, y_top, cz - ph),
            ],
            pc,
        );
    }
}

/// Altura de la superficie del agua dentro de la celda (Fase 11). El agua
/// en flujo se representa ligeramente por debajo del borde superior del
/// bloque, como el agua de Minecraft (la textura de "Still Water" llenaba
/// la celda, pero la de "Flowing Water" mostraba la superficie baja); se
/// aplica a la cara superior y a los vértices altos de las caras
/// laterales cuando la celda de encima NO es agua.
pub const WATER_SURFACE: f32 = 0.875;

/// Geometría de los fluidos de un chunk: (vértices, índices) por malla.
/// Función pura (testeable sin OpenGL). Cada quad lleva DOBLE winding
/// (12 índices): el pipeline tiene backface culling activo y al nadar la
/// cámara está DENTRO del agua, por lo que las caras deben verse desde
/// ambos lados. La lava se mallaa como cubo completo; el agua rebaja la
/// superficie a [`WATER_SURFACE`].
pub fn fluid_chunk_geometry(
    world: &World,
    chunk_index: usize,
    internal_sky: u8,
) -> Vec<(Vec<Vertex>, Vec<u16>)> {
    let (cx, cz) = world.chunk_coords(chunk_index);
    let base_x = cx * CHUNK_SIZE as i32;
    let base_z = cz * CHUNK_SIZE as i32;

    let mut result: Vec<(Vec<Vertex>, Vec<u16>)> = Vec::new();
    let mut cur_verts: Vec<Vertex> = Vec::with_capacity(1024);
    let mut cur_indices: Vec<u16> = Vec::with_capacity(1536);

    for ly in 0..WORLD_HEIGHT {
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let gx = base_x + lx as i32;
                let gy = ly as i32;
                let gz = base_z + lz as i32;
                let block = world.get(gx, gy, gz);
                if !is_fluid(block) {
                    continue;
                }
                let water = is_water(block);
                // ¿La superficie de ESTA celda va rebajada? (agua cuyo
                // vecino de encima no es agua).
                let above = world.get(gx, gy + 1, gz);
                let surface_low = water && !is_water(above);

                for d in 0..6 {
                    let (nx, ny, nz) = DIR_NORMALS[d];
                    let neighbor = world.get(gx + nx, gy + ny, gz + nz);
                    if !face_visible(block, neighbor) {
                        continue;
                    }
                    let face = if ny > 0 {
                        FaceType::Top
                    } else if ny < 0 {
                        FaceType::Bottom
                    } else {
                        FaceType::Side
                    };
                    let tile = face_tile(block, face);
                    let (u0, v0, u1, v1) = tile_uv(tile);
                    // Misma iluminación que los bloques opacos: la luz
                    // FINAL de la celda que mira la cara.
                    let light = world.light_at(gx + nx, gy + ny, gz + nz, internal_sky);
                    let color = face_color(DIR_SHADE[d], light);

                    let base_idx = cur_verts.len() as u16;
                    for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
                        // Rebaje de la superficie: los vértices altos
                        // (dy == 1) de caras superior/laterales bajan a
                        // WATER_SURFACE cuando la celda de encima no es
                        // agua (la cara inferior, dy == 0, nunca baja).
                        let y = if surface_low && dy == 1 {
                            gy as f32 + WATER_SURFACE
                        } else {
                            (gy + dy as i32) as f32
                        };
                        let pos = vec3(
                            (gx + dx as i32) as f32,
                            y,
                            (gz + dz as i32) as f32,
                        );
                        let u = if fu == 0.0 { u0 } else { u1 };
                        let v = if fv == 0.0 { v0 } else { v1 };
                        cur_verts.push(Vertex::new2(pos, vec2(u, v), color));
                    }
                    // Doble winding: frontal + inverso (backface culling
                    // activo; el agua se ve desde dentro al nadar).
                    cur_indices.extend_from_slice(&[
                        base_idx,
                        base_idx + 1,
                        base_idx + 2,
                        base_idx,
                        base_idx + 2,
                        base_idx + 3,
                        base_idx + 2,
                        base_idx + 1,
                        base_idx,
                        base_idx + 3,
                        base_idx + 2,
                        base_idx,
                    ]);

                    if cur_verts.len() >= MAX_VERTS_PER_MESH {
                        // Partir la malla si crece demasiado (la textura se
                        // adjunta en `mesh_fluids`; aquí solo geometría).
                        result.push((
                            std::mem::take(&mut cur_verts),
                            std::mem::take(&mut cur_indices),
                        ));
                    }
                }
            }
        }
    }

    if !cur_verts.is_empty() {
        result.push((std::mem::take(&mut cur_verts), std::mem::take(&mut cur_indices)));
    }
    result
}

/// Mallado de fluidos de un chunk (Fase 11): envuelve
/// [`fluid_chunk_geometry`] adjuntando la textura del atlas. Se dibujan
/// DESPUÉS de todas las mallas opacas del mundo (ver `main::render`) para
/// que la transparencia se compose correctamente entre chunks.
pub fn mesh_fluids(
    world: &World,
    chunk_index: usize,
    atlas: &Texture2D,
    internal_sky: u8,
) -> Vec<Mesh> {
    fluid_chunk_geometry(world, chunk_index, internal_sky)
        .into_iter()
        .map(|(vertices, indices)| Mesh {
            vertices,
            indices,
            texture: Some(atlas.weak_clone()),
        })
        .collect()
}

/// Mini-cubo de un drop de bloque (wiki Item (entity): hitbox 0.25 bloques).
/// `center` es el centro de la caja; `size` su arista; `tiles` son
/// [top, side, bottom] (índices del atlas). Devuelve (vértices, índices) con
/// el mismo sombreado por dirección que el mallado de chunks. Función pura:
/// testeable sin OpenGL.
pub fn mini_cube(center: Vec3, size: f32, tiles: [usize; 3]) -> (Vec<Vertex>, Vec<u16>) {
    let mut verts: Vec<Vertex> = Vec::with_capacity(24);
    let mut indices: Vec<u16> = Vec::with_capacity(36);
    for d in 0..6 {
        let ny = DIR_NORMALS[d].1;
        let tile = if ny > 0 {
            tiles[0]
        } else if ny < 0 {
            tiles[2]
        } else {
            tiles[1]
        };
        let (u0, v0, u1, v1) = tile_uv(tile);
        let color = shade_color(DIR_SHADE[d]);
        let base_idx = verts.len() as u16;
        for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
            let pos = vec3(
                center.x + (dx as f32 - 0.5) * size,
                center.y + (dy as f32 - 0.5) * size,
                center.z + (dz as f32 - 0.5) * size,
            );
            let u = if fu == 0.0 { u0 } else { u1 };
            let v = if fv == 0.0 { v0 } else { v1 };
            verts.push(Vertex::new2(pos, vec2(u, v), color));
        }
        indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    }
    (verts, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_visible_rules() {
        // Aire siempre oculta -> se dibuja la cara.
        assert!(face_visible(STONE, AIR));
        // Bloque opaco junto a opaco -> no se dibuja.
        assert!(!face_visible(STONE, STONE));
        assert!(!face_visible(GRASS_BLOCK, DIRT));
        // Cristal junto a opaco -> se dibuja la cara del opaco (visible a través).
        assert!(face_visible(STONE, GLASS));
        // Cristal junto a cristal -> no.
        assert!(!face_visible(GLASS, GLASS));
        // Cristal junto a aire -> sí.
        assert!(face_visible(GLASS, AIR));
    }

    #[test]
    fn mini_cube_geometry() {
        let center = vec3(10.0, 20.0, 30.0);
        let size = 0.25;
        let tiles = [0, 1, 2];
        let (verts, indices) = mini_cube(center, size, tiles);
        // 6 caras × 4 vértices, 6 caras × 6 índices.
        assert_eq!(verts.len(), 24);
        assert_eq!(indices.len(), 36);
        // Todos los vértices dentro de la caja centrada.
        let half = size / 2.0 + 1e-4;
        for v in &verts {
            assert!((v.position.x - center.x).abs() <= half);
            assert!((v.position.y - center.y).abs() <= half);
            assert!((v.position.z - center.z).abs() <= half);
        }
        // Índices válidos.
        assert!(indices.iter().all(|&i| (i as usize) < 24));
    }

    #[test]
    fn corner_tables_well_formed() {
        for d in 0..6 {
            for &(dx, dy, dz, fu, fv) in &DIR_CORNERS[d] {
                assert!(dx <= 1 && dy <= 1 && dz <= 1);
                assert!(fu == 0.0 || fu == 1.0);
                assert!(fv == 0.0 || fv == 1.0);
            }
        }
    }

    #[test]
    fn ao_occlusion_and_vertex_baking_darken_corners() {
        // Lógica pura: ambos laterales cerrados dominan sobre el diagonal.
        assert_eq!(ao_occlusion(false, false, false), 0);
        assert_eq!(ao_occlusion(true, false, false), 1);
        assert_eq!(ao_occlusion(false, false, true), 1);
        assert_eq!(ao_occlusion(true, false, true), 2);
        assert_eq!(ao_occlusion(true, true, false), 3);
        assert_eq!(ao_factor(0), 1.0);
        assert!(ao_factor(3) < ao_factor(2) && ao_factor(2) < ao_factor(1));
        assert!(ao_factor(3) >= 0.5);

        // Muestra real sobre un mundo: la esquina de la cara superior del
        // bloque (96,60,96) con dos bloques opacos en la capa de aire
        // (97,61,96) y (96,61,97) queda cerrada; la opuesta queda abierta.
        let mut w = World::new(crate::world::WORLD_SEED);
        w.set_raw(96, 60, 96, STONE);
        w.set_raw(97, 61, 96, STONE);
        w.set_raw(96, 61, 97, STONE);
        // Cara +Y (d=2): normal (0,1,0); esquina (dx=1,dy=1,dz=1).
        let closed = vertex_ao(&w, 96, 60, 96, 0, 1, 0, 1, 1, 1);
        assert!((closed - ao_factor(3)).abs() < 1e-6, "esquina cerrada: {}", closed);
        // Esquina opuesta (dx=0,dz=0): vecinos de la capa y=61 al -X/-Z aire.
        let open = vertex_ao(&w, 96, 60, 96, 0, 1, 0, 0, 1, 0);
        assert!((open - 1.0).abs() < 1e-6, "esquina abierta: {}", open);
        assert!(closed < open, "la esquina cerrada debe oscurecer más");
    }

    #[test]
    fn wind_factor_marks_only_foliage_and_anchors_bases() {
        assert_eq!(wind_factor(STONE), 0.0);
        assert_eq!(wind_factor(DIRT), 0.0);
        assert_eq!(wind_factor(TALL_GRASS), 1.0);
        assert!(wind_factor(OAK_LEAVES) > 0.0 && wind_factor(OAK_LEAVES) < 0.5);
        assert!(wind_factor(ROSE) > 0.0 && wind_factor(DANDELION) > 0.0);
        assert!(is_wheat_crop(WHEAT_CROP_0) && wind_factor(WHEAT_CROP_0) > 0.0);
        assert!(wind_factor(SUGAR_CANE) > 0.0);
        assert_eq!(wind_factor(FIRE), 0.0, "el fuego no es vegetación");
        assert_eq!(wind_factor(BREWING_STAND), 0.0);
    }

    #[test]
    fn light_factor_is_monotonic_and_bounded() {
        // Fase 8: 8% de ambiente con luz 0 y 100% con luz 15.
        assert!((light_factor(0) - 0.08).abs() < 1e-6);
        assert!((light_factor(15) - 1.0).abs() < 1e-6);
        let mut prev = 0.0;
        for l in 0..=15u8 {
            let f = light_factor(l);
            assert!(f >= prev && f <= 1.0);
            prev = f;
        }
    }

    // --- Fase 11: mallado de fluidos ---

    #[test]
    fn fluid_face_visibility_rules() {
        // Agua-agua oculta (cualquier nivel par); lava-lava oculta.
        assert!(!face_visible(water_id(0), water_id(1)));
        assert!(!face_visible(water_id(3), water_id(5)));
        assert!(!face_visible(lava_id(0), lava_id(2)));
        // La frontera agua-lava queda oculta (la mezcla la resolverá).
        assert!(!face_visible(water_id(0), lava_id(0)));
        // Hacia aire: siempre visible.
        assert!(face_visible(water_id(0), AIR));
        assert!(face_visible(lava_id(0), AIR));
        // Hacia un sólido opaco: NO (la cara la dibuja el sólido; evitar
        // z-fighting coplanar).
        assert!(!face_visible(water_id(0), STONE));
        // Hacia vidrio (no opaco, no fluido): el agua se ve a través.
        assert!(face_visible(water_id(0), GLASS));
        // La cara de un bloque opaco hacia agua SÍ se dibuja (fondo del
        // océano visible bajo el agua).
        assert!(face_visible(STONE, water_id(0)));
    }

    #[test]
    fn fluid_geometry_single_airborne_cell() {
        // Una celda de agua flotando en el aire (y=50 está sobre el
        // terreno generado): 6 caras visibles, doble winding (12 índices
        // por quad) y superficie rebajada a WATER_SURFACE.
        let mut w = World::new(crate::world::WORLD_SEED);
        w.set_raw(96, 50, 96, water_id(0));
        let ci = 6 * crate::world::CHUNKS_X + 6; // chunk de (96, 96).
        let geos = fluid_chunk_geometry(&w, ci, 15);
        assert_eq!(geos.len(), 1);
        let (verts, indices) = &geos[0];
        assert_eq!(verts.len(), 24, "6 caras × 4 vértices");
        assert_eq!(indices.len(), 72, "6 caras × 12 índices (doble winding)");
        // Índices válidos.
        assert!(indices.iter().all(|&i| (i as usize) < verts.len()));
        // Superficie baja: la cara superior y los vértices altos de las
        // caras laterales están a y=50.875 (12 vértices); el resto a
        // y=50.0 (la cara inferior).
        let high = verts
            .iter()
            .filter(|v| (v.position.y - (50.0 + WATER_SURFACE)).abs() < 1e-4)
            .count();
        assert_eq!(high, 12, "4 (superior) + 8 (laterales altos)");
        let low = verts
            .iter()
            .filter(|v| (v.position.y - 50.0).abs() < 1e-4)
            .count();
        assert_eq!(low, 12, "cara inferior + bases laterales");
    }

    #[test]
    fn fluid_geometry_water_stack_hides_internal_faces() {
        // Dos células de agua apiladas: la cara superior de la inferior y
        // la inferior de la superior quedan ocultas (agua-agua). La
        // superficie rebajada solo en la celda de arriba.
        let mut w = World::new(crate::world::WORLD_SEED);
        w.set_raw(96, 50, 96, water_id(1));
        w.set_raw(96, 51, 96, water_id(1));
        let ci = 6 * crate::world::CHUNKS_X + 6;
        let geos = fluid_chunk_geometry(&w, ci, 15);
        let (verts, indices) = &geos[0];
        // 5 caras por celda (4 lados + fondo para la inferior; 4 lados +
        // superficie para la superior) = 10 caras.
        assert_eq!(verts.len(), 40);
        assert_eq!(indices.len(), 120);
        // Distribución de alturas: la celda inferior (y=50) no rebaja
        // (arriba hay agua): sus vértices quedan a 50.0 (12: fondo +
        // bases laterales) y a 51.0 (8: altos de los lados). La celda
        // superior (y=51) rebaja su superficie: 12 vértices a 51.875
        // (cara superior + altos de lados) y 8 a 51.0 (bases laterales).
        let at = |y: f32| verts.iter().filter(|v| (v.position.y - y).abs() < 1e-4).count();
        assert_eq!(at(51.0 + WATER_SURFACE), 12);
        assert_eq!(at(50.0 + WATER_SURFACE), 0, "la celda inferior no baja");
        assert_eq!(at(50.0), 12);
        assert_eq!(at(51.0), 16);
    }

    #[test]
    fn fluid_geometry_lava_is_full_cube() {
        // La lava NO rebaja la superficie (wiki Lava: opaca, se ve como
        // un cubo lleno): celda flotante = cubo completo.
        let mut w = World::new(crate::world::WORLD_SEED);
        w.set_raw(96, 50, 96, lava_id(0));
        let ci = 6 * crate::world::CHUNKS_X + 6;
        let geos = fluid_chunk_geometry(&w, ci, 15);
        let (verts, _) = &geos[0];
        assert_eq!(verts.len(), 24);
        // Sin vértices a 50.875; cubo completo: la cara superior (4) y
        // los vértices altos de las caras laterales (8) quedan a y=51.0.
        assert!(verts.iter().all(|v| (v.position.y - 50.0 - WATER_SURFACE).abs() > 1e-4));
        let top = verts.iter().filter(|v| (v.position.y - 51.0).abs() < 1e-4).count();
        assert_eq!(top, 12, "cara superior + altos de los lados");
    }

    // ---- Fase 16E: geometría de escaleras/losas (ROADMAP 16E §4) ----

    #[test]
    fn fase16e_slab_geometry_faces() {
        let w = World::new(crate::world::WORLD_SEED);
        // Losa inferior (variant 0) aislada en el aire (y=50): cara
        // exterior INFERIOR + cara interior SUPERIOR + 4 laterales =
        // 6 quads = 24 vértices / 36 índices.
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        slab_geometry(&w, 96, 50, 96, STONE_SLAB, 0, &mut verts, &mut indices, 15);
        assert_eq!(verts.len(), 24);
        assert_eq!(indices.len(), 36);
        assert!(indices.iter().all(|&i| (i as usize) < verts.len()));
        // Toda la geometría dentro de la caja de la celda.
        for v in &verts {
            assert!(
                (96.0..=97.0).contains(&v.position.x)
                    && (50.0..=50.5).contains(&v.position.y)
                    && (96.0..=97.0).contains(&v.position.z),
                "vértice fuera de la media celda: {:?}",
                v.position
            );
        }
        // La cara interior (y=50.5) existe SIEMPRE: 12 vértices (4 de
        // la cara superior + 2×4 bases altas de los laterales).
        let mid = verts.iter().filter(|v| (v.position.y - 50.5).abs() < 1e-4).count();
        assert_eq!(mid, 12);
        // Losa superior (variant 1): espejo — caja y 50.5..51.
        let mut verts2 = Vec::new();
        let mut indices2 = Vec::new();
        slab_geometry(&w, 96, 50, 96, STONE_SLAB, 1, &mut verts2, &mut indices2, 15);
        assert_eq!(verts2.len(), 24);
        for v in &verts2 {
            assert!((50.5..=51.0).contains(&v.position.y));
        }
        // Culling: losa inferior pegada a STONE por abajo y los 4
        // lados → solo la cara interior superior (1 quad = 4 vértices).
        let mut w2 = World::new(crate::world::WORLD_SEED);
        for (dx, dy, dz) in [(0, -1, 0), (-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1)] {
            w2.set_raw(96 + dx, 50 + dy, 96 + dz, STONE);
        }
        let mut verts3 = Vec::new();
        let mut indices3 = Vec::new();
        slab_geometry(&w2, 96, 50, 96, STONE_SLAB, 0, &mut verts3, &mut indices3, 15);
        assert_eq!(verts3.len(), 4, "solo la cara interior");
        assert!(verts3.iter().all(|v| (v.position.y - 50.5).abs() < 1e-4));
    }

    #[test]
    fn fase16e_stair_geometry_faces() {
        let w = World::new(crate::world::WORLD_SEED);
        // Escalera aislada (variant 0, mira +X): inferior + peldaño +
        // remate respaldo + respaldo + frente + 2 laterales en L
        // (2 quads cada uno) = 9 quads = 36 vértices / 54 índices.
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        stair_geometry(&w, 96, 50, 96, WOOD_STAIRS, 0, &mut verts, &mut indices, 15);
        assert_eq!(verts.len(), 36);
        assert_eq!(indices.len(), 54);
        assert!(indices.iter().all(|&i| (i as usize) < verts.len()));
        // Toda la geometría dentro de la caja de la celda.
        for v in &verts {
            assert!(
                (96.0..=97.0).contains(&v.position.x)
                    && (50.0..=51.0).contains(&v.position.y)
                    && (96.0..=97.0).contains(&v.position.z),
                "vértice fuera de la celda: {:?}",
                v.position
            );
        }
        // Planos clave: peldaño y remate a y=50.5; remate superior a
        // y=51.0; la base a y=50.0.
        let at = |y: f32| verts.iter().filter(|v| (v.position.y - y).abs() < 1e-4).count();
        assert!(at(50.0) >= 4, "cara inferior");
        assert!(at(50.5) >= 8, "peldaño + tiras laterales");
        assert!(at(51.0) >= 4, "remate del respaldo");
        // Las 4 orientaciones mallan sin pánico y con el MISMO número
        // de quads (9).
        for variant in 0..4u8 {
            let mut v = Vec::new();
            let mut i = Vec::new();
            stair_geometry(&w, 96, 50, 96, COBBLE_STAIRS, variant, &mut v, &mut i, 15);
            assert_eq!(v.len(), 36, "variant {}", variant);
            assert_eq!(i.len(), 54, "variant {}", variant);
            // El cuarto superior (respaldo) ocupa la mitad CONTRARIA
            // a la orientación: variant 0 → x 96..96.5; variant 2 →
            // z 96..96.5. Los vértices a y=51 quedan en esa mitad.
            let top_high_x: Vec<f32> = v
                .iter()
                .filter(|vt| (vt.position.y - 51.0).abs() < 1e-4)
                .map(|vt| vt.position.x)
                .collect();
            if variant == 0 {
                assert!(top_high_x.iter().all(|&x| x <= 96.5 + 1e-4));
            }
        }
        // Culling: escalera encerrada en STONE por abajo/atrás/lados →
        // solo el peldaño (mira el hueco propio, siempre visible).
        let mut w2 = World::new(crate::world::WORLD_SEED);
        for (dx, dy, dz) in [
            (0, -1, 0), // abajo
            (-1, 0, 0), // respaldo (−X para variant 0)
            (0, 0, -1), // lateral −Z
            (0, 0, 1),  // lateral +Z
        ] {
            w2.set_raw(96 + dx, 50 + dy, 96 + dz, STONE);
        }
        // (97,50,96) (+X, frente) y (96,51,96) (arriba) quedan AIR.
        let mut v = Vec::new();
        let mut i = Vec::new();
        stair_geometry(&w2, 96, 50, 96, WOOD_STAIRS, 0, &mut v, &mut i, 15);
        // Caras visibles: peldaño (1) + frente inferior (1) + remate
        // superior del respaldo (1, arriba AIR) = 3 quads = 12 vértices.
        assert_eq!(v.len(), 12);
    }

    #[test]
    fn fase16e_double_slab_has_no_special_geometry() {
        // Las losas dobles son CUBOS completos: no necesitan entrada
        // de variante y el pase genérico las mallaa (verificado por
        // propiedades en blocks.rs: solid + opaque + hardness 3.0).
        use crate::blocks::{def, is_slab_double, needs_variant};
        for id in [STONE_DOUBLE_SLAB, WOOD_DOUBLE_SLAB, COBBLE_DOUBLE_SLAB, STONE_BRICK_DOUBLE_SLAB] {
            assert!(is_slab_double(id));
            assert!(!needs_variant(id));
            assert!(def(id).opaque && def(id).solid);
        }
    }

    // --- Fase 20: geometría de valla de madera y panel de vidrio ---

    /// Rango [min, max] de las posiciones de los vértices en un eje.
    fn axis_range(verts: &[Vertex], axis: usize) -> (f32, f32) {
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for v in verts {
            let c = [v.position.x, v.position.y, v.position.z][axis];
            lo = lo.min(c);
            hi = hi.max(c);
        }
        (lo, hi)
    }

    /// Fase 20 (wiki Fence_2011; ROADMAP 20 §3.2): la valla de madera
    /// es un poste de 0.25 × 1.5 × 0.25 centrado + brazos horizontales
    /// a y+1.375 hacia CUALQUIER vecino no-aire (1.0: «connects to any
    /// block placed next to it»).
    #[test]
    fn fase20_wood_fence_geometry() {
        let mut w = World::new(crate::world::WORLD_SEED);
        let (gx, gy, gz) = (100, 50, 100); // sobre el terreno generado.
        // (a) Aislada: SOLO el poste — 1 caja = 24 vértices / 36
        //     índices; alto total 1.5 (pies y+0 hasta y+1.5).
        let mut v = Vec::new();
        let mut i = Vec::new();
        wood_fence_geometry(&w, gx, gy, gz, &mut v, &mut i, 15);
        assert_eq!(v.len(), 24, "poste aislado = 1 caja");
        assert_eq!(i.len(), 36);
        let (ylo, yhi) = axis_range(&v, 1);
        assert!((ylo - gy as f32).abs() < 1e-4 && (yhi - (gy as f32 + 1.5)).abs() < 1e-4);
        let (xlo, xhi) = axis_range(&v, 0);
        assert!((xlo - (gx as f32 + 0.375)).abs() < 1e-4);
        assert!((xhi - (gx as f32 + 0.625)).abs() < 1e-4, "poste 0.25 de ancho");
        // (b) Con un vecino SÓLIDO a +X: brazo extra hacia +X (la valla
        //     1.0 se conecta a CUALQUIER bloque, no sólo a vallas).
        w.set_raw(gx + 1, gy, gz, STONE);
        let mut v2 = Vec::new();
        let mut i2 = Vec::new();
        wood_fence_geometry(&w, gx, gy, gz, &mut v2, &mut i2, 15);
        assert_eq!(v2.len(), 48, "poste + 1 brazo = 2 cajas");
        // El brazo llega hasta el borde de la celda vecina (x+1.0).
        let (_, xhi2) = axis_range(&v2, 0);
        assert!((xhi2 - (gx as f32 + 1.0)).abs() < 1e-4);
        // El brazo vive en la franja alta (centro y+1.375, espesor
        // 0.25 → y+1.25..y+1.5).
        let (ylo2, _) = axis_range(&v2, 1);
        assert!(ylo2 < gy as f32 + 1.26, "el brazo está arriba");
    }

    /// Fase 20 (wiki Glass_Pane_2011; ROADMAP 20 §3.4): el panel
    /// genera losas finas de 1/16 según las conexiones con paneles
    /// ADYACENTES (en 1.0 sólo a paneles).
    #[test]
    fn fase20_pane_geometry() {
        let mut w = World::new(crate::world::WORLD_SEED);
        let (gx, gy, gz) = (100, 50, 100);
        let case = |w: &World, gx: i32, gy: i32, gz: i32| {
            let mut v = Vec::new();
            let mut i = Vec::new();
            pane_geometry(w, gx, gy, gz, &mut v, &mut i, 15);
            (v, i)
        };
        // (a) Sin conexiones: LAS DOS losas (cruce ┼ desde arriba).
        let (v, i) = case(&w, gx, gy, gz);
        assert_eq!(v.len(), 48, "┼ = 2 losas");
        assert_eq!(i.len(), 72);
        // Las dos losas cubren el véxel completo en sus ejes.
        let (xlo, xhi) = axis_range(&v, 0);
        let (zlo, zhi) = axis_range(&v, 2);
        assert!((xlo - gx as f32).abs() < 1e-4 && (xhi - (gx as f32 + 1.0)).abs() < 1e-4);
        assert!((zlo - gz as f32).abs() < 1e-4 && (zhi - (gz as f32 + 1.0)).abs() < 1e-4);
        // Espesor: ambas losas centradas (1/16 = 0.0625 → ±0.03125).
        let (ylo, yhi) = axis_range(&v, 1);
        assert!((ylo - (gy as f32)).abs() < 1e-4 && (yhi - (gy as f32 + 1.0)).abs() < 1e-4);
        // (b) Conexión sólo en X: losa PLANA X (24 vértices).
        w.set_raw(gx + 1, gy, gz, GLASS_PANE);
        let (v, _) = case(&w, gx, gy, gz);
        assert_eq!(v.len(), 24, "plana en X = 1 losa");
        let (xlo, xhi) = axis_range(&v, 0);
        assert!((xlo - gx as f32).abs() < 1e-4 && (xhi - (gx as f32 + 1.0)).abs() < 1e-4);
        let (zlo, zhi) = axis_range(&v, 2);
        assert!(
            (zlo - (gz as f32 + 0.5 - 0.031_25)).abs() < 1e-4
                && (zhi - (gz as f32 + 0.5 + 0.031_25)).abs() < 1e-4,
            "losa centrada y fina"
        );
        // (c) Conexión en los DOS ejes: las dos losas (┌).
        w.set_raw(gx, gy, gz + 1, GLASS_PANE);
        let (v, _) = case(&w, gx, gy, gz);
        assert_eq!(v.len(), 48, "┌ = 2 losas");
        // (d) Un vecino NO-panel (p.ej. STONE) NO conecta (1.0: los
        //     paneles sólo se conectan a paneles).
        let mut w2 = World::new(crate::world::WORLD_SEED);
        w2.set_raw(gx + 1, gy, gz, STONE);
        let (v, _) = case(&w2, gx, gy, gz);
        assert_eq!(v.len(), 48, "STONE no conecta → ┼");
    }

    /// Fase 21A (wiki Ladder_2011; ROADMAP 21A §3.4): la escalera es
    /// UNA caja FINA (espesor 1/8) pegada a la cara del soporte según
    /// la variante (0=+X, 1=−X, 2=+Z, 3=−Z — dirección HACIA el
    /// soporte).
    #[test]
    fn fase21a_ladder_geometry() {
        let w = World::new(crate::world::WORLD_SEED);
        let (gx, gy, gz) = (100, 50, 100);
        let case = |w: &World, gx: i32, gy: i32, gz: i32, variant: u8| {
            let mut v = Vec::new();
            let mut i = Vec::new();
            ladder_geometry(w, gx, gy, gz, variant, &mut v, &mut i, 15);
            (v, i)
        };
        const T: f32 = 0.125; // espesor 1/8.
        // Una caja = 24 vértices / 36 índices para TODAS las variantes.
        for variant in 0..4u8 {
            let (v, i) = case(&w, gx, gy, gz, variant);
            assert_eq!(v.len(), 24, "variant {} = 1 caja", variant);
            assert_eq!(i.len(), 36);
            let (xlo, xhi) = axis_range(&v, 0);
            let (ylo, yhi) = axis_range(&v, 1);
            let (zlo, zhi) = axis_range(&v, 2);
            // Y y el eje perpendicular siempre cubren el véxel completo.
            assert!((ylo - gy as f32).abs() < 1e-4 && (yhi - (gy as f32 + 1.0)).abs() < 1e-4);
            match variant {
                0 => {
                    // Soporte +X: panel fino en la cara +X.
                    assert!((xlo - (gx as f32 + 1.0 - T)).abs() < 1e-4);
                    assert!((xhi - (gx as f32 + 1.0)).abs() < 1e-4);
                    assert!((zlo - gz as f32).abs() < 1e-4 && (zhi - (gz as f32 + 1.0)).abs() < 1e-4);
                }
                1 => {
                    // Soporte −X: panel fino en la cara −X.
                    assert!((xlo - gx as f32).abs() < 1e-4);
                    assert!((xhi - (gx as f32 + T)).abs() < 1e-4);
                    assert!((zlo - gz as f32).abs() < 1e-4 && (zhi - (gz as f32 + 1.0)).abs() < 1e-4);
                }
                2 => {
                    // Soporte +Z: panel fino en la cara +Z.
                    assert!((xlo - gx as f32).abs() < 1e-4 && (xhi - (gx as f32 + 1.0)).abs() < 1e-4);
                    assert!((zlo - (gz as f32 + 1.0 - T)).abs() < 1e-4);
                    assert!((zhi - (gz as f32 + 1.0)).abs() < 1e-4);
                }
                _ => {
                    // Soporte −Z: panel fino en la cara −Z.
                    assert!((xlo - gx as f32).abs() < 1e-4 && (xhi - (gx as f32 + 1.0)).abs() < 1e-4);
                    assert!((zlo - gz as f32).abs() < 1e-4);
                    assert!((zhi - (gz as f32 + T)).abs() < 1e-4);
                }
            }
        }
        // Variantes fuera de rango se envuelven (% 4): 4 → 0, 5 → 1.
        let (v4, _) = case(&w, gx, gy, gz, 4);
        let (v0, _) = case(&w, gx, gy, gz, 0);
        assert_eq!(v4.len(), v0.len());
    }

    /// Fase 21B (wiki Trapdoor_2011 espesor 3/16; ROADMAP 21B §3.5): la
    /// trampilla es UNA caja FINA (T=0.1875) según la variante —
    /// cerrada pegada a la cara del soporte; abierta floor/ceiling =
    /// panel vertical sobre la arista de bisagra; abierta wall = panel
    /// perpendicular. Todas = 1 caja = 24 vértices / 36 índices.
    #[test]
    fn fase21b_trapdoor_geometry() {
        let w = World::new(crate::world::WORLD_SEED);
        let (gx, gy, gz) = (100, 50, 100);
        let case = |w: &World, gx: i32, gy: i32, gz: i32, variant: u8| {
            let mut v = Vec::new();
            let mut i = Vec::new();
            trapdoor_geometry(w, gx, gy, gz, variant, &mut v, &mut i, 15);
            (v, i)
        };
        const T: f32 = 0.1875; // 3/16.
        // (a) Cerrada: 1 caja en la cara del soporte.
        for (face, check) in [
            // (cara, verifica eje fino)
            (0u8, 1usize), // floor: fino en Y abajo.
            (1, 1),        // ceiling: fino en Y arriba.
            (2, 0),        // wall +X: fino en X.
            (3, 0),        // wall −X.
            (4, 2),        // wall +Z: fino en Z.
            (5, 2),        // wall −Z.
        ] {
            let (v, i) = case(&w, gx, gy, gz, face);
            assert_eq!(v.len(), 24, "cara {} cerrada = 1 caja", face);
            assert_eq!(i.len(), 36);
            let (lo, hi) = axis_range(&v, check);
            match face {
                0 => assert!((lo - gy as f32).abs() < 1e-4 && (hi - (gy as f32 + T)).abs() < 1e-4),
                1 => assert!((lo - (gy as f32 + 1.0 - T)).abs() < 1e-4 && (hi - (gy as f32 + 1.0)).abs() < 1e-4),
                2 => assert!((lo - (gx as f32 + 1.0 - T)).abs() < 1e-4 && (hi - (gx as f32 + 1.0)).abs() < 1e-4),
                3 => assert!((lo - gx as f32).abs() < 1e-4 && (hi - (gx as f32 + T)).abs() < 1e-4),
                4 => assert!((lo - (gz as f32 + 1.0 - T)).abs() < 1e-4 && (hi - (gz as f32 + 1.0)).abs() < 1e-4),
                _ => assert!((lo - gz as f32).abs() < 1e-4 && (hi - (gz as f32 + T)).abs() < 1e-4),
            }
        }
        // (b) Abierta floor (hinge 0=+X): panel VERTICAL de altura
        //     completa en la arista +X (fino en X, y/z completas).
        let (v, i) = case(&w, gx, gy, gz, 0x08);
        assert_eq!(v.len(), 24);
        assert_eq!(i.len(), 36);
        let (xlo, xhi) = axis_range(&v, 0);
        let (ylo, yhi) = axis_range(&v, 1);
        assert!((xlo - (gx as f32 + 1.0 - T)).abs() < 1e-4);
        assert!((xhi - (gx as f32 + 1.0)).abs() < 1e-4);
        assert!((ylo - gy as f32).abs() < 1e-4 && (yhi - (gy as f32 + 1.0)).abs() < 1e-4);
        // (c) Abierta wall +X (2|0x08): panel perpendicular (fino en Z)
        //     sobre la arista de bisagra (hinge 0=−Z → z0..z0+T).
        let (v, _) = case(&w, gx, gy, gz, 2 | 0x08);
        assert_eq!(v.len(), 24);
        let (zlo, zhi) = axis_range(&v, 2);
        assert!((zlo - gz as f32).abs() < 1e-4 && (zhi - (gz as f32 + T)).abs() < 1e-4);
        let (ylo, yhi) = axis_range(&v, 1);
        assert!((ylo - gy as f32).abs() < 1e-4 && (yhi - (gy as f32 + 1.0)).abs() < 1e-4);
    }

    /// Fase 21B (wiki Fence_Gate_2011; ROADMAP 21B §3.5): el portón es
    /// DOS postes (0.25×1.5×0.25, tile::FENCE) + DOS travesaños (0.25 de
    /// alto × 0.125, tile::FENCE_GATE) = 4 cajas = 96 vértices. Cerrada:
    /// travesaños entre postes (eje). Abierta: giran 90° sobre el poste
    /// bisagra hacia el lado de vaivén.
    #[test]
    fn fase21b_fence_gate_geometry() {
        let w = World::new(crate::world::WORLD_SEED);
        let (gx, gy, gz) = (100, 50, 100);
        let case = |w: &World, gx: i32, gy: i32, gz: i32, variant: u8| {
            let mut v = Vec::new();
            let mut i = Vec::new();
            fence_gate_geometry(w, gx, gy, gz, variant, &mut v, &mut i, 15);
            (v, i)
        };
        // (a) Cerrada eje X (variant 0): 4 cajas = 96 vértices. Postes
        //     en x0+0.125/x0+0.875 (0.25 de ancho), alto 1.5.
        let (v, i) = case(&w, gx, gy, gz, 0);
        assert_eq!(v.len(), 96, "portón cerrado = 4 cajas");
        assert_eq!(i.len(), 144);
        let (ylo, yhi) = axis_range(&v, 1);
        assert!((ylo - gy as f32).abs() < 1e-4 && (yhi - (gy as f32 + 1.5)).abs() < 1e-4);
        let (xlo, xhi) = axis_range(&v, 0);
        // Postes: x0..x0+0.25 y x0+0.75..x0+1 → rango total x0..x0+1.
        assert!((xlo - gx as f32).abs() < 1e-4 && (xhi - (gx as f32 + 1.0)).abs() < 1e-4);
        // (b) Cerrada eje Z (variant 1): postes en z0/z0+1.
        let (v, _) = case(&w, gx, gy, gz, 1);
        assert_eq!(v.len(), 96);
        let (zlo, zhi) = axis_range(&v, 2);
        assert!((zlo - gz as f32).abs() < 1e-4 && (zhi - (gz as f32 + 1.0)).abs() < 1e-4);
        // (c) Abierta eje X, swing 0 (−Z): los travesaños giran 90° —
        //     finos en X en el poste bisagra (x0+0.125), del centro al
        //     borde −Z (z0..z0+0.5). 4 cajas igualmente.
        let (v, _) = case(&w, gx, gy, gz, 0x04);
        assert_eq!(v.len(), 96, "portón abierto = 4 cajas");
        let (xlo, _) = axis_range(&v, 0);
        // El poste bisagra vive en x0..x0+0.25; los travesaños finos en
        // X centrados en x0+0.125 (x0+0.0625..x0+0.1875) ⊂ poste.
        assert!((xlo - gx as f32).abs() < 1e-4);
        let (zlo, _) = axis_range(&v, 2);
        // Travesaños hacia −Z: del centro (z0+0.5) al borde z0 → zlo=z0.
        assert!((zlo - gz as f32).abs() < 1e-4);
        // (d) Abierta eje X, swing 1 (+Z): travesaños hacia +Z (z0+0.5..
        //     z0+1) → zhi = z0+1.
        let (v, _) = case(&w, gx, gy, gz, 0x04 | 0x08);
        assert_eq!(v.len(), 96);
        let (_, zhi) = axis_range(&v, 2);
        assert!((zhi - (gz as f32 + 1.0)).abs() < 1e-4);
    }

    /// 17-dic-2026 (pedido del usuario): la antorcha es un palo fino con
    /// llama (caja de 4/16 × 12/16 × 4/16), no un cubo de bloque completo.
    #[test]
    fn torch_geometry_is_thin_stick_not_full_block() {
        let w = World::new(crate::world::WORLD_SEED);
        let (gx, gy, gz) = (100, 50, 100);
        for block in [TORCH, REDSTONE_TORCH_OFF, REDSTONE_TORCH_ON] {
            let mut v = Vec::new();
            let mut i = Vec::new();
            torch_geometry(&w, gx, gy, gz, block, &mut v, &mut i, 15);
            assert_eq!(v.len(), 48, "palo + llama = 2 cajas ({} vértices)", block);
            assert_eq!(i.len(), 72);
            let (xlo, xhi) = axis_range(&v, 0);
            let (ylo, yhi) = axis_range(&v, 1);
            let (zlo, zhi) = axis_range(&v, 2);
            assert!(
                (xhi - xlo - 0.25).abs() < 1e-4,
                "ancho 4/16 (era cubo 1.0): {}",
                xhi - xlo
            );
            assert!((zhi - zlo - 0.25).abs() < 1e-4, "fondo 4/16");
            assert!((ylo - gy as f32).abs() < 1e-4, "apoyada en el suelo");
            assert!(
                (yhi - (gy as f32 + 0.75)).abs() < 1e-4,
                "alto 12/16: {}",
                yhi - ylo
            );
            // Centrada en la celda y con UV dentro del tile de la antorcha.
            assert!((xlo + xhi) / 2.0 - (gx as f32 + 0.5) < 1e-4);
            let uv_tile = if block == REDSTONE_TORCH_ON {
                tile::RS_TORCH_ON
            } else if block == REDSTONE_TORCH_OFF {
                tile::RS_TORCH_OFF
            } else {
                tile::TORCH
            };
            let (u0, v0, u1, v1) = tile_uv(uv_tile);
            assert!(v.iter().any(|vt| vt.uv.x > u0 && vt.uv.x < u1));
            assert!(v.iter().all(|vt| vt.uv.y >= v0 - 1e-5 && vt.uv.y <= v1 + 1e-5));
        }
    }

    /// 17-dic-2026 (pedido del usuario): la puerta es un panel fino de
    /// 3/16 visible CERRADA y ABIERTA (girada 90°), y ocupa dos celdas con
    /// tiles DOOR_BOTTOM/DOOR_TOP. Antes la abierta se saltaba (desaparecía)
    /// y la cerrada era un cubo completo.
    #[test]
    fn door_geometry_closed_and_open_are_visible_thin_panels() {
        let w = World::new(crate::world::WORLD_SEED);
        let (gx, gy, gz) = (100, 50, 100);
        let build = |block: u8, variant: u8| {
            let mut v = Vec::new();
            let mut i = Vec::new();
            door_geometry(&w, gx, gy, gz, block, variant, &mut v, &mut i, 15);
            (v, i)
        };
        const T: f32 = 0.1875;
        // Cerrada, variante 0 (normal +X): delgada en X, ancho completo Z.
        let (v, i) = build(WOOD_DOOR_CLOSED_BOTTOM, 0);
        assert_eq!(v.len(), 24);
        assert_eq!(i.len(), 36);
        let (xlo, xhi) = axis_range(&v, 0);
        let (ylo, yhi) = axis_range(&v, 1);
        let (zlo, zhi) = axis_range(&v, 2);
        assert!((xhi - xlo - T).abs() < 1e-4, "grosor 3/16 en X: {}", xhi - xlo);
        assert!((zhi - zlo - 1.0).abs() < 1e-4, "ancho 1 en Z");
        assert!((ylo - gy as f32).abs() < 1e-4 && (yhi - (gy as f32 + 1.0)).abs() < 1e-4);
        // Cerrada, variante 2 (normal +Z): delgada en Z, ancho completo X.
        let (v, _) = build(WOOD_DOOR_CLOSED_TOP, 2);
        assert_eq!(v.len(), 24);
        let (xlo2, xhi2) = axis_range(&v, 0);
        let (zlo2, zhi2) = axis_range(&v, 2);
        assert!((xhi2 - xlo2 - 1.0).abs() < 1e-4);
        assert!((zhi2 - zlo2 - T).abs() < 1e-4);
        // ABIERTA (variant 0, bisagra 0): sigue teniendo geometría (NO
        // desaparece), gira 90° → delgada en Z, ancho X, y se APOYA EN EL
        // BORDE LATERAL (z = gz..gz+T), no centrada entre los dos bloques.
        let (v, _) = build(WOOD_DOOR_OPEN_BOTTOM, 0);
        assert_eq!(v.len(), 24, "la puerta abierta se dibuja");
        let (xlo3, xhi3) = axis_range(&v, 0);
        let (zlo3, zhi3) = axis_range(&v, 2);
        assert!((xhi3 - xlo3 - 1.0).abs() < 1e-4, "abierta: ancho completo X");
        assert!((zhi3 - zlo3 - T).abs() < 1e-4, "abierta: grosor 3/16 en Z");
        assert!((xlo3 - gx as f32).abs() < 1e-4);
        assert!((zlo3 - gz as f32).abs() < 1e-4, "abierta pegada al borde bajo Z: {}", zlo3);
        assert!((zhi3 - (gz as f32 + T)).abs() < 1e-4);
        assert!(zhi3 < gz as f32 + 0.5, "la hoja abierta deja libre el centro de la celda");
        // Bisagra alta (bit 2 = 1): la hoja abierta va al borde alto Z.
        let (vh, _) = build(WOOD_DOOR_OPEN_BOTTOM, 4);
        let (zhlo, zhhi) = axis_range(&vh, 2);
        assert!((zhlo - (gz as f32 + 1.0 - T)).abs() < 1e-4);
        assert!((zhhi - (gz as f32 + 1.0)).abs() < 1e-4);
        // Abierta con normal en Z (variant 2, bisagra 0): delgada en X,
        // pegada al borde bajo X; variante 6 (bisagra alta) al borde alto.
        let (vz, _) = build(WOOD_DOOR_OPEN_BOTTOM, 2);
        let (xzlo, xzhi) = axis_range(&vz, 0);
        let (zzlo, zzhi) = axis_range(&vz, 2);
        assert!((xzlo - gx as f32).abs() < 1e-4);
        assert!((xzhi - (gx as f32 + T)).abs() < 1e-4);
        assert!((zzhi - zzlo - 1.0).abs() < 1e-4);
        let (vz6, _) = build(WOOD_DOOR_OPEN_BOTTOM, 6);
        let (xzlo6, xzhi6) = axis_range(&vz6, 0);
        assert!((xzlo6 - (gx as f32 + 1.0 - T)).abs() < 1e-4);
        assert!((xzhi6 - (gx as f32 + 1.0)).abs() < 1e-4);
        // La mitad superior usa el mismo panel pero con el tile DOOR_TOP
        // (UV distinta a la inferior: DOOR_BOTTOM/TOP están en columnas
        // distintas del atlas).
        let (vb, _) = build(WOOD_DOOR_CLOSED_BOTTOM, 0);
        let (vt, _) = build(WOOD_DOOR_CLOSED_TOP, 0);
        assert!(
            (vb[0].uv.x - vt[0].uv.x).abs() > 0.01,
            "tiles distintos arriba/abajo: {} vs {}",
            vb[0].uv.x,
            vt[0].uv.x
        );
    }

    /// La puerta colocada con `needs_variant` conserva su variante al
    /// abrir/cerrar (los IDs closed/open son ambos is_door). También las
    /// celdas cerradas son sólidas pero NO opacas (panel fino: los vecinos
    /// deben dibujar sus caras alrededor).
    #[test]
    fn door_variant_and_opacity_rules() {
        use crate::blocks::{
            def, door_facing, door_hinge, door_variant_from_offsets,
            door_variant_from_offsets_with_hinge, door_variant_with_hinge, is_door,
            needs_variant, WOOD_DOOR_CLOSED_BOTTOM, WOOD_DOOR_CLOSED_TOP,
            WOOD_DOOR_OPEN_BOTTOM, WOOD_DOOR_OPEN_TOP,
        };
        for id in [
            WOOD_DOOR_CLOSED_BOTTOM,
            WOOD_DOOR_CLOSED_TOP,
            WOOD_DOOR_OPEN_BOTTOM,
            WOOD_DOOR_OPEN_TOP,
        ] {
            assert!(is_door(id));
            assert!(needs_variant(id), "la variante de puerta se conserva");
            assert!(!def(id).opaque, "panel fino: no oculta caras vecinas");
        }
        assert!(def(WOOD_DOOR_CLOSED_BOTTOM).solid);
        assert!(!def(WOOD_DOOR_OPEN_BOTTOM).solid);
        assert_eq!(door_facing(door_variant_from_offsets(1.0, 0.0)), 0);
        assert_eq!(door_facing(door_variant_from_offsets(-1.0, 0.0)), 1);
        assert_eq!(door_facing(door_variant_from_offsets(0.0, 1.0)), 2);
        assert_eq!(door_facing(door_variant_from_offsets(0.0, -1.0)), 3);
        assert_eq!(door_hinge(0), 0);
        assert_eq!(door_hinge(4), 1);
        assert_eq!(door_facing(7), 3, "el bit de bisagra no altera la orientación");
        assert_eq!(door_variant_with_hinge(2, 1), 6);
        // La bisagra al colocar va al lado contrario al desplazamiento
        // lateral del jugador (así la hoja abierta no queda en medio).
        let v_pos = door_variant_from_offsets_with_hinge(1.0, 0.4);
        assert_eq!(door_facing(v_pos), 0);
        assert_eq!(door_hinge(v_pos), 0);
        let v_neg = door_variant_from_offsets_with_hinge(1.0, -0.4);
        assert_eq!(door_facing(v_neg), 0);
        assert_eq!(door_hinge(v_neg), 1);
        // world.set conserva la variante al abrir/cerrar la puerta.
        let mut w = World::new(crate::world::WORLD_SEED);
        w.set(100, 50, 100, WOOD_DOOR_CLOSED_BOTTOM);
        w.set_variant(100, 50, 100, 2);
        w.set(100, 50, 100, WOOD_DOOR_OPEN_BOTTOM);
        assert_eq!(w.variant_at(100, 50, 100), 2, "variante conservada al abrir");
        w.set(100, 50, 100, WOOD_DOOR_CLOSED_BOTTOM);
        assert_eq!(w.variant_at(100, 50, 100), 2, "y al cerrar");
    }
}