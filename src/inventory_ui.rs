//! Pantalla de inventario (Fase 4 del roadmap; wiki Inventory): se abre con
//! la tecla E, muestra las 27 ranuras del inventario principal (3 filas de
//! 9) encima de la hotbar (9 ranuras), la pila que lleva el ratón y los
//! nombres de los ítems. El juego queda congelado mientras está abierta
//! (decisión de diseño: determinismo para tests; el juego original no
//! pausa, pero aquí la pausa hace el guion reproducible).
//!
//! La geometría de las ranuras es una función pura testeable sin OpenGL.

use macroquad::prelude::*;

use crate::crafting;
use crate::furnace::{FurnaceState, SMELT_TICKS, SLOT_OUTPUT};
use crate::creative::{self, CATEGORIES};
use crate::inventory::{HOTBAR_SLOTS, Slot, SLOTS};
use crate::player::GameMode;
use crate::items;
use crate::textures::{item_icon_rect, tile_pixel_rect};

/// Tamaño de ranura (px) y separación.
pub const INV_SLOT: f32 = 40.0;
pub const INV_GAP: f32 = 6.0;
/// Tamaño de la ranura de resultado de la fabricación (Fase 5).
pub const OUT_SLOT: f32 = 46.0;

/// Rectángulos de las 36 ranuras. Orden: 0..8 = hotbar (fila inferior),
/// 9..35 = inventario principal (3 filas de 9, de arriba abajo).
/// Devuelve (rects, área total) centrados en la pantalla.
pub fn inv_slot_rects(sw: f32, sh: f32) -> [Rect; SLOTS] {
    let cols = 9usize;
    let grid_w = cols as f32 * INV_SLOT + (cols - 1) as f32 * INV_GAP;
    let x0 = (sw - grid_w) / 2.0;
    // Fila hotbar pegada abajo (como la hotbar del HUD, pero más arriba).
    let hotbar_y = sh - INV_SLOT - 24.0;
    // El inventario principal empieza 14 px por encima de la hotbar.
    let main_bottom = hotbar_y - 14.0;
    let mut rects = [Rect {
        x: 0.0,
        y: 0.0,
        w: INV_SLOT,
        h: INV_SLOT,
    }; SLOTS];
    // Inventario principal: filas 0..2 (índices 9..35), de arriba abajo.
    for row in 0..3usize {
        let y = main_bottom - (3.0 - row as f32) * (INV_SLOT + INV_GAP) + INV_GAP;
        for col in 0..cols {
            rects[9 + row * cols + col] = Rect {
                x: x0 + col as f32 * (INV_SLOT + INV_GAP),
                y,
                w: INV_SLOT,
                h: INV_SLOT,
            };
        }
    }
    // Hotbar: índices 0..8.
    for col in 0..cols {
        rects[col] = Rect {
            x: x0 + col as f32 * (INV_SLOT + INV_GAP),
            y: hotbar_y,
            w: INV_SLOT,
            h: INV_SLOT,
        };
    }
    rects
}

/// ¿El punto (mx,my) está dentro del rectángulo `r`?
#[inline]
pub fn point_in_rect(mx: f32, my: f32, r: Rect) -> bool {
    mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h
}

/// Geometría de las ranuras de EQUIPO (Fase 16B; wiki Armor 2011):
/// columna vertical a la IZQUIERDA de la rejilla principal del
/// inventario — arriba→abajo: yelmo/cap, pechera/tunic, pildoras/
/// pants, botas (como las ranuras alrededor del muñeco vanilla).
/// Solo la pantalla de inventario las muestra (la mesa de trabajo no
/// tiene ranuras de armadura — vanilla). Función pura testeable sin
/// OpenGL.
pub fn armor_slot_rects(sw: f32, sh: f32) -> [Rect; 4] {
    let cols = 9.0f32;
    let grid_w = cols * INV_SLOT + (cols - 1.0) * INV_GAP; // 408
    let x0 = (sw - grid_w) / 2.0;
    let hotbar_y = sh - INV_SLOT - 24.0;
    let main_bottom = hotbar_y - 14.0;
    // Rejilla principal (3 filas): su borde superior y altura.
    let grid_top = main_bottom - 3.0 * (INV_SLOT + INV_GAP) + INV_GAP;
    let grid_h = 3.0 * INV_SLOT + 2.0 * INV_GAP; // 132
    let col_h = 4.0 * INV_SLOT + 3.0 * INV_GAP; // 178
    // Columna a la izquierda de la rejilla, centrada verticalmente.
    let x = x0 - 12.0 - INV_SLOT;
    let y0 = grid_top + (grid_h - col_h) / 2.0;
    let mut rects = [Rect {
        x: 0.0,
        y: 0.0,
        w: INV_SLOT,
        h: INV_SLOT,
    }; 4];
    for i in 0..4 {
        rects[i].x = x;
        rects[i].y = y0 + i as f32 * (INV_SLOT + INV_GAP);
    }
    rects
}

// ---------------------------------------------------------------------------
// Rejilla de fabricación (Fase 5; wiki Crafting). Geometría pura testeable.
// ---------------------------------------------------------------------------

/// Rejilla 2x2 de la pantalla de inventario + ranura de resultado.
/// Celdas en orden fila-mayor (índices 0..3 de `Boot::craft_grid`).
/// Corrección C8 (como el inventario de Java 1.0): la 2x2 se integra
/// ENCIMA de la mitad derecha de la rejilla principal del inventario
/// (alineada a su borde derecho) con el resultado a su derecha, en vez
/// de quedar anclada al borde derecho de la pantalla a ~220 px de la
/// rejilla. La etiqueta «Fabricación 2x2» va encima de las celdas.
pub fn inv_craft_layout(sw: f32, sh: f32) -> ([Rect; 4], Rect) {
    let gw = 2.0 * INV_SLOT + INV_GAP; // 86 px
    // Misma geometría que inv_slot_rects para alinear con la rejilla
    // principal (9 columnas) y su borde superior.
    let cols = 9.0f32;
    let grid_w = cols * INV_SLOT + (cols - 1.0) * INV_GAP; // 408 px
    let grid_x = (sw - grid_w) / 2.0 + grid_w - gw;
    let hotbar_y = sh - INV_SLOT - 24.0;
    let main_bottom = hotbar_y - 14.0;
    let main_top = main_bottom - 3.0 * (INV_SLOT + INV_GAP) + INV_GAP;
    // Dos filas de 2x2 + 14 px de margen sobre la rejilla principal
    // (a 1280x720: y = 404..490; la rejilla principal empieza en 510).
    let grid_y = main_top - 2.0 * (INV_SLOT + INV_GAP) - 14.0;
    let mut cells = [Rect {
        x: 0.0,
        y: 0.0,
        w: INV_SLOT,
        h: INV_SLOT,
    }; 4];
    for r in 0..2usize {
        for c in 0..2usize {
            cells[r * 2 + c] = Rect {
                x: grid_x + c as f32 * (INV_SLOT + INV_GAP),
                y: grid_y + r as f32 * (INV_SLOT + INV_GAP),
                w: INV_SLOT,
                h: INV_SLOT,
            };
        }
    }
    let out = Rect {
        x: grid_x + gw + 34.0,
        y: grid_y + (gw - OUT_SLOT) / 2.0,
        w: OUT_SLOT,
        h: OUT_SLOT,
    };
    (cells, out)
}

/// Rejilla 3x3 de la mesa de trabajo + ranura de resultado, centradas en
/// la zona superior (el inventario del jugador queda debajo, con
/// `inv_slot_rects`). Celdas en orden fila-mayor (índices 0..8).
pub fn table_craft_layout(sw: f32, sh: f32) -> ([Rect; 9], Rect) {
    let gw = 3.0 * INV_SLOT + 2.0 * INV_GAP; // 132 px
    let total = gw + 34.0 + OUT_SLOT;
    let x0 = (sw - total) / 2.0;
    // Zona superior (a 720 px de alto equivale a y=150); el inventario del
    // jugador queda debajo con `inv_slot_rects`.
    let y0 = sh / 2.0 - 210.0;
    let mut cells = [Rect {
        x: 0.0,
        y: 0.0,
        w: INV_SLOT,
        h: INV_SLOT,
    }; 9];
    for r in 0..3usize {
        for c in 0..3usize {
            cells[r * 3 + c] = Rect {
                x: x0 + c as f32 * (INV_SLOT + INV_GAP),
                y: y0 + r as f32 * (INV_SLOT + INV_GAP),
                w: INV_SLOT,
                h: INV_SLOT,
            };
        }
    }
    let out = Rect {
        x: x0 + gw + 34.0,
        y: y0 + (gw - OUT_SLOT) / 2.0,
        w: OUT_SLOT,
        h: OUT_SLOT,
    };
    (cells, out)
}

/// Dibuja el fondo de una ranura (rectángulo oscuro + borde claro).
fn draw_slot_rect(r: Rect) {
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.1, 0.12, 0.95));
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.4, 0.4, 0.45, 1.0));
}

/// Dibuja el icono + la cantidad de una ranura dentro de `r`.
fn draw_slot_content(boot: &crate::Boot, slot: Slot, r: Rect, icon_px: f32) {
    if slot.is_empty() {
        return;
    }
    draw_item_icon(&boot.atlas, &boot.item_icons, slot.item, r, icon_px);
    // Fase 15A (wiki Enchanting trivia): los ítems encantados llevan
    // un aura brillante ("glowing aura") — glint púrpura procedural.
    if slot.ench != 0 {
        draw_glint(r, icon_px);
    }
    draw_durability_bar(r, &slot);
    if slot.count > 1 {
        let t = slot.count.to_string();
        let tw = measure_text(&t, None, 16, 1.0).width;
        draw_text(
            &t,
            r.x + r.w - tw - 3.0,
            r.y + r.h - 4.0,
            16.0,
            WHITE,
        );
    }
}

/// Rectángulo de la barra de durabilidad de una herramienta (Fase 6; wiki
/// Durability): banda bajo el icono, proporcional a `dur/max`. Devuelve
/// None si no aplica (ítem que no es herramienta, o durabilidad intacta —
/// la wiki: "Unused items do not display a durability bar").
pub fn durability_bar_rect(r: Rect, dur: u16, max: u16) -> Option<Rect> {
    if max == 0 || dur >= max {
        return None;
    }
    let frac = (dur as f32 / max as f32).clamp(0.0, 1.0);
    Some(Rect {
        x: r.x + 2.0,
        y: r.y + r.h - 5.0,
        w: (r.w - 4.0) * frac,
        h: 3.0,
    })
}

/// Conversión HSV -> RGB (macroquad 0.4 no trae helper de HSV; h en vueltas).
fn hsv_color(h: f32, s: f32, v: f32) -> Color {
    let h = (h.fract() * 6.0).max(0.0);
    let sector = h as i32;
    let f = h - sector as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match sector {
        0 => Color::new(v, t, p, 1.0),
        1 => Color::new(q, v, p, 1.0),
        2 => Color::new(p, v, t, 1.0),
        3 => Color::new(p, q, v, 1.0),
        4 => Color::new(t, p, v, 1.0),
        _ => Color::new(v, p, q, 1.0),
    }
}

/// Color de la barra de durabilidad (wiki Durability: "changing color from
/// green to red" — verde -> amarillo -> naranja -> rojo al desgastarse).
pub fn durability_color(frac: f32) -> Color {
    // Matiz HSV: 0.33 (verde) con durabilidad plena -> 0 (rojo) al agotarse.
    hsv_color(0.33 * frac.clamp(0.0, 1.0), 0.9, 0.9)
}

/// Dibuja la barra de durabilidad de la ranura (si aplica). Compartido con
/// el HUD de la hotbar (main.rs).
pub fn draw_durability_bar(r: Rect, slot: &Slot) {
    // Fase 16B: la barra se muestra para TODO ítem con durabilidad
    // (wiki Durability 2011: herramientas, tijeras, sílex y acero, Bow
    // —Fase 16A— y armaduras): `shows_durability` = max_durability>0.
    if !items::shows_durability(slot.item) {
        return;
    }
    let max = items::max_durability(slot.item);
    if let Some(bar) = durability_bar_rect(r, slot.dur, max) {
        let frac = slot.dur as f32 / max as f32;
        draw_rectangle(bar.x, bar.y, bar.w, bar.h, durability_color(frac));
    }
}

/// Flecha de la rejilla al resultado (línea + cabeza de triángulo).
fn draw_craft_arrow(grid_right: f32, cy: f32, out_left: f32) {
    let c = Color::new(0.9, 0.9, 0.9, 0.9);
    draw_line(grid_right + 4.0, cy, out_left - 8.0, cy, 3.0, c);
    draw_triangle(
        vec2(out_left - 10.0, cy - 5.0),
        vec2(out_left - 10.0, cy + 5.0),
        vec2(out_left - 2.0, cy),
        c,
    );
}

/// Dibuja el área de fabricación: celdas de la rejilla + flecha + ranura
/// de resultado con previsualización de la receta (Fase 5).
fn draw_craft_area(boot: &crate::Boot, cells: &[Rect], out: Rect, grid: &[Slot], size: usize) {
    for (i, r) in cells.iter().enumerate() {
        draw_slot_rect(*r);
        draw_slot_content(boot, grid[i], *r, INV_SLOT - 10.0);
    }
    // Flecha (centro vertical de la rejilla -> centro del resultado).
    let cy = cells[0].y + (size as f32 * INV_SLOT + (size as f32 - 1.0) * INV_GAP) / 2.0;
    let grid_right = cells[0].x + size as f32 * INV_SLOT + (size as f32 - 1.0) * INV_GAP;
    draw_craft_arrow(grid_right, cy, out.x);
    // Ranura de resultado: previsualización si hay receta.
    draw_slot_rect(out);
    let recipes = crafting::recipes();
    if let Some(idx) = crafting::match_recipe(grid, size, &recipes) {
        let (item, count) = recipes[idx].result;
        draw_item_icon(&boot.atlas, &boot.item_icons, item, out, OUT_SLOT - 10.0);
        if count > 1 {
            let t = count.to_string();
            let tw = measure_text(&t, None, 16, 1.0).width;
            draw_text(
                &t,
                out.x + out.w - tw - 3.0,
                out.y + out.h - 4.0,
                16.0,
                WHITE,
            );
        }
        // Borde resaltado: hay algo que fabricar.
        draw_rectangle_lines(
            out.x - 2.0,
            out.y - 2.0,
            out.w + 4.0,
            out.h + 4.0,
            2.0,
            Color::new(1.0, 1.0, 1.0, 0.6),
        );
    }
}

/// Clics sobre el área de fabricación (Fase 5): las celdas de la rejilla
/// usan la misma mecánica de cursor que las ranuras del inventario; el clic
/// izquierdo en el resultado fabrica una vez y lo pone en el cursor.
fn handle_craft_area_clicks(boot: &mut crate::Boot, cells: &[Rect], out: Rect, size: usize) {
    let (mx, my) = mouse_position();
    for (i, r) in cells.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if is_mouse_button_pressed(MouseButton::Left) {
                crate::inventory::click_left_slot(
                    &mut boot.craft_grid,
                    &mut boot.inventory.cursor,
                    i,
                );
            } else if is_mouse_button_pressed(MouseButton::Right) {
                crate::inventory::click_right_slot(
                    &mut boot.craft_grid,
                    &mut boot.inventory.cursor,
                    i,
                );
            }
        }
    }
    if point_in_rect(mx, my, out) && is_mouse_button_pressed(MouseButton::Left) {
        craft_output_click(boot, size);
    }
}

/// Clic izquierdo en el resultado: fabrica una vez si hay receta y el
/// resultado cabe en el cursor (wiki: el resultado va al cursor; si el
/// cursor lleva otro ítem, no se puede coger). Las herramientas no se
/// apilan (wiki: "Stackable: No"): con una herramienta en el cursor no se
/// puede coger otra igual.
fn craft_output_click(boot: &mut crate::Boot, size: usize) {
    let recipes = crafting::recipes();
    let Some(idx) = crafting::match_recipe(&boot.craft_grid, size, &recipes) else {
        return;
    };
    let (item, count) = recipes[idx].result;
    let max = items::max_stack(item);
    // ¿Cabe el resultado en el cursor?
    {
        let cursor = &boot.inventory.cursor;
        if !cursor.is_empty()
            && !(cursor.item == item && (cursor.count as u16 + count as u16) <= max as u16)
        {
            return;
        }
    }
    // Consumir ingredientes y poner el resultado en el cursor (las
    // herramientas nacen con su durabilidad máxima; wiki Durability).
    crafting::craft_from_grid(&mut boot.craft_grid, size, &recipes);
    let cursor = &mut boot.inventory.cursor;
    if cursor.is_empty() {
        *cursor = Slot::of(item, count);
    } else {
        cursor.count += count;
    }
    // Fase 17D (wiki Achievement): fabricar dispara los logros de
    // receta (Benchmarking, Time to Strike!, Time to Mine!, Getting an
    // Upgrade, Hot Topic, Enchanter, Librarian — ROADMAP 17D §2). La
    // wiki 2011 dice «Craft a …»; el resultado nace en el cursor.
    boot.achv.on_craft(item);
    // Fase 18B (ROADMAP 18B §2; wiki Cake_2011: «After the cake is
    // crafted, the three milk buckets are replaced with empty
    // buckets»): fabricar un pastel devuelve 3 cubos vacíos al
    // inventario (el desborde se suelta a los pies).
    if item == items::CAKE {
        crate::cake_return_buckets(&mut boot.inventory, &mut boot.drops, boot.player.pos);
    }
}

/// Dibuja el icono de un ítem (bloque: tile lateral del atlas; ítem
/// no-bloque: sprite de la rejilla de iconos) dentro del rectángulo `r`.
pub fn draw_item_icon(
    atlas: &Texture2D,
    item_icons: &Texture2D,
    item: u16,
    r: Rect,
    icon_px: f32,
) {
    let cx = r.x + (r.w - icon_px) / 2.0;
    let cy = r.y + (r.h - icon_px) / 2.0;
    if let Some(bid) = items::to_block(item) {
        let tile = crate::blocks::def(bid).tiles[1];
        let (tx, ty, tw, th) = tile_pixel_rect(tile);
        draw_texture_ex(
            atlas,
            cx,
            cy,
            WHITE,
            DrawTextureParams {
                source: Some(Rect {
                    x: tx,
                    y: ty,
                    w: tw,
                    h: th,
                }),
                dest_size: Some(vec2(icon_px, icon_px)),
                ..Default::default()
            },
        );
    } else if let Some(icon) = items::icon_index(item) {
        let (tx, ty, tw, th) = item_icon_rect(icon);
        draw_texture_ex(
            item_icons,
            cx,
            cy,
            WHITE,
            DrawTextureParams {
                source: Some(Rect {
                    x: tx,
                    y: ty,
                    w: tw,
                    h: th,
                }),
                dest_size: Some(vec2(icon_px, icon_px)),
                ..Default::default()
            },
        );
    }
}

/// Dibuja las 36 ranuras del jugador (iconos + cantidades).
fn draw_player_slots(boot: &crate::Boot, rects: &[Rect; SLOTS]) {
    let inv = &boot.inventory;
    for (i, r) in rects.iter().enumerate() {
        draw_slot_rect(*r);
        draw_slot_content(boot, inv.get(i), *r, INV_SLOT - 10.0);
    }
}

/// Dibuja la pila que lleva el ratón (encima de todo).
fn draw_cursor_stack(boot: &crate::Boot) {
    let inv = &boot.inventory;
    if inv.cursor.is_empty() {
        return;
    }
    let (mx, my) = mouse_position();
    let icon_px = INV_SLOT - 10.0;
    let fake = Rect {
        x: mx - icon_px / 2.0,
        y: my - icon_px / 2.0,
        w: icon_px,
        h: icon_px,
    };
    draw_item_icon(&boot.atlas, &boot.item_icons, inv.cursor.item, fake, icon_px);
    draw_durability_bar(fake, &inv.cursor);
    if inv.cursor.count > 1 {
        let t = inv.cursor.count.to_string();
        draw_text(&t, mx + 8.0, my + 20.0, 16.0, WHITE);
    }
}

/// Dibuja la pantalla de inventario encima del mundo ya dibujado.
pub fn draw_inventory(boot: &crate::Boot) {
    if boot.player.mode == GameMode::Creative {
        draw_creative_inventory(boot);
        return;
    }
    let sw = screen_width();
    let sh = screen_height();
    // Oscurecer el fondo (como el menú de pausa).
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));

    // Título.
    let title = "Inventario";
    let tw = measure_text(title, None, 36, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, sh / 2.0 - 150.0, 36.0, WHITE);

    let rects = inv_slot_rects(sw, sh);
    draw_player_slots(boot, &rects);

    // Ranuras de equipo (Fase 16B; wiki Armor): columna a la izquierda
    // de la rejilla (yelmo/pechera/pildoras/botas).
    let arects = armor_slot_rects(sw, sh);
    draw_armor_slots(boot, &arects);

    // Borde de la ranura de hotbar seleccionada.
    if boot.slot < HOTBAR_SLOTS {
        let r = rects[boot.slot];
        draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, WHITE);
    }

    // Rejilla de fabricación 2x2 + resultado (Fase 5; wiki Crafting).
    let (cells, out) = inv_craft_layout(sw, sh);
    draw_craft_area(boot, &cells, out, &boot.craft_grid, 2);
    // Corrección C1: «Fabricación» con tilde (el resto de la UI las usa).
    let label = "Fabricación 2x2";
    let lw = measure_text(label, None, 17, 1.0).width;
    let grid_cx = cells[0].x + (2.0 * INV_SLOT + INV_GAP) / 2.0;
    draw_text(
        label,
        grid_cx - lw / 2.0,
        cells[0].y - 8.0,
        17.0,
        Color::new(0.96, 0.98, 1.0, 1.0),
    );

    // Nombre del ítem bajo el cursor (wiki: al pasar el ratón se ve el nombre).
    let (mx, my) = mouse_position();
    let inv = &boot.inventory;
    let mut hovered: Option<u16> = None;
    for (i, r) in rects.iter().enumerate() {
        if point_in_rect(mx, my, *r) && !inv.get(i).is_empty() {
            hovered = Some(inv.get(i).item);
        }
    }
    // Fase 16B: el nombre también se ve al pasar por las ranuras de
    // equipo (wiki Armor).
    if hovered.is_none() {
        for (i, r) in arects.iter().enumerate() {
            if point_in_rect(mx, my, *r) && !boot.player.armor[i].is_empty() {
                hovered = Some(boot.player.armor[i].item);
            }
        }
    }
    if let Some(item) = hovered.or(if !inv.cursor.is_empty() {
        Some(inv.cursor.item)
    } else {
        None
    }) {
        let name = items::name(item);
        let nw = measure_text(name, None, 20, 1.0).width;
        draw_text(name, (sw - nw) / 2.0, rects[0].y - 24.0, 20.0, WHITE);
    }

    // Pila que lleva el ratón (encima de todo).
    draw_cursor_stack(boot);

    // Ayuda.
    let hint = "Clic izq: coger/dejar/intercambiar · Clic der: mitad/1 unidad · E o Esc: cerrar";
    let hw = measure_text(hint, None, 16, 1.0).width;
    let hy = sh - 10.0;
    draw_rectangle((sw - hw) / 2.0 - 10.0, hy - 14.0, hw + 20.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(
        hint,
        (sw - hw) / 2.0,
        hy,
        16.0,
        Color::new(0.98, 0.99, 1.0, 1.0),
    );
}

/// Dibuja el inventario CREATIVO (mejora 1): catálogo con pestañas de
/// categorías, búsqueda por nombre, paginación, cursor y hotbar.
pub fn draw_creative_inventory(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    let lay = creative::layout(sw, sh);
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.72));

    // Título.
    let title = "Inventario creativo";
    let tw = measure_text(title, None, 36, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 38.0, 36.0, WHITE);

    // Cuadro de búsqueda.
    draw_rectangle(
        lay.search.x,
        lay.search.y,
        lay.search.w,
        lay.search.h,
        Color::new(0.12, 0.13, 0.16, 1.0),
    );
    let border = if boot.creative_search_focused {
        Color::new(0.55, 0.85, 1.0, 1.0)
    } else {
        Color::new(0.4, 0.4, 0.45, 1.0)
    };
    draw_rectangle_lines(
        lay.search.x,
        lay.search.y,
        lay.search.w,
        lay.search.h,
        2.0,
        border,
    );
    let (search_txt, search_col) = if boot.creative_search.is_empty() {
        if boot.creative_search_focused {
            ("|".to_string(), WHITE)
        } else {
            (
                "Buscar... (haz clic aquí para escribir)".to_string(),
                Color::new(0.82, 0.85, 0.92, 1.0),
            )
        }
    } else {
        (
            format!(
                "{}{}",
                boot.creative_search,
                if boot.creative_search_focused { "|" } else { "" }
            ),
            WHITE,
        )
    };
    draw_text(
        &search_txt,
        lay.search.x + 8.0,
        lay.search.y + 22.0,
        20.0,
        search_col,
    );

    // Pestañas de categorías.
    let active = boot
        .creative_category
        .min(CATEGORIES.len().saturating_sub(1));
    for (i, cat) in CATEGORIES.iter().enumerate() {
        let r = lay.tabs[i];
        let bg = if i == active {
            Color::new(0.30, 0.42, 0.55, 1.0)
        } else {
            Color::new(0.15, 0.16, 0.19, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        if i == active {
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, WHITE);
        }
        let label = cat.label();
        let lw = measure_text(label, None, 16, 1.0).width;
        draw_text(
            label,
            r.x + (r.w - lw) / 2.0,
            r.y + 21.0,
            16.0,
            WHITE,
        );
    }

    // Resultados filtrados y página acotada.
    let cat = CATEGORIES[active];
    let all = creative::filtered(cat, &boot.creative_search);
    let pages = creative::page_count(all.len());
    let page = boot.creative_page.min(pages - 1);
    let page_items = creative::page_items(cat, &boot.creative_search, page);

    for (i, r) in lay.grid.iter().enumerate() {
        draw_slot_rect(*r);
        if let Some(&item) = page_items.get(i) {
            draw_item_icon(&boot.atlas, &boot.item_icons, item, *r, INV_SLOT - 12.0);
        }
    }
    if page_items.is_empty() {
        let msg = "Sin resultados";
        let mw = measure_text(msg, None, 22, 1.0).width;
        draw_text(
            msg,
            (sw - mw) / 2.0,
            lay.grid_y + 130.0,
            24.0,
            Color::new(0.96, 0.97, 1.0, 1.0),
        );
    }

    // Flechas de paginación.
    for (r, label, enabled) in [
        (lay.prev, "<", page > 0),
        (lay.next, ">", page + 1 < pages),
    ] {
        let bg = if enabled {
            Color::new(0.2, 0.22, 0.26, 1.0)
        } else {
            Color::new(0.12, 0.12, 0.14, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, bg);
        let lw = measure_text(label, None, 28, 1.0).width;
        draw_text(
            label,
            r.x + (r.w - lw) / 2.0,
            r.y + 34.0,
            28.0,
            if enabled {
                WHITE
            } else {
                Color::new(0.5, 0.5, 0.5, 1.0)
            },
        );
    }
    let info = format!("Página {} / {} · {} ítems", page + 1, pages, all.len());
    let iw = measure_text(&info, None, 18, 1.0).width;
    draw_text(
        &info,
        (sw - iw) / 2.0,
        lay.page_y,
        18.0,
        Color::new(0.93, 0.96, 1.0, 1.0),
    );

    // Hotbar (9 ranuras inferiores) con la selección actual.
    for (i, r) in lay.hotbar.iter().enumerate() {
        draw_slot_rect(*r);
        draw_slot_content(boot, boot.inventory.get(i), *r, INV_SLOT - 10.0);
        if i == boot.slot {
            draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, WHITE);
        }
    }
    let hb = "Haz clic en un ítem del catálogo (pila completa) y luego en una ranura de la hotbar";
    let hw = measure_text(hb, None, 16, 1.0).width;
    draw_text(
        hb,
        (sw - hw) / 2.0,
        lay.hotbar_y - 12.0,
        16.0,
        Color::new(0.96, 0.98, 1.0, 1.0),
    );

    // Nombre del ítem bajo el ratón o del cursor.
    let (mx, my) = mouse_position();
    let mut hovered: Option<u16> = None;
    for (i, r) in lay.grid.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if let Some(&item) = page_items.get(i) {
                hovered = Some(item);
            }
        }
    }
    if hovered.is_none() {
        for (i, r) in lay.hotbar.iter().enumerate() {
            if point_in_rect(mx, my, *r) && !boot.inventory.get(i).is_empty() {
                hovered = Some(boot.inventory.get(i).item);
            }
        }
    }
    let shown = hovered.or(if !boot.inventory.cursor.is_empty() {
        Some(boot.inventory.cursor.item)
    } else {
        None
    });
    if let Some(item) = shown {
        let name = items::name(item);
        let nw = measure_text(name, None, 20, 1.0).width;
        draw_text(
            name,
            (sw - nw) / 2.0,
            lay.grid_y - 14.0,
            20.0,
            WHITE,
        );
    }

    draw_cursor_stack(boot);

    let hint = "Clic izq: coger pila · Clic der: coger 1 · Clic en hotbar: colocar/coger · E o Esc: cerrar";
    let hint_w = measure_text(hint, None, 16, 1.0).width;
    let hy = sh - 10.0;
    draw_rectangle((sw - hint_w) / 2.0 - 10.0, hy - 14.0, hint_w + 20.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(
        hint,
        (sw - hint_w) / 2.0,
        hy,
        16.0,
        Color::new(0.98, 0.99, 1.0, 1.0),
    );
}

/// Entrada del inventario creativo (mejora 1). Devuelve true si debe
/// cerrarse (E/Esc con la búsqueda sin foco). El catálogo es infinito:
/// cada clic entrega una pila completa (o 1 con clic derecho) al cursor.
pub fn handle_creative_input(boot: &mut crate::Boot) -> bool {
    let sw = screen_width();
    let sh = screen_height();
    let lay = creative::layout(sw, sh);

    // Teclado: si el cuadro de búsqueda tiene foco, las letras (incluida
    // la E) se escriben; Esc/Enter quitan el foco sin cerrar.
    if boot.creative_search_focused {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Enter) {
            boot.creative_search_focused = false;
        } else {
            if is_key_pressed(KeyCode::Backspace) {
                boot.creative_search.pop();
                boot.creative_page = 0;
            }
            while let Some(c) = get_char_pressed() {
                if (c.is_ascii_graphic() || c == ' ') && boot.creative_search.len() < 32 {
                    boot.creative_search.push(c.to_ascii_lowercase());
                    boot.creative_page = 0;
                }
            }
        }
    } else {
        if is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Escape) {
            return true;
        }
        // Teclas 1-9 seleccionan la hotbar (como en el inventario normal).
        for (i, key) in crate::NUM_KEYS.iter().enumerate() {
            if is_key_pressed(*key) && i < HOTBAR_SLOTS {
                boot.slot = i;
            }
        }
        // Rueda del ratón: cambiar de página.
        let wheel = mouse_wheel().1;
        if wheel != 0.0 {
            let all = creative::filtered(
                CATEGORIES[boot.creative_category.min(CATEGORIES.len() - 1)],
                &boot.creative_search,
            );
            let pages = creative::page_count(all.len());
            if wheel > 0.0 && boot.creative_page > 0 {
                boot.creative_page -= 1;
            } else if wheel < 0.0 && boot.creative_page + 1 < pages {
                boot.creative_page += 1;
            }
        }
        // Drenar caracteres tecleados sin foco (no deben acumularse).
        while get_char_pressed().is_some() {}
    }

    // Acotar categoría/página antes de procesar clics.
    let active = boot.creative_category.min(CATEGORIES.len() - 1);
    boot.creative_category = active;
    let cat = CATEGORIES[active];
    let all = creative::filtered(cat, &boot.creative_search);
    let pages = creative::page_count(all.len());
    if boot.creative_page >= pages {
        boot.creative_page = pages - 1;
    }
    let page = boot.creative_page;
    let page_items = creative::page_items(cat, &boot.creative_search, page);

    let (mx, my) = mouse_position();
    let left = is_mouse_button_pressed(MouseButton::Left);
    let right = is_mouse_button_pressed(MouseButton::Right);

    // Clic en el cuadro de búsqueda: foco. Clic en otra parte: quitar foco.
    if left || right {
        if point_in_rect(mx, my, lay.search) {
            boot.creative_search_focused = true;
            boot.creative_page = 0;
            return false;
        }
        boot.creative_search_focused = false;
    }

    if left || right {
        // Pestañas.
        for (i, r) in lay.tabs.iter().enumerate() {
            if point_in_rect(mx, my, *r) {
                boot.creative_category = i;
                boot.creative_page = 0;
                return false;
            }
        }
        // Paginación.
        if point_in_rect(mx, my, lay.prev) && boot.creative_page > 0 {
            boot.creative_page -= 1;
            return false;
        }
        if point_in_rect(mx, my, lay.next) && boot.creative_page + 1 < pages {
            boot.creative_page += 1;
            return false;
        }
        // Catálogo: entregar pila completa (izq) o 1 unidad (der) al cursor.
        for (i, r) in lay.grid.iter().enumerate() {
            if point_in_rect(mx, my, *r) {
                if let Some(&item) = page_items.get(i) {
                    let count = if right {
                        1
                    } else {
                        creative::catalog_stack_count(item)
                    };
                    boot.inventory.cursor = Slot {
                        item,
                        count,
                        dur: items::max_durability(item),
                        ench: 0,
                    };
                }
                return false;
            }
        }
        // Hotbar: coger/colocar/intercambiar con el cursor.
        for (i, r) in lay.hotbar.iter().enumerate() {
            if point_in_rect(mx, my, *r) && i < HOTBAR_SLOTS {
                if left {
                    boot.inventory.click_left(i);
                } else {
                    boot.inventory.click_right(i);
                }
                return false;
            }
        }
    }
    false
}

/// Dibuja la pantalla de la mesa de trabajo (Fase 5; wiki Crafting Table):
/// rejilla 3x3 + resultado arriba y el inventario del jugador debajo.
pub fn draw_crafting_table(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));

    // Título.
    let title = "Mesa de trabajo";
    let tw = measure_text(title, None, 36, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 70.0, 36.0, WHITE);

    // Rejilla 3x3 + resultado.
    let (cells, out) = table_craft_layout(sw, sh);
    draw_craft_area(boot, &cells, out, &boot.craft_grid, 3);

    // Inventario del jugador (mismas ranuras que la pantalla de inventario).
    let rects = inv_slot_rects(sw, sh);
    draw_player_slots(boot, &rects);
    if boot.slot < HOTBAR_SLOTS {
        let r = rects[boot.slot];
        draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, WHITE);
    }

    draw_cursor_stack(boot);

    // Ayuda.
    let hint = "Coloca ingredientes en la rejilla y clic en el resultado para fabricar · E o Esc: cerrar";
    let hw = measure_text(hint, None, 16, 1.0).width;
    let hy = sh - 10.0;
    draw_rectangle((sw - hw) / 2.0 - 10.0, hy - 14.0, hw + 20.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(
        hint,
        (sw - hw) / 2.0,
        hy,
        16.0,
        Color::new(0.98, 0.99, 1.0, 1.0),
    );
}

/// Dibuja las 4 ranuras de equipo (Fase 16B; wiki Armor) con sus
/// etiquetas a la izquierda. Compartido por la pantalla de inventario.
fn draw_armor_slots(boot: &crate::Boot, rects: &[Rect; 4]) {
    // Corrección C1: «Grebas» (término en español de Minecraft para las
    // piernas de la armadura; antes decía «Pildoras», que es «píldoras»).
    let labels = ["Yelmo", "Pechera", "Grebas", "Botas"];
    for (i, r) in rects.iter().enumerate() {
        draw_slot_rect(*r);
        draw_slot_content(boot, boot.player.armor[i], *r, INV_SLOT - 10.0);
        let lw = measure_text(labels[i], None, 16, 1.0).width;
        draw_text(
            labels[i],
            r.x - 8.0 - lw,
            r.y + r.h / 2.0 - 6.0,
            16.0,
            Color::new(0.96, 0.98, 1.0, 1.0),
        );
    }
}

/// Clic (izquierdo O derecho — la pieza es única, no hay mitades;
/// decisión documentada en ROADMAP 16B §7) en la ranura de equipo `i`:
/// - cursor vacío + pieza equipada → la recoge al cursor;
/// - cursor con la pieza QUE COINCIDE → intercambia (equipa la del
///   cursor; la antigua, si la hay, va al cursor);
/// - cursor con otro ítem → no hace nada (vanilla no lo permite).
pub(crate) fn click_armor_slot(boot: &mut crate::Boot, i: usize) {
    let cur = boot.inventory.cursor;
    if cur.is_empty() {
        let worn = boot.player.armor[i];
        if !worn.is_empty() {
            boot.inventory.cursor = worn;
            boot.player.armor[i] = Slot::EMPTY;
        }
    } else if let Some(old) = boot.player.equip_armor(i as u8, cur) {
        boot.inventory.cursor = old;
    }
}

/// Procesa la entrada de la pantalla de inventario. Devuelve true si la
/// pantalla debe cerrarse (E o Esc). Los clics gestionan las ranuras
/// (clic izq y clic der) y la rejilla de fabricación 2x2; el cursor se
/// devuelve al cerrar desde main.
pub fn handle_inventory_input(boot: &mut crate::Boot) -> bool {
    if boot.player.mode == GameMode::Creative {
        return handle_creative_input(boot);
    }
    let sw = screen_width();
    let sh = screen_height();
    if is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Escape) {
        return true;
    }
    // Teclas 1-9 también seleccionan la hotbar con el inventario abierto.
    for (i, key) in crate::NUM_KEYS.iter().enumerate() {
        if is_key_pressed(*key) && i < HOTBAR_SLOTS {
            boot.slot = i;
        }
    }

    let (mx, my) = mouse_position();
    let rects = inv_slot_rects(sw, sh);
    for (i, r) in rects.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if is_mouse_button_pressed(MouseButton::Left) {
                boot.inventory.click_left(i);
            } else if is_mouse_button_pressed(MouseButton::Right) {
                boot.inventory.click_right(i);
            }
        }
    }

    // Ranuras de equipo (Fase 16B; wiki Armor): clic para recoger o
    // intercambiar la pieza. La columna no se solapa con la rejilla.
    let arects = armor_slot_rects(sw, sh);
    for (i, r) in arects.iter().enumerate() {
        if point_in_rect(mx, my, *r)
            && (is_mouse_button_pressed(MouseButton::Left)
                || is_mouse_button_pressed(MouseButton::Right))
        {
            click_armor_slot(boot, i);
            break;
        }
    }

    // Rejilla de fabricación 2x2 + resultado (Fase 5).
    let (cells, out) = inv_craft_layout(sw, sh);
    handle_craft_area_clicks(boot, &cells, out, 2);
    false
}

/// Procesa la entrada de la mesa de trabajo (Fase 5). Devuelve true si la
/// pantalla debe cerrarse (E o Esc): el contenido de la rejilla se suelta
/// junto al jugador (comportamiento de Java 1.0; devolverlo al inventario
/// llegó en 1.12 — ver `close_crafting_screen` en main.rs).
pub fn handle_crafting_table_input(boot: &mut crate::Boot) -> bool {
    let sw = screen_width();
    let sh = screen_height();
    if is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Escape) {
        return true;
    }

    // Rejilla 3x3 + resultado.
    let (cells, out) = table_craft_layout(sw, sh);
    handle_craft_area_clicks(boot, &cells, out, 3);

    // Inventario del jugador (36 ranuras).
    let (mx, my) = mouse_position();
    let rects = inv_slot_rects(sw, sh);
    for (i, r) in rects.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if is_mouse_button_pressed(MouseButton::Left) {
                boot.inventory.click_left(i);
            } else if is_mouse_button_pressed(MouseButton::Right) {
                boot.inventory.click_right(i);
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Horno (Fase 7; wiki Furnace). Geometría pura + dibujo + entrada.
// ---------------------------------------------------------------------------

/// Geometría de la GUI del horno: entrada arriba a la izquierda,
/// combustible abajo (con la medida de la llama entre ambas), flecha de
/// progreso al centro y salida a la derecha (dispuesto como el horno de
/// Minecraft). Función pura testeable sin OpenGL. Devuelve
/// ([entrada, combustible, salida], medida-llama, flecha).
pub fn furnace_layout(sw: f32, sh: f32) -> ([Rect; 3], Rect, Rect) {
    // Ancho total: slot + hueco + flecha + hueco + salida = 144 px.
    let total_w = INV_SLOT + 12.0 + 34.0 + 12.0 + OUT_SLOT;
    let x0 = (sw - total_w) / 2.0;
    let y0 = sh / 2.0 - 200.0;
    let input = Rect { x: x0, y: y0, w: INV_SLOT, h: INV_SLOT };
    // Medida de la llama: banda estrecha entre entrada y combustible.
    let flame = Rect {
        x: x0 + (INV_SLOT - 20.0) / 2.0,
        y: y0 + INV_SLOT + 6.0,
        w: 20.0,
        h: 24.0,
    };
    let fuel = Rect {
        x: x0,
        y: y0 + INV_SLOT + 6.0 + 24.0 + 6.0,
        w: INV_SLOT,
        h: INV_SLOT,
    };
    // Centro vertical del panel (entrada..combustible).
    let cy = y0 + (INV_SLOT + 6.0 + 24.0 + 6.0 + INV_SLOT) / 2.0;
    let arrow = Rect {
        x: x0 + INV_SLOT + 12.0,
        y: cy - 7.0,
        w: 34.0,
        h: 14.0,
    };
    let output = Rect {
        x: x0 + INV_SLOT + 12.0 + 34.0 + 12.0,
        y: cy - OUT_SLOT / 2.0,
        w: OUT_SLOT,
        h: OUT_SLOT,
    };
    ([input, fuel, output], flame, arrow)
}

/// Clic sobre una ranura del horno (Fase 7). wiki Furnace: la ranura de
/// SALIDA solo se puede vaciar (clic izquierdo con el cursor vacío); no
/// admite ítems del cursor. Entrada y combustible usan la mecánica
/// estándar de cursor (clic izq coger/dejar/intercambiar, clic der
/// mitad/1 unidad).
fn furnace_slot_click(boot: &mut crate::Boot, pos: (i32, i32, i32), i: usize, right: bool) {
    if i == SLOT_OUTPUT && (right || !boot.inventory.cursor.is_empty()) {
        return;
    }
    let f = boot.furnaces.entry(pos).or_insert_with(FurnaceState::new);
    if right {
        crate::inventory::click_right_slot(&mut f.slots, &mut boot.inventory.cursor, i);
    } else {
        crate::inventory::click_left_slot(&mut f.slots, &mut boot.inventory.cursor, i);
    }
}

/// Dibuja la GUI del horno encima del mundo ya dibujado (Fase 7): panel
/// con entrada/combustible/salida, medida de la llama (quemadura
/// restante) y flecha de progreso (cook/200), más el inventario del
/// jugador debajo (como en Minecraft).
pub fn draw_furnace(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));

    // Título (corrección C2: en español, como el resto del cromo).
    let title = "Horno";
    let tw = measure_text(title, None, 36, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 70.0, 36.0, WHITE);

    let (slots, flame_r, arrow_r) = furnace_layout(sw, sh);
    let pos = boot.open_furnace.unwrap_or((0, 0, 0));
    let state = boot
        .furnaces
        .get(&pos)
        .copied()
        .unwrap_or_else(FurnaceState::new);

    // Panel de fondo.
    let px = slots[0].x - 8.0;
    let py = slots[0].y - 8.0;
    let pw = slots[2].x + slots[2].w + 8.0 - px;
    let ph = slots[1].y + slots[1].h + 8.0 - py;
    draw_rectangle(px, py, pw, ph, Color::new(0.14, 0.14, 0.16, 0.92));
    draw_rectangle_lines(px, py, pw, ph, 1.0, Color::new(0.4, 0.4, 0.45, 1.0));

    // Ranuras (entrada, combustible, salida).
    for (i, r) in slots.iter().enumerate() {
        draw_slot_rect(*r);
        let icon = if i == SLOT_OUTPUT { OUT_SLOT - 10.0 } else { INV_SLOT - 10.0 };
        draw_slot_content(boot, state.slots[i], *r, icon);
    }

    // Medida de la llama (wiki Furnace): se rellena de abajo arriba con
    // la quemadura RESTANTE del combustible en curso (burn/burn_max).
    draw_rectangle(
        flame_r.x,
        flame_r.y,
        flame_r.w,
        flame_r.h,
        Color::new(0.08, 0.08, 0.09, 0.95),
    );
    let frac = if state.burn_max > 0 {
        (state.burn as f32 / state.burn_max as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if frac > 0.0 {
        let fh = flame_r.h * frac;
        // Llama naranja con núcleo amarillo (pixel-art simple).
        draw_rectangle(
            flame_r.x + 3.0,
            flame_r.y + flame_r.h - fh,
            flame_r.w - 6.0,
            fh,
            Color::new(1.0, 0.55, 0.05, 1.0),
        );
        let ih = fh * 0.55;
        draw_rectangle(
            flame_r.x + flame_r.w / 2.0 - 3.0,
            flame_r.y + flame_r.h - ih,
            6.0,
            ih,
            Color::new(1.0, 0.9, 0.2, 1.0),
        );
    }
    draw_rectangle_lines(
        flame_r.x,
        flame_r.y,
        flame_r.w,
        flame_r.h,
        1.0,
        Color::new(0.4, 0.4, 0.45, 1.0),
    );

    // Flecha de progreso (wiki Furnace): se rellena de izquierda a
    // derecha con el progreso del ítem actual (cook/200).
    let shaft_y = arrow_r.y + arrow_r.h / 2.0 - 3.0;
    let shaft_w = arrow_r.w - 8.0;
    draw_rectangle(arrow_r.x, shaft_y, shaft_w, 6.0, Color::new(0.25, 0.25, 0.27, 1.0));
    draw_triangle(
        vec2(arrow_r.x + arrow_r.w - 9.0, arrow_r.y),
        vec2(arrow_r.x + arrow_r.w - 9.0, arrow_r.y + arrow_r.h),
        vec2(arrow_r.x + arrow_r.w, arrow_r.y + arrow_r.h / 2.0),
        Color::new(0.25, 0.25, 0.27, 1.0),
    );
    let cfrac = (state.cook as f32 / SMELT_TICKS as f32).clamp(0.0, 1.0);
    if cfrac > 0.0 {
        draw_rectangle(arrow_r.x, shaft_y, shaft_w * cfrac, 6.0, WHITE);
    }

    // Inventario del jugador debajo (como en Minecraft).
    let rects = inv_slot_rects(sw, sh);
    draw_player_slots(boot, &rects);
    if boot.slot < HOTBAR_SLOTS {
        let r = rects[boot.slot];
        draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, WHITE);
    }

    // Pila que lleva el ratón (encima de todo).
    draw_cursor_stack(boot);

    // Ayuda.
    // Corrección C2: nombres de ítem tal y como se muestran en el
    // inventario (Coal/Stick/Oak Planks), sin mezclar «Carbón/Palo» en
    // español con «Oak Planks» en inglés en la misma lista.
    let hint = "Entrada: qué fundir · Combustible: Coal/Stick/Oak Planks · Salida: resultado · E o Esc: cerrar";
    let hw = measure_text(hint, None, 16, 1.0).width;
    let hy = sh - 10.0;
    draw_rectangle((sw - hw) / 2.0 - 10.0, hy - 14.0, hw + 20.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(
        hint,
        (sw - hw) / 2.0,
        hy,
        16.0,
        Color::new(0.98, 0.99, 1.0, 1.0),
    );
}

/// Procesa la entrada de la GUI del horno (Fase 7). Devuelve true si debe
/// cerrarse (E o Esc): el contenido del horno PERMANECE en sus ranuras
/// (a diferencia de la rejilla de fabricación). Los clics gestionan las
/// ranuras del horno y el inventario del jugador.
pub fn handle_furnace_input(boot: &mut crate::Boot) -> bool {
    let sw = screen_width();
    let sh = screen_height();
    if is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Escape) {
        return true;
    }
    // Teclas 1-9 también seleccionan la hotbar (como en el inventario).
    for (i, key) in crate::NUM_KEYS.iter().enumerate() {
        if is_key_pressed(*key) && i < HOTBAR_SLOTS {
            boot.slot = i;
        }
    }

    let (slots, _, _) = furnace_layout(sw, sh);
    let (mx, my) = mouse_position();
    if let Some(pos) = boot.open_furnace {
        for (i, r) in slots.iter().enumerate() {
            if point_in_rect(mx, my, *r) {
                if is_mouse_button_pressed(MouseButton::Left) {
                    furnace_slot_click(boot, pos, i, false);
                } else if is_mouse_button_pressed(MouseButton::Right) {
                    furnace_slot_click(boot, pos, i, true);
                }
            }
        }
    }

    // Inventario del jugador debajo.
    let rects = inv_slot_rects(sw, sh);
    for (i, r) in rects.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if is_mouse_button_pressed(MouseButton::Left) {
                boot.inventory.click_left(i);
            } else if is_mouse_button_pressed(MouseButton::Right) {
                boot.inventory.click_right(i);
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Mesa de brewing (Fase 15B; wiki Brewing Stand). Geometría pura +
// dibujo + entrada. Wiki: "The Brewing Stand interface has 4 slots.
// The bottom 3 slots are for glass bottles (potions) ... The upper
// slot is used to brew an ingredient". Burbujas animadas a la
// izquierda de la flecha de progreso (derecha), como en vanilla.
// ---------------------------------------------------------------------------

/// Geometría de la GUI de la mesa de brewing: reactivo centrado arriba,
/// fila central con burbujas (izquierda) + flecha de progreso
/// (centro-derecha) y 3 botellas centradas abajo. Función pura
/// testeable sin OpenGL. Devuelve (reactivo, [botella0..2], flecha,
/// burbujas).
pub fn brewing_layout(sw: f32, sh: f32) -> (Rect, [Rect; 3], Rect, Rect) {
    let y0 = sh / 2.0 - 235.0;
    let ing = Rect {
        x: sw / 2.0 - INV_SLOT / 2.0,
        y: y0,
        w: INV_SLOT,
        h: INV_SLOT,
    };
    // Fila intermedia: burbujas a la izquierda, flecha al centro.
    let row_y = y0 + INV_SLOT + 12.0;
    let bubbles = Rect {
        x: sw / 2.0 - 52.0,
        y: row_y,
        w: 28.0,
        h: 20.0,
    };
    let arrow = Rect {
        x: sw / 2.0 - 14.0,
        y: row_y + 3.0,
        w: 44.0,
        h: 14.0,
    };
    // Fila de botellas: 3 ranuras centradas.
    let grid_w = 3.0 * INV_SLOT + 2.0 * INV_GAP;
    let by = row_y + 30.0;
    let mut bottles = [Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    }; 3];
    for i in 0..3 {
        bottles[i] = Rect {
            x: (sw - grid_w) / 2.0 + i as f32 * (INV_SLOT + INV_GAP),
            y: by,
            w: INV_SLOT,
            h: INV_SLOT,
        };
    }
    (ing, bottles, arrow, bubbles)
}

/// Clic sobre una ranura de la mesa de brewing (Fase 15B). Las 4 ranuras
/// usan la mecánica estándar de cursor (clic izq coger/dejar/
/// intercambiar, clic der mitad/1 unidad — mismo criterio que el
/// horno). `i`: 0 = reactivo, 1..3 = botellas. El estado se crea
/// perezosamente al primer clic (patrón cofre).
fn brew_slot_click(boot: &mut crate::Boot, pos: (i32, i32, i32), i: usize, right: bool) {
    let st = boot
        .brewing
        .entry(pos)
        .or_insert_with(crate::potions::BrewState::new);
    if right {
        if i == 0 {
            crate::inventory::click_right_slot(
                std::slice::from_mut(&mut st.ingredient),
                &mut boot.inventory.cursor,
                0,
            );
        } else {
            crate::inventory::click_right_slot(
                &mut st.bottles,
                &mut boot.inventory.cursor,
                i - 1,
            );
        }
    } else if i == 0 {
        crate::inventory::click_left_slot(
            std::slice::from_mut(&mut st.ingredient),
            &mut boot.inventory.cursor,
            0,
        );
    } else {
        crate::inventory::click_left_slot(
            &mut st.bottles,
            &mut boot.inventory.cursor,
            i - 1,
        );
    }
}

/// Dibuja la GUI de la mesa de brewing encima del mundo ya dibujado
/// (Fase 15B): reactivo arriba, burbujas animadas (suben y se desvanecen
/// con `boot.frame` mientras hay operación válida) + flecha de progreso
/// (progress/BREW_TICKS), 3 botellas abajo e inventario del jugador
/// debajo (patrón horno/cofre).
pub fn draw_brewing(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));

    // Título (corrección C2: en español, como el resto del cromo).
    let title = "Soporte de alquimia";
    let tw = measure_text(title, None, 36, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 70.0, 36.0, WHITE);

    let (ing_r, bottle_rs, arrow_r, bub_r) = brewing_layout(sw, sh);
    let pos = boot.open_brewing.unwrap_or((0, 0, 0));
    let state = boot
        .brewing
        .get(&pos)
        .cloned()
        .unwrap_or_else(crate::potions::BrewState::new);

    // Panel de fondo (cubre reactivo + fila central + botellas).
    let px = ing_r.x - 14.0;
    let py = ing_r.y - 8.0;
    let pw = 3.0 * INV_SLOT + 2.0 * INV_GAP + 28.0;
    let ph = bottle_rs[0].y + bottle_rs[0].h + 8.0 - py;
    draw_rectangle(px, py, pw, ph, Color::new(0.14, 0.14, 0.16, 0.92));
    draw_rectangle_lines(px, py, pw, ph, 1.0, Color::new(0.4, 0.4, 0.45, 1.0));

    // Reactivo + botellas.
    draw_slot_rect(ing_r);
    draw_slot_content(boot, state.ingredient, ing_r, INV_SLOT - 10.0);
    for (i, r) in bottle_rs.iter().enumerate() {
        draw_slot_rect(*r);
        draw_slot_content(boot, state.bottles[i], *r, INV_SLOT - 10.0);
    }

    // Burbujas animadas (wiki Brewing Stand: burbujas junto a la flecha
    // mientras destila). Suben con fase por índice y se desvanecen;
    // SOLO se dibujan con operación válida en curso (burbujas activas).
    let brewing_active = state.valid_count() > 0;
    for i in 0..3 {
        let phase = (boot.frame as u32 / 6 + i * 9) % 20;
        let frac = phase as f32 / 20.0;
        let bx = bub_r.x + 4.0 + i as f32 * 8.0;
        let by = bub_r.y + bub_r.h - 4.0 - frac * (bub_r.h - 8.0);
        let alpha = (1.0 - frac) * 0.85;
        let sz = 4.0;
        let c = if brewing_active {
            Color::new(0.75, 0.85, 1.0, alpha)
        } else {
            Color::new(0.55, 0.55, 0.6, alpha * 0.5)
        };
        draw_rectangle(bx, by, sz, sz, c);
    }

    // Flecha de progreso (wiki: la flecha se llena mientras destila;
    // se reinicia si se retira el reactivo — `BrewState::tick`).
    let shaft_y = arrow_r.y + arrow_r.h / 2.0 - 3.0;
    let shaft_w = arrow_r.w - 8.0;
    draw_rectangle(arrow_r.x, shaft_y, shaft_w, 6.0, Color::new(0.25, 0.25, 0.27, 1.0));
    draw_triangle(
        vec2(arrow_r.x + arrow_r.w - 9.0, arrow_r.y),
        vec2(arrow_r.x + arrow_r.w - 9.0, arrow_r.y + arrow_r.h),
        vec2(arrow_r.x + arrow_r.w, arrow_r.y + arrow_r.h / 2.0),
        Color::new(0.25, 0.25, 0.27, 1.0),
    );
    let pfrac = state.progress_pct() as f32 / 100.0;
    if pfrac > 0.0 {
        draw_rectangle(arrow_r.x, shaft_y, shaft_w * pfrac, 6.0, WHITE);
    }

    // Inventario del jugador debajo (patrón horno).
    let rects = inv_slot_rects(sw, sh);
    draw_player_slots(boot, &rects);
    if boot.slot < HOTBAR_SLOTS {
        let r = rects[boot.slot];
        draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, WHITE);
    }

    // Pila que lleva el ratón (encima de todo).
    draw_cursor_stack(boot);

    // Ayuda.
    let hint = "Arriba: reactivo · Abajo: 3 botellas · E o Esc: cerrar";
    let hw = measure_text(hint, None, 16, 1.0).width;
    let hy = sh - 10.0;
    draw_rectangle((sw - hw) / 2.0 - 10.0, hy - 14.0, hw + 20.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(
        hint,
        (sw - hw) / 2.0,
        hy,
        16.0,
        Color::new(0.98, 0.99, 1.0, 1.0),
    );
}

/// Procesa la entrada de la GUI de la mesa de brewing (Fase 15B).
/// Devuelve true si debe cerrarse (E o Esc): el contenido PERMANECE en
/// el registro (patrón horno — la mesa sigue destilando al cerrar).
pub fn handle_brewing_input(boot: &mut crate::Boot) -> bool {
    let sw = screen_width();
    let sh = screen_height();
    if is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Escape) {
        return true;
    }
    // Teclas 1-9 también seleccionan la hotbar (patrón horno).
    for (i, key) in crate::NUM_KEYS.iter().enumerate() {
        if is_key_pressed(*key) && i < HOTBAR_SLOTS {
            boot.slot = i;
        }
    }

    let (ing_r, bottle_rs, _, _) = brewing_layout(sw, sh);
    let (mx, my) = mouse_position();
    if let Some(pos) = boot.open_brewing {
        // i = 0 → reactivo; i = 1..3 → botellas.
        let rects: [Rect; 4] = [ing_r, bottle_rs[0], bottle_rs[1], bottle_rs[2]];
        for (i, r) in rects.iter().enumerate() {
            if point_in_rect(mx, my, *r) {
                if is_mouse_button_pressed(MouseButton::Left) {
                    brew_slot_click(boot, pos, i, false);
                } else if is_mouse_button_pressed(MouseButton::Right) {
                    brew_slot_click(boot, pos, i, true);
                }
            }
        }
    }

    // Inventario del jugador debajo.
    let rects = inv_slot_rects(sw, sh);
    for (i, r) in rects.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if is_mouse_button_pressed(MouseButton::Left) {
                boot.inventory.click_left(i);
            } else if is_mouse_button_pressed(MouseButton::Right) {
                boot.inventory.click_right(i);
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Cofre (Fase 12C; wiki Chest / Minecart with Chest). Geometría pura +
// dibujo + entrada. La MISMA GUI sirve al bloque Chest y a la vagoneta
// con cofre (wiki: "an interface the same as a Chest's").
// ---------------------------------------------------------------------------

/// Geometría de la GUI del cofre: rejilla de 27 ranuras (3 filas × 9,
/// orden fila-mayor como el inventario), centrada horizontalmente y
/// 24 px por encima del inventario del jugador. Función pura testeable
/// sin OpenGL.
pub fn chest_layout(sw: f32, sh: f32) -> [Rect; crate::chest::CHEST_SLOTS] {
    let cols = 9usize;
    let grid_w = cols as f32 * INV_SLOT + (cols - 1) as f32 * INV_GAP; // 396 px
    let grid_h = 3.0 * INV_SLOT + 2.0 * INV_GAP; // 132 px
    let x0 = (sw - grid_w) / 2.0;
    // El inventario del jugador empieza en sh-210 (fila 0 de
    // `inv_slot_rects`); la rejilla del cofre queda 24 px por encima.
    let y0 = sh - 210.0 - 24.0 - grid_h;
    let mut rects = [Rect {
        x: 0.0,
        y: 0.0,
        w: INV_SLOT,
        h: INV_SLOT,
    }; crate::chest::CHEST_SLOTS];
    for row in 0..3usize {
        for col in 0..cols {
            rects[row * cols + col] = Rect {
                x: x0 + col as f32 * (INV_SLOT + INV_GAP),
                y: y0 + row as f32 * (INV_SLOT + INV_GAP),
                w: INV_SLOT,
                h: INV_SLOT,
            };
        }
    }
    rects
}

/// Dibuja la GUI del cofre encima del mundo ya dibujado (Fase 12C):
/// rejilla de 27 ranuras (wiki Chest: "A single chest can store up to
/// 27 stacks of Items or Blocks") + inventario del jugador debajo +
/// pila del ratón. El título distingue el cofre suelto de la vagoneta
/// con cofre.
pub fn draw_chest(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));

    // Título.
    // Corrección C2: título del cofre en español («Minecart with Chest»
    // se mantiene porque es el nombre original del ítem).
    let title = match boot.open_chest {
        Some(crate::chest::ChestOpen::Cart(_)) => "Minecart with Chest",
        _ => "Cofre",
    };
    let tw = measure_text(title, None, 36, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 70.0, 36.0, WHITE);

    let slots = chest_layout(sw, sh);
    // Contenido del contenedor abierto (vacío si aún no existe).
    let contents: crate::chest::ChestSlots = match boot.open_chest {
        Some(crate::chest::ChestOpen::Block(pos)) => boot
            .chests
            .get(&pos)
            .copied()
            .unwrap_or_else(crate::chest::empty),
        Some(crate::chest::ChestOpen::Cart(cid)) => boot
            .carts
            .get(cid)
            .map(|c| c.chest_slots)
            .unwrap_or_else(crate::chest::empty),
        None => crate::chest::empty(),
    };

    // Panel de fondo.
    let px = slots[0].x - 8.0;
    let py = slots[0].y - 8.0;
    let pw = slots[8].x + slots[8].w + 8.0 - px;
    let ph = slots[26].y + slots[26].h + 8.0 - py;
    draw_rectangle(px, py, pw, ph, Color::new(0.14, 0.14, 0.16, 0.92));
    draw_rectangle_lines(px, py, pw, ph, 1.0, Color::new(0.4, 0.4, 0.45, 1.0));

    // Las 27 ranuras del cofre.
    for (i, r) in slots.iter().enumerate() {
        draw_slot_rect(*r);
        draw_slot_content(boot, contents[i], *r, INV_SLOT - 10.0);
    }

    // Inventario del jugador debajo (como en el horno).
    let rects = inv_slot_rects(sw, sh);
    draw_player_slots(boot, &rects);
    if boot.slot < HOTBAR_SLOTS {
        let r = rects[boot.slot];
        draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, WHITE);
    }

    // Pila que lleva el ratón (encima de todo).
    draw_cursor_stack(boot);

    // Ayuda.
    let hint = "Cofre: 27 ranuras · clic izq coger/dejar · clic der mitad/1 unidad · E o Esc: cerrar";
    let hw = measure_text(hint, None, 16, 1.0).width;
    let hy = sh - 10.0;
    draw_rectangle((sw - hw) / 2.0 - 10.0, hy - 14.0, hw + 20.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(
        hint,
        (sw - hw) / 2.0,
        hy,
        16.0,
        Color::new(0.98, 0.99, 1.0, 1.0),
    );
}

/// Procesa la entrada de la GUI del cofre (Fase 12C). Devuelve true si
/// debe cerrarse (E o Esc). Los clics gestionan las 27 ranuras del
/// contenedor abierto (mecánica estándar de cursor: clic izq
/// coger/dejar/intercambiar, clic der mitad/1 unidad — wiki Chest) y el
/// inventario del jugador. El contenido PERMANECE en el contenedor al
/// cerrar (como el horno).
pub fn handle_chest_input(boot: &mut crate::Boot) -> bool {
    let sw = screen_width();
    let sh = screen_height();
    if is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Escape) {
        return true;
    }
    // Teclas 1-9 también seleccionan la hotbar (como en el inventario).
    for (i, key) in crate::NUM_KEYS.iter().enumerate() {
        if is_key_pressed(*key) && i < HOTBAR_SLOTS {
            boot.slot = i;
        }
    }

    let slots = chest_layout(sw, sh);
    let (mx, my) = mouse_position();
    if boot.open_chest.is_some() {
        for (i, r) in slots.iter().enumerate() {
            if !point_in_rect(mx, my, *r) {
                continue;
            }
            let right = if is_mouse_button_pressed(MouseButton::Left) {
                false
            } else if is_mouse_button_pressed(MouseButton::Right) {
                true
            } else {
                continue;
            };
            match boot.open_chest.unwrap() {
                crate::chest::ChestOpen::Block(pos) => {
                    // El contenedor se crea al primer clic (perezoso).
                    let c = boot
                        .chests
                        .entry(pos)
                        .or_insert_with(crate::chest::empty);
                    if right {
                        crate::inventory::click_right_slot(c, &mut boot.inventory.cursor, i);
                    } else {
                        crate::inventory::click_left_slot(c, &mut boot.inventory.cursor, i);
                    }
                }
                crate::chest::ChestOpen::Cart(cid) => {
                    if let Some(ci) = boot.carts.find(cid) {
                        let c = &mut boot.carts.carts[ci].chest_slots;
                        if right {
                            crate::inventory::click_right_slot(c, &mut boot.inventory.cursor, i);
                        } else {
                            crate::inventory::click_left_slot(c, &mut boot.inventory.cursor, i);
                        }
                    }
                }
            }
        }
    }

    // Inventario del jugador debajo.
    let rects = inv_slot_rects(sw, sh);
    for (i, r) in rects.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if is_mouse_button_pressed(MouseButton::Left) {
                boot.inventory.click_left(i);
            } else if is_mouse_button_pressed(MouseButton::Right) {
                boot.inventory.click_right(i);
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Mesa de encantamiento (Fase 15A; wiki Enchanting). Geometría pura +
// dibujo + entrada. Wiki: "right-click on it and drag an enchantable
// item from your inventory onto the square under the book icon. Three
// randomly chosen enchantments will appear on the menu on the right."
// ---------------------------------------------------------------------------

/// Geometría de la GUI de la mesa de encantamiento: ranura de ítem a la
/// izquierda (centrada verticalmente) y 3 filas de opciones a la
/// derecha (clicables). Corrección B6: filas más anchas (300 px, panel
/// centrado) y el rótulo «Bookshelves» va ENCIMA del panel, no dentro
/// de la primera fila. Función pura testeable sin OpenGL.
pub fn enchant_layout(sw: f32, sh: f32) -> (Rect, [Rect; 3]) {
    let opt_w = 300.0;
    let opt_h = 34.0;
    let gap = 8.0;
    let cols_h = 3.0 * opt_h + 2.0 * gap; // 118 px.
    let y0 = sh / 2.0 - 210.0;
    // Panel centrado: padding 10 + ranura 46 + hueco 16 + opciones 300 +
    // padding 10 = 382 px de ancho.
    let px = sw / 2.0 - 191.0;
    let item = Rect {
        x: px + 10.0,
        y: y0 + (cols_h - OUT_SLOT) / 2.0,
        w: OUT_SLOT,
        h: OUT_SLOT,
    };
    let opts_x = item.x + OUT_SLOT + 16.0;
    let mut opts = [Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    }; 3];
    for i in 0..3 {
        opts[i] = Rect {
            x: opts_x,
            y: y0 + i as f32 * (opt_h + gap),
            w: opt_w,
            h: opt_h,
        };
    }
    (item, opts)
}

/// Corrección B6: recorta `text` por la derecha hasta que su ancho
/// (medido con `measure`) no supere `max_w`, para que el nombre
/// alienígena de una opción de encantamiento nunca invada la columna
/// del coste. Se corta por caracteres (sin glifos especiales).
pub fn truncate_to_width(
    text: &str,
    max_w: f32,
    measure: impl Fn(&str) -> f32,
) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        out.push(ch);
        if measure(&out) > max_w {
            out.pop();
            break;
        }
    }
    out
}

/// Glint de los ítems encantados (Fase 15A; wiki Enchanting trivia:
/// "Items that are enchanted will receive a glowing aura around
/// them"). El asset `glint.png` de Mojang NO se distribuye, así que se
/// aproxima con un velo púrpura + píxeles brillantes que se mueven en
/// diagonal (píxeles procedurales; decisión documentada ROADMAP 15A).
/// El icono se dibuja centrado en `r` con lado `icon_px` (como
/// [`draw_item_icon`]).
pub fn draw_glint(r: Rect, icon_px: f32) {
    let t = get_time() as f32;
    let ix = r.x + (r.w - icon_px) / 2.0;
    let iy = r.y + (r.h - icon_px) / 2.0;
    // Velo púrpura sutil sobre todo el icono.
    draw_rectangle(ix, iy, icon_px, icon_px, Color::new(0.5, 0.3, 0.9, 0.16));
    // 4 píxeles brillantes en diagonal (paso determinista por frame).
    let step = (t * 10.0) as i32;
    let px = icon_px / 8.0;
    for k in 0..4 {
        let fx = ((step + k * 7).rem_euclid(8)) as f32 / 8.0;
        let fy = ((step * 2 + k * 5).rem_euclid(8)) as f32 / 8.0;
        draw_rectangle(ix + fx * (icon_px - px), iy + fy * (icon_px - px), px, px, Color::new(0.75, 0.55, 1.0, 0.65));
    }
}

/// Avanza la semilla de generación de la mesa (PRNG determinista: la
/// misma secuencia de aperturas/ítems da las mismas opciones en tests).
fn next_ench_seed(boot: &mut crate::Boot) {
    boot.ench_seed = boot
        .ench_seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
}

/// Regenera las 3 opciones para el ítem actual de la mesa (algoritmo
/// wiki en [`crate::enchant::generate_options`]): las estanterías se
/// cuentan ALREDEDOR de la posición de la mesa abierta y el ítem pasa
/// su paquete de encantamientos para excluir los ya presentes
/// (wiki: "you can get several enchants on each weapon/tool").
fn regen_enchant_options(boot: &mut crate::Boot) {
    boot.ench_gen_item = boot.ench_item.item;
    next_ench_seed(boot);
    let pos = boot.open_enchant.unwrap_or((0, 0, 0));
    let b = crate::enchant::count_bookshelves(&boot.world, pos);
    let mut rng = crate::mobs::Rng::new(boot.ench_seed);
    boot.ench_options = crate::enchant::generate_options(
        boot.ench_item.item,
        boot.ench_item.ench,
        b,
        &mut rng,
    );
}

/// Clic sobre la ranura de ítem de la mesa: mecánica estándar de cursor
/// pero RESTRINGIDA a encantables (wiki "Enchantable Items": espada/
/// pico/hacha/pala). Un ítem no encantable en el cursor NO entra.
fn ench_slot_click(boot: &mut crate::Boot, right: bool) {
    if !boot.inventory.cursor.is_empty()
        && !crate::enchant::enchantable(boot.inventory.cursor.item)
    {
        return;
    }
    let mut slots = [boot.ench_item];
    if right {
        crate::inventory::click_right_slot(&mut slots, &mut boot.inventory.cursor, 0);
    } else {
        crate::inventory::click_left_slot(&mut slots, &mut boot.inventory.cursor, 0);
    }
    boot.ench_item = slots[0];
}

/// Clic sobre la opción `i` de la mesa. Wiki: el coste se paga en NIVELES
/// de experiencia ("Enchantment level is the cost of the enchantment in
/// experience levels"); la elección aplica el encantamiento + el bucle
/// de bonificaciones (prob (L+1)/50, tope 3 — decisión documentada). El
/// ítem PERMANECE en la mesa y las opciones se regeneran (re-encantar
/// excluye los tipos ya presentes). Si faltan niveles no pasa nada.
fn try_enchant_option(boot: &mut crate::Boot, i: usize) {
    let Some(o) = boot.ench_options[i].clone() else {
        return;
    };
    if boot.ench_item.is_empty() || !crate::enchant::enchantable(boot.ench_item.item) {
        return;
    }
    if !boot.player.spend_levels(o.cost as u32) {
        return; // niveles insuficientes.
    }
    let on_item = boot.ench_item.ench;
    let mut ench = crate::enchant::add(on_item, o.kind, o.power);
    // Bonificaciones desde la lista precalculada del slot (wiki "Step
    // Three" tras la primera elección), respetando conflictos.
    let list = crate::enchant::slot_list(boot.ench_item.item, on_item, o.cost);
    let mut chosen = vec![o.kind];
    next_ench_seed(boot);
    let mut rng = crate::mobs::Rng::new(boot.ench_seed);
    let bonuses = crate::enchant::bonus_enchants(&list, on_item, &mut chosen, o.cost, &mut rng);
    for (k, p) in bonuses {
        ench = crate::enchant::add(ench, k, p);
    }
    boot.ench_item.ench = ench;
    regen_enchant_options(boot);
}

/// Dibuja la GUI de la mesa de encantamiento encima del mundo ya
/// dibujado (Fase 15A): ranura de ítem + 3 opciones (nombre alienígena
/// —solo display— y número de nivel VERDE) + nivel del jugador +
/// inventario debajo (patrón horno/cofre).
pub fn draw_enchanting(boot: &crate::Boot) {
    let sw = screen_width();
    let sh = screen_height();
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.0, 0.0, 0.0, 0.62));

    // Título (corrección C2: en español, como «Mesa de trabajo»; antes
    // «Enchanting» en inglés).
    let title = "Mesa de encantamiento";
    let tw = measure_text(title, None, 36, 1.0).width;
    draw_text(title, (sw - tw) / 2.0, 70.0, 36.0, WHITE);

    let (item_r, opts) = enchant_layout(sw, sh);

    // Panel de fondo.
    let px = item_r.x - 10.0;
    let py = item_r.y - 36.0;
    let pw = opts[0].x + opts[0].w + 10.0 - px;
    let ph = opts[2].y + opts[2].h + 10.0 - py;
    draw_rectangle(px, py, pw, ph, Color::new(0.14, 0.14, 0.16, 0.92));
    draw_rectangle_lines(px, py, pw, ph, 1.0, Color::new(0.4, 0.4, 0.45, 1.0));

    // Estanterías válidas alrededor de la mesa (determinan las opciones).
    // Corrección B6: el rótulo va ENCIMA del panel (antes se dibujaba
    // dentro y el nombre de la primera opción lo tapaba).
    let shelves = match boot.open_enchant {
        Some(pos) => crate::enchant::count_bookshelves(&boot.world, pos),
        None => 0,
    };
    let st = format!("Bookshelves: {}", shelves);
    draw_text(&st, px + 8.0, py - 10.0, 20.0, Color::new(1.0, 0.92, 0.66, 1.0));

    // Ranura de ítem.
    draw_slot_rect(item_r);
    draw_slot_content(boot, boot.ench_item, item_r, OUT_SLOT - 10.0);

    // Opciones: nombre alienígena + número de nivel. El nivel se ve SIEMPRE
    // (wiki: "The only thing you can know for sure about them is their
    // level"); la fila se atenúa si no hay ítem o faltan niveles.
    let level = boot.player.level();
    let green = Color::new(0.4, 0.9, 0.3, 1.0);
    let red = Color::new(0.75, 0.25, 0.25, 1.0);
    for (i, r) in opts.iter().enumerate() {
        match &boot.ench_options[i] {
            Some(o) => {
                let ok = !boot.ench_item.is_empty() && level >= o.cost as u32;
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.1, 0.12, 0.95));
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.4, 0.4, 0.45, 1.0));
                let name_col = if ok {
                    Color::new(0.9, 0.9, 0.95, 1.0)
                } else {
                    Color::new(0.5, 0.5, 0.55, 1.0)
                };
                // Corrección B6: columna del coste reservada a la derecha
                // y nombre alienígena recortado al ancho disponible (antes
                // los nombres largos se salían de la fila y tapaban el
                // coste).
                let num = o.cost.to_string();
                let nw = measure_text(&num, None, 22, 1.0).width;
                let cost_x = r.x + r.w - nw - 8.0;
                let max_name_w = (cost_x - 10.0 - (r.x + 8.0)).max(0.0);
                let shown = truncate_to_width(&o.alien, max_name_w, |s| {
                    measure_text(s, None, 20, 1.0).width
                });
                draw_text(&shown, r.x + 8.0, r.y + 23.0, 20.0, name_col);
                draw_text(
                    &num,
                    cost_x,
                    r.y + 24.0,
                    22.0,
                    if ok { green } else { red },
                );
            }
            None => {
                // Slot vacío: ningún tipo casa con el nivel (wiki: el
                // ítem queda sin encantar Y SIN coste).
                draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.1, 0.12, 0.6));
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.3, 0.3, 0.33, 1.0));
            }
        }
    }

    // Nivel de experiencia del jugador (referencia de asequibilidad).
    let lv = format!("Level: {}", level);
    draw_text(&lv, px + 8.0, py + ph - 10.0, 20.0, Color::new(0.62, 1.0, 0.52, 1.0));

    // Inventario del jugador debajo (como en Minecraft).
    let rects = inv_slot_rects(sw, sh);
    draw_player_slots(boot, &rects);
    if boot.slot < HOTBAR_SLOTS {
        let r = rects[boot.slot];
        draw_rectangle_lines(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, 2.0, WHITE);
    }

    // Pila que lleva el ratón (encima de todo).
    draw_cursor_stack(boot);

    // Ayuda.
    let hint = "Coloca una espada o herramienta · Clic en una opción para encantarla (cuesta niveles) · E o Esc: cerrar";
    let hw = measure_text(hint, None, 16, 1.0).width;
    let hy = sh - 10.0;
    draw_rectangle((sw - hw) / 2.0 - 10.0, hy - 14.0, hw + 20.0, 22.0, Color::new(0.0, 0.0, 0.0, 0.72));
    draw_text(
        hint,
        (sw - hw) / 2.0,
        hy,
        16.0,
        Color::new(0.98, 0.99, 1.0, 1.0),
    );
}

/// Procesa la entrada de la GUI de la mesa de encantamiento (Fase 15A).
/// Devuelve true si debe cerrarse (E o Esc): el llamador devuelve el
/// ítem de la ranura al inventario (patrón cofre/horno). Si el ítem de
/// la ranura CAMBÓ se regeneran las opciones (wiki: "You can take the
/// item off and place it on the table again for a different set of
/// enchantments").
pub fn handle_enchanting_input(boot: &mut crate::Boot) -> bool {
    let sw = screen_width();
    let sh = screen_height();
    if is_key_pressed(KeyCode::E) || is_key_pressed(KeyCode::Escape) {
        return true;
    }
    // Teclas 1-9 también seleccionan la hotbar (como en el inventario).
    for (i, key) in crate::NUM_KEYS.iter().enumerate() {
        if is_key_pressed(*key) && i < HOTBAR_SLOTS {
            boot.slot = i;
        }
    }

    // Ítem cambiado → regenerar opciones.
    if boot.ench_item.item != boot.ench_gen_item {
        regen_enchant_options(boot);
    }

    let (item_r, opts) = enchant_layout(sw, sh);
    let (mx, my) = mouse_position();

    // Ranura de ítem (izquierda).
    if point_in_rect(mx, my, item_r) {
        if is_mouse_button_pressed(MouseButton::Left) {
            ench_slot_click(boot, false);
        } else if is_mouse_button_pressed(MouseButton::Right) {
            ench_slot_click(boot, true);
        }
    }

    // Opciones (solo clic izquierdo).
    if is_mouse_button_pressed(MouseButton::Left) {
        for (i, r) in opts.iter().enumerate() {
            if point_in_rect(mx, my, *r) {
                try_enchant_option(boot, i);
                break;
            }
        }
    }

    // Inventario del jugador debajo.
    let rects = inv_slot_rects(sw, sh);
    for (i, r) in rects.iter().enumerate() {
        if point_in_rect(mx, my, *r) {
            if is_mouse_button_pressed(MouseButton::Left) {
                boot.inventory.click_left(i);
            } else if is_mouse_button_pressed(MouseButton::Right) {
                boot.inventory.click_right(i);
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn furnace_layout_geometry() {
        let (slots, flame, arrow) = furnace_layout(1280.0, 720.0);
        // Entrada arriba, combustible abajo (misma columna), salida a la
        // derecha (disposición del horno de Minecraft).
        assert!((slots[0].x - slots[1].x).abs() < 0.01);
        assert!(slots[1].y > slots[0].y + slots[0].h);
        assert!(slots[2].x > slots[0].x + slots[0].w);
        // La medida de la llama queda entre entrada y combustible.
        assert!(flame.y >= slots[0].y + slots[0].h);
        assert!(flame.y + flame.h <= slots[1].y);
        // La flecha queda entre la columna de ranuras y la de salida.
        assert!(arrow.x > slots[0].x + slots[0].w);
        assert!(arrow.x + arrow.w < slots[2].x);
        // Todo dentro de la pantalla.
        for r in slots.iter() {
            assert!(r.x >= 0.0 && r.y >= 0.0);
            assert!(r.x + r.w <= 1280.0 && r.y + r.h <= 720.0);
        }
        assert!(flame.x >= 0.0 && flame.y >= 0.0);
        assert!(arrow.x >= 0.0 && arrow.y >= 0.0);
    }

    #[test]
    fn slot_rects_fit_screen_and_are_distinct() {
        let sw = 1280.0;
        let sh = 720.0;
        let rects = inv_slot_rects(sw, sh);
        for (i, r) in rects.iter().enumerate() {
            assert!(r.x >= 0.0 && r.x + r.w <= sw, "ranura {} fuera en x", i);
            assert!(r.y >= 0.0 && r.y + r.h <= sh, "ranura {} fuera en y", i);
        }
        // Centrado horizontalmente.
        let grid_w = 9.0 * INV_SLOT + 8.0 * INV_GAP;
        assert!((rects[0].x + grid_w / 2.0 - sw / 2.0).abs() < 0.01);
        // La hotbar (0..8) está por debajo del inventario principal (9..35).
        for i in 0..HOTBAR_SLOTS {
            for j in HOTBAR_SLOTS..SLOTS {
                assert!(rects[i].y > rects[j].y + rects[j].h - 0.01);
            }
        }
        // Sin solapes: ordenadas por fila (filas 0..2 = principal, 3 = hotbar).
        for row in 0..4 {
            let base = if row == 3 { 0 } else { 9 + row * 9 };
            for c in 1..9 {
                assert!(rects[base + c].x > rects[base + c - 1].x + rects[base].w - 0.01);
            }
        }
    }

    /// Fase 16B (wiki Armor): la columna de equipo va a la IZQUIERDA
    /// de la rejilla principal, centrada verticalmente, con las 4
    /// piezas en orden yelmo/pechera/pildoras/botas (arriba→abajo).
    #[test]
    fn armor_slot_rects_geometry() {
        let rects = armor_slot_rects(1280.0, 720.0);
        // Valores exactos en 1280x720 (grid_w=408, x0=436, hotbar_y=656,
        // main_bottom=642, grid_top=510, grid_h=132, col_h=178):
        // x = 436-12-40 = 384; y0 = 510 + (132-178)/2 = 487; paso 46.
        assert!((rects[0].x - 384.0).abs() < 0.01, "x={}", rects[0].x);
        let expected_y = [487.0f32, 533.0, 579.0, 625.0];
        for (i, r) in rects.iter().enumerate() {
            assert!((r.y - expected_y[i]).abs() < 0.01, "y[{}]={}", i, r.y);
            assert!((r.w - INV_SLOT).abs() < 0.01 && (r.h - INV_SLOT).abs() < 0.01);
        }
        // Misma columna (x idéntico) y orden vertical.
        for i in 1..4 {
            assert!((rects[i].x - rects[0].x).abs() < 0.01);
            assert!(rects[i].y > rects[i - 1].y + rects[i - 1].h - 0.01);
        }
        // Sin solapar con la rejilla principal ni la hotbar.
        let grid = inv_slot_rects(1280.0, 720.0);
        for r in rects.iter() {
            for g in grid.iter() {
                let overlap_x = r.x < g.x + g.w && g.x < r.x + r.w;
                let overlap_y = r.y < g.y + g.h && g.y < r.y + r.h;
                assert!(!(overlap_x && overlap_y), "solape con la rejilla");
            }
        }
        // Dentro de la pantalla.
        for r in rects.iter() {
            assert!(r.x >= 0.0 && r.y >= 0.0);
            assert!(r.x + r.w <= 1280.0 && r.y + r.h <= 720.0);
        }
        // En una ventana más pequeña sigue a la izquierda y dentro.
        let small = armor_slot_rects(800.0, 600.0);
        let grid_small = inv_slot_rects(800.0, 600.0);
        assert!(small[0].x + small[0].w < grid_small[9].x + 0.01);
        for r in small.iter() {
            assert!(r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 800.0 && r.y + r.h <= 600.0);
        }
    }

    #[test]
    fn point_in_rect_basics() {
        let r = Rect {
            x: 10.0,
            y: 20.0,
            w: 40.0,
            h: 40.0,
        };
        assert!(point_in_rect(10.0, 20.0, r));
        assert!(point_in_rect(50.0, 60.0, r));
        assert!(!point_in_rect(9.9, 20.0, r));
        assert!(!point_in_rect(10.0, 60.1, r));
    }

    #[test]
    fn durability_bar_geometry_and_color() {
        let r = Rect { x: 100.0, y: 200.0, w: 40.0, h: 40.0 };
        // Ítem no-herramienta (max 0): sin barra.
        assert!(durability_bar_rect(r, 0, 0).is_none());
        // Herramienta intacta: sin barra (wiki: los ítems sin usar no
        // muestran barra de durabilidad).
        assert!(durability_bar_rect(r, 59, 59).is_none());
        // Desgastada: banda proporcional dentro de la ranura.
        let bar = durability_bar_rect(r, 30, 59).expect("barra esperada");
        assert!((bar.w - 36.0 * (30.0 / 59.0)).abs() < 0.01);
        assert!(bar.x >= r.x && bar.x + bar.w <= r.x + r.w);
        assert!(bar.y + bar.h <= r.y + r.h);
        // Casi agotada: banda mínima pero presente.
        let bar = durability_bar_rect(r, 1, 59).expect("barra esperada");
        assert!(bar.w > 0.0 && bar.w < 2.0);
        // Color: verde con durabilidad plena, rojo al agotarse (wiki).
        let full = durability_color(1.0);
        let empty = durability_color(0.0);
        assert!(full.g > full.r + 0.2, "verde: {:?}", full);
        assert!(empty.r > empty.g + 0.2, "rojo: {:?}", empty);
        // Monótono: más frac => más verde relativo.
        let mid = durability_color(0.5);
        assert!(full.g / (full.r + 1e-6) > mid.g / (mid.r + 1e-6));
        assert!(mid.g / (mid.r + 1e-6) > empty.g / (empty.r + 1e-6));
    }

    #[test]
    fn inv_craft_layout_fits_and_avoids_slots() {
        let sw = 1280.0;
        let sh = 720.0;
        let (cells, out) = inv_craft_layout(sw, sh);
        // Dentro de la pantalla.
        for r in cells.iter().chain(std::iter::once(&out)) {
            assert!(r.x >= 0.0 && r.x + r.w <= sw);
            assert!(r.y >= 0.0 && r.y + r.h <= sh);
        }
        // Sin solapa con las 36 ranuras del inventario.
        let rects = inv_slot_rects(sw, sh);
        for r in cells.iter().chain(std::iter::once(&out)) {
            for s in rects.iter() {
                let overlap = r.x < s.x + s.w && r.x + r.w > s.x
                    && r.y < s.y + s.h && r.y + r.h > s.y;
                assert!(!overlap, "la rejilla 2x2 no debe solapar ranuras");
            }
        }
        // El resultado está a la derecha de la rejilla, centrado vertical.
        assert!(out.x > cells[1].x + cells[1].w);
        let grid_cy = cells[0].y + (2.0 * INV_SLOT + INV_GAP) / 2.0;
        let out_cy = out.y + out.h / 2.0;
        assert!((grid_cy - out_cy).abs() < 0.01);
        // Corrección C8: integrada ENCIMA de la mitad derecha de la
        // rejilla principal (alineada a su borde derecho), no pegada al
        // borde de la pantalla.
        let main = inv_slot_rects(sw, sh);
        let grid_right = cells[1].x + cells[1].w;
        let main_right = main[17].x + main[17].w;
        assert!(
            (grid_right - main_right).abs() < 0.01,
            "2x2 alineada al borde derecho de la rejilla principal"
        );
        assert!(
            cells[2].y + cells[2].h <= main[9].y,
            "2x2 por encima de la rejilla principal"
        );
        // Sin solape con la columna de armadura.
        let armor = armor_slot_rects(sw, sh);
        for r in cells.iter().chain(std::iter::once(&out)) {
            for a in armor.iter() {
                let overlap = r.x < a.x + a.w && r.x + r.w > a.x
                    && r.y < a.y + a.h && r.y + r.h > a.y;
                assert!(!overlap, "la 2x2 no debe solapar la columna de armadura");
            }
        }
    }

    /// Corrección B6: geometría de la mesa de encantamiento — panel
    /// centrado, filas de 300 px, ranura de ítem a la izquierda y sin
    /// solapes; las opciones dentro de la pantalla y a la derecha del
    /// ítem.
    #[test]
    fn enchant_layout_is_centered_and_wide_enough() {
        let sw = 1280.0;
        let sh = 720.0;
        let (item, opts) = enchant_layout(sw, sh);
        assert!(item.x >= 0.0 && item.x + item.w <= sw && item.y + item.h <= sh);
        let px = item.x - 10.0;
        let panel_right = opts[0].x + opts[0].w + 10.0;
        assert!(
            ((px + panel_right) / 2.0 - sw / 2.0).abs() < 0.01,
            "panel centrado ({}, {})",
            px, panel_right
        );
        for (i, r) in opts.iter().enumerate() {
            assert!(r.x > item.x + item.w, "opción {} a la derecha del ítem", i);
            assert!(r.x + r.w <= panel_right && r.y + r.h <= sh);
            assert_eq!(r.w, 300.0, "fila ancha para el nombre + coste");
            if i > 0 {
                assert!(r.y > opts[i - 1].y + opts[i - 1].h, "sin solape vertical");
            }
        }
        // El rótulo «Bookshelves» se dibuja encima del panel: hay hueco
        // libre entre el título (70) y el panel (item.y - 36).
        assert!(item.y - 36.0 - 10.0 > 70.0 + 18.0);
    }

    /// Corrección B6: el recorte por ancho deja sitio a la columna de
    /// coste (nunca devuelve un texto más ancho que `max_w`).
    #[test]
    fn truncate_to_width_respects_budget() {
        let measure = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(truncate_to_width("short", 100.0, measure), "short");
        assert_eq!(truncate_to_width("abcdefghij", 50.0, measure), "abcde");
        assert_eq!(truncate_to_width("abcdefghij", 45.0, measure), "abcd");
        assert_eq!(truncate_to_width("abcdefghij", 5.0, measure), "");
        // En todos los casos cabe en el presupuesto.
        for budget in [0.0f32, 10.0, 25.0, 60.0, 100.0] {
            let out = truncate_to_width("balgalvanizestretchraintenite", budget, measure);
            assert!(measure(&out) <= budget + 0.01, "budget {} → {:?}", budget, out);
        }
    }

    #[test]
    fn table_craft_layout_fits_and_avoids_slots() {
        let sw = 1280.0;
        let sh = 720.0;
        let (cells, out) = table_craft_layout(sw, sh);
        for r in cells.iter().chain(std::iter::once(&out)) {
            assert!(r.x >= 0.0 && r.x + r.w <= sw);
            assert!(r.y >= 0.0 && r.y + r.h <= sh);
        }
        // Sin solapa con las 36 ranuras del jugador (fila principal + hotbar).
        let rects = inv_slot_rects(sw, sh);
        for r in cells.iter().chain(std::iter::once(&out)) {
            for s in rects.iter() {
                let overlap = r.x < s.x + s.w && r.x + r.w > s.x
                    && r.y < s.y + s.h && r.y + r.h > s.y;
                assert!(!overlap, "la rejilla 3x3 no debe solapar ranuras");
            }
        }
        // Centrado horizontalmente (rejilla + flecha + resultado).
        let gw = 3.0 * INV_SLOT + 2.0 * INV_GAP;
        let total = gw + 34.0 + OUT_SLOT;
        assert!((cells[0].x + total / 2.0 - sw / 2.0).abs() < 0.01);
        // Celdas en orden fila-mayor.
        assert!(cells[1].x > cells[0].x);
        assert!(cells[3].y > cells[0].y);
    }

    #[test]
    fn chest_layout_geometry() {
        let sw = 1280.0;
        let sh = 720.0;
        let slots = chest_layout(sw, sh);
        assert_eq!(slots.len(), crate::chest::CHEST_SLOTS);
        // Todas caben en la pantalla.
        for r in slots.iter() {
            assert!(r.x >= 0.0 && r.x + r.w <= sw);
            assert!(r.y >= 0.0 && r.y + r.h <= sh);
        }
        // Rejilla 3x9 en orden fila-mayor: 9 columnas por fila, 3 filas.
        let step = INV_SLOT + INV_GAP;
        for row in 0..3usize {
            for col in 0..9usize {
                let r = slots[row * 9 + col];
                let expected_x = slots[row * 9].x + col as f32 * step;
                assert!((r.x - expected_x).abs() < 0.01, "fila {} col {}", row, col);
                assert!((r.y - slots[row * 9].y).abs() < 0.01);
            }
        }
        // Las filas se apilan hacia abajo.
        assert!(slots[9].y > slots[0].y + slots[0].h);
        assert!(slots[18].y > slots[9].y + slots[9].h);
        // Centrado horizontalmente (9 columnas).
        let grid_w = 9.0 * INV_SLOT + 8.0 * INV_GAP;
        assert!((slots[0].x + grid_w / 2.0 - sw / 2.0).abs() < 0.01);
        // Sin solapa con las 36 ranuras del jugador (fila principal +
        // hotbar): la rejilla del cofre queda por encima.
        let rects = inv_slot_rects(sw, sh);
        for r in slots.iter() {
            for s in rects.iter() {
                let overlap = r.x < s.x + s.w && r.x + r.w > s.x
                    && r.y < s.y + s.h && r.y + r.h > s.y;
                assert!(!overlap, "la rejilla del cofre no debe solapar ranuras");
            }
        }
    }
}
