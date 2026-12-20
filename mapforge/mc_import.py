#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""MapForge mc_import — importa construcciones y mapas de Minecraft a MineRust.

Formatos de entrada soportados (solo biblioteca estándar de Python):
  * .schematic  MCEdit / WorldEdit clásico (IDs numéricos + Data + AddBlocks)
  * .schem      Sponge Schematic v1, v2 y v3 (WorldEdit moderno)
  * .nbt        Estructura vanilla (structure block / data pack / /structure)
  * .litematic  Litematica (regiones, paleta y BlockStates empaquetados)

Salidas:
  * .mcstruct   estructura reutilizable de MapForge
  * .mcworld    mapa plano nuevo de MineRust 192×192×128 (vía MapForge)
  * --map       inserta la construcción en un .mcworld existente (vía MapForge)

Ejemplos:
  python3 mapforge/mc_import.py castillo.schem --out castillo.mcstruct
  python3 mapforge/mc_import.py castillo.schem --out castillo.mcworld --name "Castillo"
  python3 mapforge/mc_import.py torre.schematic --map mundo.mcworld --at 20,5,30
"""

from __future__ import annotations

import argparse
import gzip
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from pathlib import Path

# ---------------------------------------------------------------------------
# IDs de bloque de MineRust (sincronizados con src/blocks.rs y mapforge/src/blocks.rs)
# ---------------------------------------------------------------------------

AIR = 0
STONE = 1
GRASS = 2
DIRT = 3
COBBLE = 4
PLANKS = 5
LOG = 6
LEAVES = 7
SAND = 8
GRAVEL = 9
GLASS = 10
BEDROCK = 11
COAL_ORE = 12
IRON_ORE = 13
DIAMOND_ORE = 14
CRAFTING_TABLE = 15
TORCH = 16
CHEST = 17
FURNACE = 18
BED = 19
WHITE_WOOL = 20
WATER = 21
LAVA = 29
OBSIDIAN = 33
REDSTONE_ORE = 34
GLOWING_REDSTONE_ORE = 35
WIRE_BASE = 36
REDSTONE_TORCH_OFF = 52
REDSTONE_TORCH_ON = 53
LEVER_OFF = 54
STONE_BUTTON_UP = 56
WOOD_PLATE = 58
STONE_PLATE = 59
GOLD_ORE = 96
RAIL = 97
POWERED_RAIL = 98
DETECTOR_RAIL = 99
FIRE = 100
NETHER_PORTAL = 101
NETHERRACK = 102
SOUL_SAND = 103
GLOWSTONE = 104
NETHER_BRICK = 105
NETHER_BRICK_FENCE = 106
NETHER_WART = 107
MONSTER_SPAWNER = 108
STONE_BRICK = 109
END_STONE = 110
END_PORTAL_FRAME = 111
END_PORTAL = 112
END_PORTAL_FRAME_EYE = 113
DRAGON_EGG = 114
SUGAR_CANE = 115
BOOKSHELF = 116
ENCHANTING_TABLE = 117
LAPIS_ORE = 118
LAPIS_BLOCK = 119
BREWING_STAND = 120
MUSHROOM_BROWN = 121
MUSHROOM_RED = 122
MELON = 123
MUSHROOM_BROWN_CAP = 124
MUSHROOM_RED_CAP = 125
MUSHROOM_STALK = 126
MELON_STEM = 127
WOOD_STAIRS = 128
COBBLE_STAIRS = 129
STONE_BRICK_STAIRS = 130
NETHER_BRICK_STAIRS = 131
STONE_SLAB = 132
WOOD_SLAB = 133
COBBLE_SLAB = 134
STONE_BRICK_SLAB = 135
STONE_DOUBLE_SLAB = 136
WOOD_DOUBLE_SLAB = 137
COBBLE_DOUBLE_SLAB = 138
STONE_BRICK_DOUBLE_SLAB = 139
SNOW_LAYER = 140
SNOW_BLOCK = 141
JUKEBOX = 142
TALL_GRASS = 143
FARMLAND_DRY = 144
FARMLAND_WET = 145
WHEAT_BASE = 146
CAKE = 154
PUMPKIN = 155
JACK_O_LANTERN = 156
PUMPKIN_STEM = 157
ROSE = 158
DANDELION = 159
FENCE = 160
IRON_BARS = 161
GLASS_PANE = 162
LADDER = 163
TRAPDOOR = 164
FENCE_GATE = 165
CACTUS = 166
SANDSTONE = 182
SANDSTONE_SLAB = 183
SANDSTONE_DOUBLE_SLAB = 184
CLAY = 185
BRICKS = 186
BRICK_STAIRS = 187
BRICK_SLAB = 188
BRICK_DOUBLE_SLAB = 189
ICE = 190
MYCELIUM = 191
SPONGE = 192
MOSSY_STONE_BRICK = 193
CRACKED_STONE_BRICK = 194
TNT = 195
CAULDRON = 196

WOOL_COLORS = {
    "white": 20, "orange": 167, "magenta": 168, "light_blue": 169,
    "yellow": 170, "lime": 171, "pink": 172, "gray": 173,
    "light_gray": 174, "cyan": 175, "purple": 176, "blue": 177,
    "brown": 178, "green": 179, "red": 180, "black": 181,
}
COLOR_ORDER = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime",
    "pink", "gray", "light_gray", "cyan", "purple", "blue",
    "brown", "green", "red", "black",
]
COLOR_ALIASES = {
    "silver": "light_gray", "grey": "gray", "lightgrey": "light_gray",
    "dark_gray": "gray", "dark_grey": "gray",
}

# Nombres de MineRust aceptados para --fallback (subconjunto habitual).
MINERUST_NAMES = {
    "air": 0, "aire": 0, "stone": 1, "piedra": 1, "grass": 2, "grass_block": 2,
    "dirt": 3, "tierra": 3, "cobblestone": 4, "adoquin": 4,
    "oak_planks": 5, "planks": 5, "tablones": 5, "oak_log": 6, "log": 6,
    "oak_leaves": 7, "leaves": 7, "sand": 8, "arena": 8, "gravel": 9,
    "grava": 9, "glass": 10, "vidrio": 10, "bedrock": 11, "stone_bricks": 109,
    "stone_brick": 109, "sandstone": 182, "arenisca": 182, "clay": 185,
    "arcilla": 185, "bricks": 186, "ladrillos": 186, "obsidian": 33,
    "obsidiana": 33, "water": 21, "agua": 21, "lava": 29, "ice": 190,
    "hielo": 190, "snow_block": 141, "nieve": 141, "wool": 20,
    "white_wool": 20, "black_wool": 181, "red_wool": 180, "blue_wool": 177,
    "lapis_block": 119, "end_stone": 110, "glowstone": 104,
    "mossy_stone_bricks": 193, "cracked_stone_bricks": 194, "tnt": 195,
}

# ---------------------------------------------------------------------------
# Lector NBT (Java: big-endian, comprimido gzip o sin comprimir)
# ---------------------------------------------------------------------------

class NBTError(ValueError):
    pass


class _NBTReader:
    def __init__(self, data: bytes):
        self.data = data
        self.pos = 0

    def need(self, n: int) -> None:
        if n < 0 or self.pos + n > len(self.data):
            raise NBTError(f"NBT truncado en el byte {self.pos} (faltan {n})")

    def unpack(self, fmt: str, size: int):
        self.need(size)
        v = struct.unpack_from(fmt, self.data, self.pos)
        self.pos += size
        return v[0]

    def u8(self) -> int:
        return self.unpack(">B", 1)

    def i8(self) -> int:
        return self.unpack(">b", 1)

    def i16(self) -> int:
        return self.unpack(">h", 2)

    def u16(self) -> int:
        return self.unpack(">H", 2)

    def i32(self) -> int:
        return self.unpack(">i", 4)

    def i64(self) -> int:
        return self.unpack(">q", 8)

    def u64(self) -> int:
        self.need(8)
        v = struct.unpack_from(">Q", self.data, self.pos)[0]
        self.pos += 8
        return v

    def f32(self) -> float:
        return self.unpack(">f", 4)

    def f64(self) -> float:
        return self.unpack(">d", 8)

    def string(self) -> str:
        n = self.u16()
        self.need(n)
        raw = self.data[self.pos:self.pos + n]
        self.pos += n
        try:
            return raw.decode("utf-8")
        except UnicodeDecodeError as e:
            raise NBTError(f"cadena NBT UTF-8 inválida: {e}") from e

    def length(self, *, max_len: int = 256 * 1024 * 1024) -> int:
        n = self.i32()
        if n < 0 or n > max_len:
            raise NBTError(f"longitud NBT fuera de rango: {n}")
        # Comprobación mínima de bytes disponibles (1 byte por elemento).
        if n > len(self.data) - self.pos and n > 0:
            # En listas de compuestos/arrays el tamaño mínimo es >= 1 byte.
            if n > (len(self.data) - self.pos) * 16:
                raise NBTError(f"lista/array NBT truncado (declara {n} entradas)")
        return n

    def payload(self, tag: int, depth: int = 0):
        if depth > 256:
            raise NBTError("NBT demasiado anidado")
        if tag == 0:
            return None
        if tag == 1:
            return self.i8()
        if tag == 2:
            return self.i16()
        if tag == 3:
            return self.i32()
        if tag == 4:
            return self.i64()
        if tag == 5:
            return self.f32()
        if tag == 6:
            return self.f64()
        if tag == 7:
            n = self.length()
            self.need(n)
            v = self.data[self.pos:self.pos + n]
            self.pos += n
            return v
        if tag == 8:
            return self.string()
        if tag == 9:
            elem = self.u8()
            n = self.length()
            if elem == 0:
                return []
            # Compuestos vacíos pueden ocupar 1 byte; no precargamos de más.
            out = []
            for _ in range(n):
                out.append(self.payload(elem, depth + 1))
            return out
        if tag == 10:
            out = {}
            while True:
                t = self.u8()
                if t == 0:
                    break
                name = self.string()
                out[name] = self.payload(t, depth + 1)
            return out
        if tag == 11:
            n = self.length()
            if n * 4 > len(self.data) - self.pos:
                raise NBTError("IntArray NBT truncado")
            vals = struct.unpack_from(f">{n}i", self.data, self.pos)
            self.pos += 4 * n
            return list(vals)
        if tag == 12:
            n = self.length()
            if n * 8 > len(self.data) - self.pos:
                raise NBTError("LongArray NBT truncado")
            vals = struct.unpack_from(f">{n}Q", self.data, self.pos)
            self.pos += 8 * n
            return list(vals)
        raise NBTError(f"etiqueta NBT desconocida: {tag}")


def read_nbt_file(path: str) -> dict:
    try:
        raw = Path(path).read_bytes()
    except OSError as e:
        raise NBTError(f"no se pudo leer '{path}': {e}") from e
    if raw[:2] == b"\x1f\x8b":
        try:
            raw = gzip.decompress(raw)
        except OSError as e:
            raise NBTError(f"gzip corrupto en '{path}': {e}") from e
    elif raw[:2] == b"\x78\x9c" or raw[:2] == b"\x78\xda":
        import zlib
        try:
            raw = zlib.decompress(raw)
        except zlib.error as e:
            raise NBTError(f"zlib corrupto en '{path}': {e}") from e
    r = _NBTReader(raw)
    root_tag = r.u8()
    if root_tag != 10:
        # Los .schematic/.schem van envueltos en un TAG_Compound raíz.
        raise NBTError(
            f"el NBT raíz no es un compuesto (tag {root_tag}); "
            "¿es un archivo Bedrock little-endian o un formato no soportado?"
        )
    _root_name = r.string()
    root = r.payload(10)
    if not isinstance(root, dict):
        raise NBTError("raíz NBT inválida")
    return root

# ---------------------------------------------------------------------------
# Volumen y estadísticas
# ---------------------------------------------------------------------------

class Volume:
    """Volumen con índice idx = x + sx * (z + sz * y)."""

    def __init__(self, sx: int, sy: int, sz: int, blocks: bytearray | None = None):
        if sx <= 0 or sy <= 0 or sz <= 0:
            raise ValueError(f"dimensiones inválidas: {sx}×{sy}×{sz}")
        self.sx, self.sy, self.sz = sx, sy, sz
        total = sx * sy * sz
        if blocks is None:
            self.blocks = bytearray(total)
        else:
            if len(blocks) != total:
                raise ValueError("tamaño de volumen inconsistente")
            self.blocks = blocks

    def idx(self, x: int, y: int, z: int) -> int:
        return x + self.sx * (z + self.sz * y)

    def get(self, x: int, y: int, z: int) -> int:
        return self.blocks[self.idx(x, y, z)]

    def set(self, x: int, y: int, z: int, b: int) -> None:
        self.blocks[self.idx(x, y, z)] = b & 0xFF

    def non_air(self) -> int:
        return sum(1 for b in self.blocks if b != AIR)


class Stats:
    def __init__(self):
        # (source_key, target_id, kind) -> count ; kind 0 exacto, 1 aprox, 2 desconocido
        self.counts: Counter[tuple[str, int, int]] = Counter()
        self.kind_names = {0: "exacto", 1: "aproximado", 2: "desconocido→fallback"}

    def add(self, source: str, target: int, kind: int, n: int = 1) -> None:
        if n:
            self.counts[(source, target, kind)] += n

    def totals(self) -> tuple[int, int, int]:
        exact = sum(n for (_, _, k), n in self.counts.items() if k == 0)
        approx = sum(n for (_, _, k), n in self.counts.items() if k == 1)
        unknown = sum(n for (_, _, k), n in self.counts.items() if k == 2)
        return exact, approx, unknown

    def unknown_keys(self) -> list[tuple[str, int, int]]:
        return sorted(
            [(s, t, n) for (s, t, k), n in self.counts.items() if k == 2],
            key=lambda x: (-x[2], x[0]),
        )

    def format_report(self, limit: int = 12) -> list[str]:
        exact, approx, unknown = self.totals()
        lines = [
            f"Mapeo: {exact} exactos · {approx} aproximados · {unknown} desconocidos",
        ]
        for kind, title in ((2, "Desconocidos (usaron fallback)"), (1, "Aproximados (variante/color perdido)")):
            rows = sorted(
                [(s, t, n) for (s, t, k), n in self.counts.items() if k == kind],
                key=lambda x: (-x[2], x[0]),
            )
            if rows:
                lines.append(f"  {title}:")
                for s, t, n in rows[:limit]:
                    lines.append(f"    {s} → bloque MineRust #{t}  ×{n}")
                if len(rows) > limit:
                    lines.append(f"    … y {len(rows) - limit} tipos más")
        return lines

# ---------------------------------------------------------------------------
# Mapeo de estados de bloque de Minecraft → bloques de MineRust
# ---------------------------------------------------------------------------

def _norm_color(c: str) -> str:
    c = c.strip().lower().replace(" ", "_")
    return COLOR_ALIASES.get(c, c)


def _parse_state_string(s: str) -> tuple[str, dict[str, str]]:
    """'minecraft:oak_stairs[half=top,facing=east]' -> ('oak_stairs', {...})."""
    s = s.strip()
    if "[" in s and s.endswith("]"):
        base, props_s = s[:-1].split("[", 1)
        props: dict[str, str] = {}
        for part in props_s.split(","):
            if "=" in part:
                k, v = part.split("=", 1)
                props[k.strip().lower()] = v.strip().lower()
        return _strip_ns(base), props
    return _strip_ns(s), {}


def _strip_ns(name: str) -> str:
    name = name.strip().lower()
    if ":" in name:
        name = name.split(":", 1)[1]
    return name


def _is_true(v) -> bool:
    return v is True or str(v).strip().lower() in ("true", "1", "yes")


def _is_colorname(name: str) -> str | None:
    if name in WOOL_COLORS:
        return name
    if "_" in name:
        first = name.split("_", 1)[0]
        if first in WOOL_COLORS:
            return first
    return None


def _split_color_prefix(name: str) -> tuple[str | None, str]:
    """Detecta 'light_blue_wool' -> ('light_blue', 'wool')."""
    for c in sorted(WOOL_COLORS, key=len, reverse=True):
        if name.startswith(c + "_"):
            return c, name[len(c) + 1:]
    return None, name


# Base de nombres modernos con equivalencia directa o casi directa.
MODERN_BASE: dict[str, tuple[int, int]] = {
    # kind: 0 exacto, 1 aproximado
    "air": (AIR, 0), "cave_air": (AIR, 0), "void_air": (AIR, 0),
    "stone": (STONE, 0), "granite": (STONE, 1), "diorite": (STONE, 1),
    "andesite": (STONE, 1), "polished_granite": (STONE, 1),
    "polished_diorite": (STONE, 1), "polished_andesite": (STONE, 1),
    "smooth_stone": (STONE, 1), "tuff": (STONE, 1), "calcite": (STONE, 1),
    "dripstone_block": (STONE, 1), "deepslate": (STONE, 1),
    "cobbled_deepslate": (COBBLE, 1), "polished_deepslate": (STONE, 1),
    "basalt": (STONE, 1), "smooth_basalt": (STONE, 1), "blackstone": (STONE, 1),
    "polished_blackstone": (STONE, 1), "polished_blackstone_bricks": (STONE_BRICK, 1),
    "grass_block": (GRASS, 0), "grass": (GRASS, 1), "dirt": (DIRT, 0),
    "coarse_dirt": (DIRT, 1), "podzol": (DIRT, 1), "rooted_dirt": (DIRT, 1),
    "dirt_path": (DIRT, 1), "grass_path": (DIRT, 1), "mud": (DIRT, 1),
    "packed_mud": (DIRT, 1), "mud_bricks": (CLAY, 1), "farmland": (FARMLAND_DRY, 1),
    "cobblestone": (COBBLE, 0), "mossy_cobblestone": (MOSSY_STONE_BRICK, 1),
    "oak_planks": (PLANKS, 0), "planks": (PLANKS, 1),
    "oak_log": (LOG, 0), "log": (LOG, 1), "oak_wood": (LOG, 0), "wood": (LOG, 1),
    "oak_leaves": (LEAVES, 0), "leaves": (LEAVES, 1), "oak_sapling": (LEAVES, 1),
    "sand": (SAND, 0), "red_sand": (SAND, 1), "suspicious_sand": (SAND, 1),
    "gravel": (GRAVEL, 0), "suspicious_gravel": (GRAVEL, 1),
    "glass": (GLASS, 0), "tinted_glass": (OBSIDIAN, 1),
    "bedrock": (BEDROCK, 0), "coal_ore": (COAL_ORE, 0), "deepslate_coal_ore": (COAL_ORE, 1),
    "iron_ore": (IRON_ORE, 0), "deepslate_iron_ore": (IRON_ORE, 1),
    "copper_ore": (IRON_ORE, 1), "deepslate_copper_ore": (IRON_ORE, 1),
    "diamond_ore": (DIAMOND_ORE, 0), "deepslate_diamond_ore": (DIAMOND_ORE, 1),
    "emerald_ore": (DIAMOND_ORE, 1), "deepslate_emerald_ore": (DIAMOND_ORE, 1),
    "gold_ore": (GOLD_ORE, 0), "deepslate_gold_ore": (GOLD_ORE, 1),
    "nether_gold_ore": (GOLD_ORE, 1), "redstone_ore": (REDSTONE_ORE, 0),
    "deepslate_redstone_ore": (REDSTONE_ORE, 1), "lapis_ore": (LAPIS_ORE, 0),
    "deepslate_lapis_ore": (LAPIS_ORE, 1), "ancient_debris": (OBSIDIAN, 1),
    "crafting_table": (CRAFTING_TABLE, 0), "cartography_table": (CRAFTING_TABLE, 1),
    "fletching_table": (CRAFTING_TABLE, 1), "smithing_table": (CRAFTING_TABLE, 1),
    "loom": (CRAFTING_TABLE, 1), "lectern": (BOOKSHELF, 1), "composter": (PLANKS, 1),
    "barrel": (CHEST, 1), "chest": (CHEST, 0), "trapped_chest": (CHEST, 0),
    "ender_chest": (CHEST, 1), "furnace": (FURNACE, 0), "lit_furnace": (FURNACE, 0),
    "blast_furnace": (FURNACE, 1), "smoker": (FURNACE, 1),
    "torch": (TORCH, 0), "wall_torch": (TORCH, 0), "soul_torch": (TORCH, 1),
    "soul_wall_torch": (TORCH, 1), "candle": (TORCH, 1), "candle_cake": (CAKE, 1),
    "lantern": (TORCH, 1), "soul_lantern": (TORCH, 1),
    "campfire": (FIRE, 1), "soul_campfire": (FIRE, 1),
    "redstone_wire": (WIRE_BASE, 1), "redstone_torch": (REDSTONE_TORCH_OFF, 1),
    "unlit_redstone_torch": (REDSTONE_TORCH_OFF, 0), "redstone_wall_torch": (REDSTONE_TORCH_OFF, 1),
    "lit_redstone_torch": (REDSTONE_TORCH_ON, 0),
    "lever": (LEVER_OFF, 0), "stone_button": (STONE_BUTTON_UP, 0),
    "wooden_button": (STONE_BUTTON_UP, 1), "oak_button": (STONE_BUTTON_UP, 1),
    "stone_pressure_plate": (STONE_PLATE, 0), "wooden_pressure_plate": (WOOD_PLATE, 0),
    "oak_pressure_plate": (WOOD_PLATE, 0), "light_weighted_pressure_plate": (STONE_PLATE, 1),
    "heavy_weighted_pressure_plate": (STONE_PLATE, 1),
    "rail": (RAIL, 0), "powered_rail": (POWERED_RAIL, 0),
    "golden_rail": (POWERED_RAIL, 1), "detector_rail": (DETECTOR_RAIL, 0),
    "activator_rail": (POWERED_RAIL, 1),
    "fire": (FIRE, 0), "soul_fire": (FIRE, 1), "nether_portal": (NETHER_PORTAL, 0),
    "water": (WATER, 0), "flowing_water": (WATER, 1), "bubble_column": (WATER, 0),
    "lava": (LAVA, 0), "flowing_lava": (LAVA, 1),
    "netherrack": (NETHERRACK, 0), "soul_sand": (SOUL_SAND, 0), "soul_soil": (SOUL_SAND, 1),
    "glowstone": (GLOWSTONE, 0), "sea_lantern": (GLOWSTONE, 1),
    "shroomlight": (GLOWSTONE, 1), "redstone_lamp": (GLOWSTONE, 1),
    "nether_brick": (NETHER_BRICK, 0), "nether_bricks": (NETHER_BRICK, 0),
    "red_nether_bricks": (NETHER_BRICK, 1), "nether_brick_fence": (NETHER_BRICK_FENCE, 0),
    "nether_wart": (NETHER_WART, 0), "nether_wart_block": (180, 1),
    "spawner": (MONSTER_SPAWNER, 0), "monster_spawner": (MONSTER_SPAWNER, 0),
    "stone_bricks": (STONE_BRICK, 0), "stone_brick": (STONE_BRICK, 0),
    "mossy_stone_bricks": (MOSSY_STONE_BRICK, 0), "cracked_stone_bricks": (CRACKED_STONE_BRICK, 0),
    "chiseled_stone_bricks": (STONE_BRICK, 1), "end_stone": (END_STONE, 0),
    "end_stone_bricks": (END_STONE, 1), "end_portal_frame": (END_PORTAL_FRAME, 0),
    "end_portal": (END_PORTAL, 0), "dragon_egg": (DRAGON_EGG, 0),
    "sugar_cane": (SUGAR_CANE, 0), "bamboo": (SUGAR_CANE, 1),
    "bookshelf": (BOOKSHELF, 0), "chiseled_bookshelf": (BOOKSHELF, 1),
    "enchanting_table": (ENCHANTING_TABLE, 0), "lapis_block": (LAPIS_BLOCK, 0),
    "brewing_stand": (BREWING_STAND, 0), "cauldron": (CAULDRON, 0),
    "water_cauldron": (CAULDRON, 0), "lava_cauldron": (CAULDRON, 1),
    "powder_snow_cauldron": (CAULDRON, 1),
    "brown_mushroom": (MUSHROOM_BROWN, 0), "red_mushroom": (MUSHROOM_RED, 0),
    "brown_mushroom_block": (MUSHROOM_BROWN_CAP, 0), "red_mushroom_block": (MUSHROOM_RED_CAP, 0),
    "mushroom_stem": (MUSHROOM_STALK, 0), "melon": (MELON, 0),
    "melon_stem": (MELON_STEM, 0), "attached_melon_stem": (MELON_STEM, 1),
    "pumpkin": (PUMPKIN, 0), "carved_pumpkin": (PUMPKIN, 1), "jack_o_lantern": (JACK_O_LANTERN, 0),
    "pumpkin_stem": (PUMPKIN_STEM, 0), "attached_pumpkin_stem": (PUMPKIN_STEM, 1),
    "poppy": (ROSE, 0), "rose": (ROSE, 0), "dandelion": (DANDELION, 0),
    "yellow_flower": (DANDELION, 0), "red_flower": (ROSE, 1),
    "tall_grass": (TALL_GRASS, 0), "short_grass": (TALL_GRASS, 0),
    "grass_tall": (TALL_GRASS, 0), "fern": (TALL_GRASS, 1),
    "large_fern": (TALL_GRASS, 1), "double_plant": (TALL_GRASS, 1),
    "dead_bush": (TALL_GRASS, 1), "vine": (LEAVES, 1), "vines": (LEAVES, 1),
    "moss_block": (LEAVES, 1), "moss_carpet": (TALL_GRASS, 1),
    "cobweb": (AIR, 1), "glow_lichen": (LEAVES, 1), "hanging_roots": (TALL_GRASS, 1),
    "lily_pad": (LEAVES, 1), "waterlily": (LEAVES, 1),
    "seagrass": (TALL_GRASS, 1), "tall_seagrass": (TALL_GRASS, 1),
    "kelp": (TALL_GRASS, 1), "kelp_plant": (TALL_GRASS, 1),
    "snow": (SNOW_LAYER, 0), "snow_block": (SNOW_BLOCK, 0), "powder_snow": (SNOW_BLOCK, 1),
    "ice": (ICE, 0), "packed_ice": (ICE, 1), "blue_ice": (ICE, 1), "frosted_ice": (ICE, 1),
    "clay": (CLAY, 0), "terracotta": (CLAY, 1), "hardened_clay": (CLAY, 1),
    "bricks": (BRICKS, 0), "brick": (BRICKS, 0), "brick_slab": (BRICK_SLAB, 1),
    "sandstone": (SANDSTONE, 0), "chiseled_sandstone": (SANDSTONE, 1),
    "cut_sandstone": (SANDSTONE, 1), "smooth_sandstone": (SANDSTONE, 1),
    "red_sandstone": (SANDSTONE, 1), "chiseled_red_sandstone": (SANDSTONE, 1),
    "cut_red_sandstone": (SANDSTONE, 1), "smooth_red_sandstone": (SANDSTONE, 1),
    "quartz_block": (SANDSTONE, 1), "quartz_bricks": (SANDSTONE, 1),
    "chiseled_quartz_block": (SANDSTONE, 1), "quartz_pillar": (SANDSTONE, 1),
    "smooth_quartz": (SANDSTONE, 1),
    "mycelium": (MYCELIUM, 0), "sponge": (SPONGE, 0), "wet_sponge": (SPONGE, 0),
    "tnt": (TNT, 0), "jukebox": (JUKEBOX, 0), "note_block": (PLANKS, 1),
    "iron_bars": (IRON_BARS, 0), "chain": (IRON_BARS, 1),
    "glass_pane": (GLASS_PANE, 0), "ladder": (LADDER, 0), "scaffolding": (LADDER, 1),
    "cactus": (CACTUS, 0), "cake": (CAKE, 0), "candle_cake": (CAKE, 1),
    "iron_door": (60, 1),
    "oak_door": (60, 0), "wooden_door": (60, 0),
    "oak_trapdoor": (TRAPDOOR, 0), "trapdoor": (TRAPDOOR, 0),
    "oak_fence": (FENCE, 0), "fence": (FENCE, 0),
    "oak_fence_gate": (FENCE_GATE, 0), "fence_gate": (FENCE_GATE, 0),
    "oak_stairs": (WOOD_STAIRS, 0), "wood_stairs": (WOOD_STAIRS, 0),
    "cobblestone_stairs": (COBBLE_STAIRS, 0), "stone_brick_stairs": (STONE_BRICK_STAIRS, 0),
    "nether_brick_stairs": (NETHER_BRICK_STAIRS, 0), "brick_stairs": (BRICK_STAIRS, 0),
    "stone_slab": (STONE_SLAB, 0), "wooden_slab": (WOOD_SLAB, 0),
    "oak_slab": (WOOD_SLAB, 0), "cobblestone_slab": (COBBLE_SLAB, 0),
    "stone_brick_slab": (STONE_BRICK_SLAB, 0), "sandstone_slab": (SANDSTONE_SLAB, 0),
    "double_stone_slab": (STONE_DOUBLE_SLAB, 1), "double_wooden_slab": (WOOD_DOUBLE_SLAB, 1),
    "double_sandstone_slab": (SANDSTONE_DOUBLE_SLAB, 1), "double_brick_slab": (BRICK_DOUBLE_SLAB, 1),
    "stone_stairs": (STONE_BRICK_STAIRS, 1), "sandstone_stairs": (STONE_BRICK_STAIRS, 1),
    "quartz_stairs": (STONE_BRICK_STAIRS, 1), "purpur_stairs": (STONE_BRICK_STAIRS, 1),
    "purpur_block": (END_STONE, 1), "purpur_pillar": (END_STONE, 1),
    "beacon": (GLASS, 1), "conduit": (LAPIS_BLOCK, 1),
    "prismarine": (175, 1), "prismarine_bricks": (175, 1), "dark_prismarine": (175, 1),
    "slime_block": (171, 1), "honey_block": (170, 1), "honeycomb_block": (170, 1),
    "iron_block": (174, 1), "gold_block": (170, 1), "diamond_block": (169, 1),
    "emerald_block": (171, 1), "lapis_lazuli_block": (LAPIS_BLOCK, 1),
    "coal_block": (181, 1), "redstone_block": (REDSTONE_ORE, 1),
    "netherite_block": (181, 1), "copper_block": (167, 1),
    "exposed_copper": (167, 1), "weathered_copper": (167, 1), "oxidized_copper": (171, 1),
    "cut_copper": (167, 1), "waxed_copper_block": (167, 1),
    "command_block": (AIR, 1), "chain_command_block": (AIR, 1),
    "repeating_command_block": (AIR, 1), "structure_block": (AIR, 1),
    "jigsaw": (AIR, 1), "barrier": (AIR, 1), "light": (AIR, 1),
    "flower_pot": (AIR, 1), "structure_void": (AIR, 1),
}

EXACT_SLABS = {
    "stone": (STONE_SLAB, STONE_DOUBLE_SLAB),
    "smooth_stone": (STONE_SLAB, STONE_DOUBLE_SLAB),
    "oak": (WOOD_SLAB, WOOD_DOUBLE_SLAB),
    "wooden": (WOOD_SLAB, WOOD_DOUBLE_SLAB),
    "cobblestone": (COBBLE_SLAB, COBBLE_DOUBLE_SLAB),
    "stone_brick": (STONE_BRICK_SLAB, STONE_BRICK_DOUBLE_SLAB),
    "stone_bricks": (STONE_BRICK_SLAB, STONE_BRICK_DOUBLE_SLAB),
    "sandstone": (SANDSTONE_SLAB, SANDSTONE_DOUBLE_SLAB),
    "bricks": (BRICK_SLAB, BRICK_DOUBLE_SLAB),
    "brick": (BRICK_SLAB, BRICK_DOUBLE_SLAB),
}


def map_state_string(state: str) -> tuple[int, int]:
    """Mapea una cadena de estado ('minecraft:oak_stairs[half=top]') o un
    nombre simple a (id_bloque_MineRust, tipo)."""
    if not state or not state.strip():
        return AIR, 0
    base, props = _parse_state_string(state)
    return map_state(base, props)


def map_state(name: str, props: dict[str, str] | None = None) -> tuple[int, int]:
    props = props or {}
    name = _strip_ns(name)
    # Propiedades de estados modernos/legacy.
    color_prop = _norm_color(props.get("color", ""))
    if color_prop in WOOL_COLORS:
        if name in ("wool", "carpet", "concrete", "concrete_powder", "terracotta",
                    "stained_hardened_clay", "glazed_terracotta"):
            # wool es exacto; el resto se aproxima a lana del mismo color.
            return WOOL_COLORS[color_prop], (0 if name == "wool" else 1)
        if name in ("stained_glass",):
            return GLASS, 1
        if name in ("stained_glass_pane",):
            return GLASS_PANE, 1
        if name == "shulker_box":
            return WOOL_COLORS[color_prop], 1
    # Colores por prefijo (1.13+).
    cprefix, rest = _split_color_prefix(name)
    if cprefix:
        if rest == "wool":
            return WOOL_COLORS[cprefix], 0
        if rest in ("carpet", "concrete", "concrete_powder", "terracotta", "glazed_terracotta"):
            return WOOL_COLORS[cprefix], 1
        if rest == "stained_glass":
            return GLASS, 1
        if rest == "stained_glass_pane":
            return GLASS_PANE, 1
        if rest == "bed":
            return BED, 1
        if rest == "shulker_box":
            return WOOL_COLORS[cprefix], 1
        if rest == "candle":
            return TORCH, 1
    # Familias de madera por sufijo (variantes de color de madera → roble).
    if name == "mushroom_stem":
        return MUSHROOM_STALK, 0
    if (name.startswith("stripped_") or name.endswith("_wood") or name.endswith("_log")
            or name.endswith("_hyphae") or name in ("crimson_stem", "warped_stem")):
        # Tallos del Nether (crimson/warped) se aproximan a tronco de roble.
        return LOG, (0 if name in ("oak_log", "oak_wood") else 1)
    if name.endswith("_planks") or name.endswith("_mosaic"):
        return PLANKS, (0 if name == "oak_planks" else 1)
    if name.endswith("_leaves"):
        return LEAVES, (0 if name == "oak_leaves" else 1)
    if name.endswith("_sapling") or name.endswith("_propagule") or name.endswith("_fungus") or name.endswith("_roots") and not name.startswith("mangrove"):
        return LEAVES, 1
    if name.endswith("_stairs"):
        material = name[:-len("_stairs")]
        if material in ("oak", "spruce", "birch", "jungle", "acacia", "dark_oak",
                         "mangrove", "cherry", "bamboo", "crimson", "warped"):
            return WOOD_STAIRS, (0 if material == "oak" else 1)
        if material in ("cobblestone", "mossy_cobblestone"):
            return COBBLE_STAIRS, (0 if material == "cobblestone" else 1)
        if material in ("stone_brick", "mossy_stone_brick", "cracked_stone_brick",
                        "smooth_stone", "stone", "granite", "diorite", "andesite",
                        "deepslate", "cobbled_deepslate", "blackstone", "polished_blackstone"):
            return STONE_BRICK_STAIRS, (0 if material == "stone_brick" else 1)
        if material in ("nether_brick", "red_nether_brick"):
            return NETHER_BRICK_STAIRS, (0 if material == "nether_brick" else 1)
        if material in ("brick",):
            return BRICK_STAIRS, 0
        # sandstone/quartz/end_stone/otros: sin escalera equivalente, aprox.
        return STONE_BRICK_STAIRS, 1
    if name.startswith("double_") and name.endswith("_slab"):
        if name in ("double_stone_slab", "double_smooth_stone_slab"):
            return STONE_DOUBLE_SLAB, (0 if name == "double_stone_slab" else 1)
        if name in ("double_woodslab", "double_wooden_slab", "double_oak_slab"):
            return WOOD_DOUBLE_SLAB, (0 if name in ("double_woodslab", "double_wooden_slab") else 1)
        if name == "double_cobblestone_slab":
            return COBBLE_DOUBLE_SLAB, 0
        if name in ("double_stone_brick_slab", "double_stone_bricks_slab"):
            return STONE_BRICK_DOUBLE_SLAB, 0
        if name in ("double_sandstone_slab",):
            return SANDSTONE_DOUBLE_SLAB, 0
        if name in ("double_brick_slab", "double_bricks_slab"):
            return BRICK_DOUBLE_SLAB, 0
        return STONE_DOUBLE_SLAB, 1
    if name.endswith("_slab"):
        material = name[:-len("_slab")]
        # Variantes de color de madera -> roble.
        if material in ("oak", "spruce", "birch", "jungle", "acacia", "dark_oak",
                         "mangrove", "cherry", "bamboo", "crimson", "warped", "wooden"):
            base_m = "oak"
        else:
            base_m = material
        exact = base_m in EXACT_SLABS
        single, double = EXACT_SLABS.get(base_m, (STONE_SLAB, STONE_DOUBLE_SLAB))
        # El estado "type=double" de las paletas modernas pliega dos losas.
        if props.get("type", "").lower() == "double":
            return double, (0 if exact else 1)
        return single, (0 if exact else 1)
    if name.endswith("_wall"):
        return FENCE, 1
    if endswith_any(name, ("_fence_gate",)):
        if name in ("oak_fence_gate", "fence_gate"):
            return FENCE_GATE, 0
        return FENCE_GATE, 1
    if endswith_any(name, ("_fence",)):
        if name == "nether_brick_fence":
            return NETHER_BRICK_FENCE, 0
        if name in ("oak_fence", "fence"):
            return FENCE, 0
        return FENCE, 1
    if endswith_any(name, ("_door",)):
        half = props.get("half", "").lower()
        is_open = _is_true(props.get("open", "false"))
        top = half == "upper"
        if top:
            return (63 if is_open else 61), (0 if name in ("oak_door", "wooden_door") else 1)
        return (62 if is_open else 60), (0 if name in ("oak_door", "wooden_door") else 1)
    if endswith_any(name, ("_trapdoor",)):
        return TRAPDOOR, (0 if name in ("oak_trapdoor", "trapdoor") else 1)
    if endswith_any(name, ("_button",)):
        return STONE_BUTTON_UP, (0 if name == "stone_button" else 1)
    if endswith_any(name, ("_pressure_plate",)):
        if name == "stone_pressure_plate":
            return STONE_PLATE, 0
        return WOOD_PLATE, (0 if name in ("oak_pressure_plate", "wooden_pressure_plate") else 1)
    if endswith_any(name, ("_sign", "_hanging_sign")):
        return PLANKS, 1
    if endswith_any(name, ("_bed",)):
        return BED, (0 if name == "bed" else 1)
    if endswith_any(name, ("_glass_pane",)):
        return GLASS_PANE, (0 if name == "glass_pane" else 1)
    if endswith_any(name, ("_furnace",)):
        return FURNACE, (0 if name in ("furnace", "lit_furnace") else 1)
    if endswith_any(name, ("_chest",)):
        return CHEST, (0 if name == "chest" else 1)
    if endswith_any(name, ("_torch",)):
        if "redstone" in name:
            lit = _is_true(props.get("lit", "false"))
            return (REDSTONE_TORCH_ON if lit else REDSTONE_TORCH_OFF), (0 if "redstone" in name else 1)
        return TORCH, (0 if name in ("torch", "wall_torch") else 1)
    if endswith_any(name, ("_glass",)):
        return GLASS, (0 if name == "glass" else 1)
    if endswith_any(name, ("_wall_sign",)):
        return PLANKS, 1

    # Casos con estado/propiedades específicas.
    if name in ("oak_stairs", "wood_stairs"):
        return WOOD_STAIRS, 0
    if name == "stone_brick_slab":
        return STONE_BRICK_SLAB, 0
    if name == "stone_slab":
        return STONE_SLAB, 0
    if name == "double_stone_slab":
        return STONE_DOUBLE_SLAB, 1
    if name == "double_wooden_slab":
        return WOOD_DOUBLE_SLAB, 1
    if name == "double_brick_slab":
        return BRICK_DOUBLE_SLAB, 1
    if name == "double_sandstone_slab":
        return SANDSTONE_DOUBLE_SLAB, 1
    if name == "stone_slab2" or name == "red_sandstone_slab":
        return STONE_SLAB, 1
    if name == "cobblestone_wall":
        return FENCE, 1
    if name in ("redstone_wire",):
        try:
            p = max(0, min(15, int(props.get("power", "0"))))
        except ValueError:
            p = 0
        return WIRE_BASE + p, 0
    if name in ("repeater", "unpowered_repeater", "powered_repeater", "comparator", "unpowered_comparator", "powered_comparator"):
        return 64, (0 if name in ("unpowered_repeater", "powered_repeater") else 1)
    if name in ("redstone_torch",):
        return (REDSTONE_TORCH_ON if _is_true(props.get("lit", "false")) else REDSTONE_TORCH_OFF), 0
    if name in ("farmland",):
        try:
            moisture = int(props.get("moisture", "0"))
        except ValueError:
            moisture = 0
        return (FARMLAND_WET if moisture >= 7 else FARMLAND_DRY), 0
    if name in ("wheat", "crops", "carrots", "potatoes"):
        try:
            age = int(props.get("age", "0"))
        except ValueError:
            age = 0
        return WHEAT_BASE + max(0, min(7, age)), (0 if name in ("wheat", "crops") else 1)
    if name == "end_portal_frame":
        return (END_PORTAL_FRAME_EYE if _is_true(props.get("eye", "false")) else END_PORTAL_FRAME), 0
    if name == "nether_wart":
        return NETHER_WART, 0
    if name in ("tall_grass", "short_grass", "grass", "fern", "large_fern", "double_plant"):
        return TALL_GRASS, (0 if name in ("tall_grass", "short_grass", "grass") else 1)
    if name in ("stone", "granite", "diorite", "andesite") and props.get("variant"):
        v = props["variant"]
        if v in ("stone",):
            return STONE, 0
        return STONE, 1
    if name in ("stonebrick", "stone_bricks") and props.get("variant"):
        v = props["variant"]
        if v == "default":
            return STONE_BRICK, 0
        if "mossy" in v:
            return MOSSY_STONE_BRICK, 0
        if "cracked" in v:
            return CRACKED_STONE_BRICK, 0
        return STONE_BRICK, 1
    if name in ("log", "log2", "wood", "wooden_log"):
        return LOG, 1
    if name in ("leaves", "leaves2", "leaves_2"):
        return LEAVES, 1
    if name in ("sapling",):
        return LEAVES, 1
    if name in ("sandstone", "red_sandstone") and props.get("type"):
        return SANDSTONE, 1
    if name in ("wool",):
        c = _norm_color(props.get("color", "white"))
        if c in WOOL_COLORS:
            return WOOL_COLORS[c], 0
        return WHITE_WOOL, 1
    if name in ("stained_glass",):
        return GLASS, 1
    if name in ("stained_glass_pane",):
        return GLASS_PANE, 1
    if name in ("stained_hardened_clay", "hardened_clay", "terracotta"):
        return CLAY, 1
    if name in ("carpet",):
        c = _norm_color(props.get("color", "white"))
        return WOOL_COLORS.get(c, WHITE_WOOL), 1
    if name in ("concrete", "concrete_powder"):
        c = _norm_color(props.get("color", "white"))
        return WOOL_COLORS.get(c, WHITE_WOOL), 1
    if name in ("double_plant",):
        return TALL_GRASS, 1
    if name in ("tallgrass",):
        return TALL_GRASS, 1
    if name in ("red_flower", "flower"):
        return ROSE, 1
    if name in ("yellow_flower",):
        return DANDELION, 1
    if name in ("waterlily",):
        return LEAVES, 1
    if name in ("fence",):
        return FENCE, 1
    if name in ("fence_gate",):
        return FENCE_GATE, 1
    if name in ("trapdoor",):
        return TRAPDOOR, 0
    if name in ("wooden_door", "wood_door"):
        half = props.get("half", "").lower()
        return (61 if half == "upper" else 60), 0
    if name == "iron_door":
        half = props.get("half", "").lower()
        return (61 if half == "upper" else 60), 1
    if name in ("wooden_button", "button"):
        return STONE_BUTTON_UP, 1
    if name in ("wooden_pressure_plate",):
        return WOOD_PLATE, 1
    if name in ("powered_repeater", "unpowered_repeater"):
        return 64, 0
    if name in ("unlit_redstone_torch",):
        return REDSTONE_TORCH_OFF, 0
    if name in ("lit_redstone_torch",):
        return REDSTONE_TORCH_ON, 0
    if name in ("mob_spawner",):
        return MONSTER_SPAWNER, 0
    if name in ("stonebrick",):
        return STONE_BRICK, 0
    if name in ("snow_layer",):
        return SNOW_LAYER, 0
    if name in ("snow_block",):
        return SNOW_BLOCK, 0
    if name in ("clay", "stained_clay"):
        return CLAY, 0
    if name in ("brick_block",):
        return BRICKS, 0
    if name in ("end_stone",):
        return END_STONE, 0
    if name in ("end_bricks",):
        return END_STONE, 1
    if name in ("end_portal",):
        return END_PORTAL, 0
    if name in ("end_portal_frame",):
        return END_PORTAL_FRAME, 0
    if name in ("dragon_egg",):
        return DRAGON_EGG, 0
    if name in ("emerald_block",):
        return 171, 1
    if name in ("coal_block",):
        return 181, 1
    if name in ("iron_block",):
        return 174, 1
    if name in ("gold_block",):
        return 170, 1
    if name in ("diamond_block",):
        return 169, 1
    if name in ("lapis_block",):
        return LAPIS_BLOCK, 0
    if name in ("redstone_block",):
        return REDSTONE_ORE, 1
    if name in ("hardened_clay",):
        return CLAY, 1
    if name in ("quartz_block",):
        return SANDSTONE, 1
    if name in ("prismarine",):
        return 175, 1
    if name in ("sea_lantern",):
        return GLOWSTONE, 0
    if name in ("slime",):
        return 171, 1
    if name in ("hay_block",):
        return 170, 1
    if name in ("bone_block",):
        return 182, 1
    if name in ("nether_quartz_ore", "quartz_ore"):
        return IRON_ORE, 1

    if name in MODERN_BASE:
        return MODERN_BASE[name]
    # Alias legacy con nombres sin separador.
    alias = {
        "oakwoodstairs": WOOD_STAIRS, "stonestairs": STONE_BRICK_STAIRS,
        "stonestairs": STONE_BRICK_STAIRS, "brickstairs": BRICK_STAIRS,
        "stonestairs": STONE_BRICK_STAIRS, "mossycobblestone": MOSSY_STONE_BRICK,
        "stonebricks": STONE_BRICK, "cobblestone": COBBLE,
        "snowlayer": SNOW_LAYER, "snowblock": SNOW_BLOCK,
        "craftingtable": CRAFTING_TABLE, "enchantmenttable": ENCHANTING_TABLE,
        "brewingstand": BREWING_STAND, "redstonewire": WIRE_BASE,
        "redstonetorch": REDSTONE_TORCH_OFF, "redstonetorchoff": REDSTONE_TORCH_OFF,
        "redstonetorchon": REDSTONE_TORCH_ON, "redstonerepeater": 64,
        "leaves": LEAVES, "tallgrass": TALL_GRASS, "redflower": ROSE,
        "yellowflower": DANDELION, "waterlily": LEAVES,
        "brownmushroom": MUSHROOM_BROWN, "redmushroom": MUSHROOM_RED,
        "brownmushroomblock": MUSHROOM_BROWN_CAP, "redmushroomblock": MUSHROOM_RED_CAP,
        "mushroomstem": MUSHROOM_STALK, "water": WATER, "flowingwater": WATER,
        "lava": LAVA, "flowinglava": LAVA, "flowing_lava": LAVA, "flowing_water": WATER,
        "portal": NETHER_PORTAL, "netherportal": NETHER_PORTAL,
        "jackolantern": JACK_O_LANTERN, "jack_o_lantern": JACK_O_LANTERN,
        "pumpkin": PUMPKIN, "pumpkinstem": PUMPKIN_STEM, "melonstem": MELON_STEM,
        "melon": MELON, "sugarcane": SUGAR_CANE, "reeds": SUGAR_CANE,
        "mobspawner": MONSTER_SPAWNER, "monsterspawner": MONSTER_SPAWNER,
        "waterlily": LEAVES, "lilypad": LEAVES, "cobweb": AIR,
        "noteblock": PLANKS, "note_block": PLANKS, "music": JUKEBOX,
        "deadbush": TALL_GRASS, "vine": LEAVES, "vines": LEAVES,
        "ironbars": IRON_BARS, "glasspane": GLASS_PANE,
        "netherbrickfence": NETHER_BRICK_FENCE, "netherbrick": NETHER_BRICK,
        "netherbricks": NETHER_BRICK, "stonebrickstairs": STONE_BRICK_STAIRS,
        "netherbrickstairs": NETHER_BRICK_STAIRS, "brickslab": BRICK_SLAB,
        "stoneslab": STONE_SLAB, "woodenslab": WOOD_SLAB,
        "cobblestoneslab": COBBLE_SLAB, "stonebrickslab": STONE_BRICK_SLAB,
        "sandstoneslab": SANDSTONE_SLAB, "double_stoneslab": STONE_DOUBLE_SLAB,
        "doublestoneslab": STONE_DOUBLE_SLAB, "doublestoneslab": STONE_DOUBLE_SLAB,
        "doublewoodenslab": WOOD_DOUBLE_SLAB, "doublewoodslab": WOOD_DOUBLE_SLAB,
        "doublebrickslab": BRICK_DOUBLE_SLAB, "doublesandstoneslab": SANDSTONE_DOUBLE_SLAB,
        "ironblock": 174, "goldblock": 170, "diamondblock": 169,
        "emeraldblock": 171, "lapisblock": LAPIS_BLOCK, "coalblock": 181,
        "redstoneblock": REDSTONE_ORE, "quartzblock": SANDSTONE,
        "hardenedclay": CLAY, "stainedhardenedclay": CLAY,
        "oakplanks": PLANKS, "oaklog": LOG, "oakleaves": LEAVES,
        "oaktrapdoor": TRAPDOOR, "oakfence": FENCE, "oakfencegate": FENCE_GATE,
        "oakdoor": 60, "woodendoor": 60, "irondoor": 60,
        "stonebutton": STONE_BUTTON_UP, "woodenbutton": STONE_BUTTON_UP,
        "woodenpressureplate": WOOD_PLATE, "stonepressureplate": STONE_PLATE,
        "oakpressureplate": WOOD_PLATE, "oakbutton": STONE_BUTTON_UP,
        "oakstairs": WOOD_STAIRS, "woodstairs": WOOD_STAIRS,
        "cobblestonestairs": COBBLE_STAIRS, "brickstairs": BRICK_STAIRS,
        "sandstonestairs": STONE_BRICK_STAIRS, "quartzstairs": STONE_BRICK_STAIRS,
        "purpurstairs": STONE_BRICK_STAIRS, "purpurblock": END_STONE,
        "endstonebricks": END_STONE, "sealantern": GLOWSTONE,
        "seagrass": TALL_GRASS, "tallseagrass": TALL_GRASS, "kelp": TALL_GRASS,
        "packedice": ICE, "blueice": ICE, "frostedice": ICE,
        "snowblock": SNOW_BLOCK, "snowlayer": SNOW_LAYER,
        "powdersnow": SNOW_BLOCK, "mudbricks": CLAY,
        "mossblock": LEAVES, "mosscarpet": TALL_GRASS,
        "cryingobsidian": OBSIDIAN, "respawnanchor": OBSIDIAN,
        "target": TNT, "drykelpblock": 178, "dried_kelp_block": 178,
        "bamboo_block": PLANKS, "bamboo_planks": PLANKS,
        "mangrove_planks": PLANKS, "cherry_planks": PLANKS,
        "crimson_planks": PLANKS, "warped_planks": PLANKS,
    }
    if name in alias:
        return alias[name], (0 if alias[name] in (WATER, LAVA) and False else 1)
    # Último recurso: nombres sin guiones bajos pueden ser alias legacy.
    compact = name.replace("_", "")
    # Reintentar sin guiones bajos (p.ej. 'oakplanks', 'stonebrickslab').
    if compact != name:
        return map_state(compact, props)
    return -1, 2


def endswith_any(s: str, suffixes: tuple[str, ...]) -> bool:
    return any(s.endswith(x) for x in suffixes)


# ---------------------------------------------------------------------------
# Mapeo de IDs numéricos clásicos (.schematic)
# ---------------------------------------------------------------------------

# IDs clásicos 0..255 → MineRust (sin contar Data; ver map_legacy_id_data).
LEGACY_BASE = {
    0: AIR, 1: STONE, 2: GRASS, 3: DIRT, 4: COBBLE, 5: PLANKS, 6: LEAVES,
    7: BEDROCK, 8: WATER, 9: WATER, 10: LAVA, 11: LAVA, 12: SAND, 13: GRAVEL,
    14: GOLD_ORE, 15: IRON_ORE, 16: COAL_ORE, 17: LOG, 18: LEAVES, 19: SPONGE,
    20: GLASS, 21: LAPIS_ORE, 22: LAPIS_BLOCK, 23: FURNACE, 24: SANDSTONE,
    25: PLANKS, 26: BED, 27: POWERED_RAIL, 28: DETECTOR_RAIL,
    29: STONE, 30: AIR, 31: TALL_GRASS, 32: TALL_GRASS, 33: STONE,
    34: STONE, 35: 20, 36: AIR, 37: DANDELION, 38: ROSE, 39: MUSHROOM_BROWN,
    40: MUSHROOM_RED, 41: 170, 42: 174, 43: STONE_DOUBLE_SLAB, 44: STONE_SLAB,
    45: BRICKS, 46: TNT, 47: BOOKSHELF, 48: MOSSY_STONE_BRICK, 49: OBSIDIAN,
    50: TORCH, 51: FIRE, 52: MONSTER_SPAWNER, 53: WOOD_STAIRS, 54: CHEST,
    55: WIRE_BASE, 56: DIAMOND_ORE, 57: 169, 58: CRAFTING_TABLE, 59: WHEAT_BASE,
    60: FARMLAND_DRY, 61: FURNACE, 62: FURNACE, 63: PLANKS,
    64: 60, 65: LADDER, 66: RAIL, 67: COBBLE_STAIRS, 68: PLANKS,
    69: LEVER_OFF, 70: STONE_PLATE, 71: 60, 72: WOOD_PLATE,
    73: REDSTONE_ORE, 74: GLOWING_REDSTONE_ORE, 75: REDSTONE_TORCH_OFF,
    76: REDSTONE_TORCH_ON, 77: STONE_BUTTON_UP, 78: SNOW_LAYER, 79: ICE,
    80: SNOW_BLOCK, 81: CACTUS, 82: CLAY, 83: SUGAR_CANE, 84: JUKEBOX,
    85: FENCE, 86: PUMPKIN, 87: NETHERRACK, 88: SOUL_SAND, 89: GLOWSTONE,
    90: NETHER_PORTAL, 91: JACK_O_LANTERN, 92: CAKE, 93: 64, 94: 64,
    95: GLASS, 96: TRAPDOOR, 97: STONE_BRICK, 98: STONE_BRICK,
    99: MUSHROOM_BROWN_CAP, 100: MUSHROOM_RED_CAP, 101: IRON_BARS,
    102: GLASS_PANE, 103: MELON, 104: PUMPKIN_STEM, 105: MELON_STEM,
    106: LEAVES, 107: FENCE_GATE, 108: BRICK_STAIRS, 109: STONE_BRICK_STAIRS,
    110: MYCELIUM, 111: LEAVES, 112: NETHER_BRICK, 113: NETHER_BRICK_FENCE,
    114: NETHER_WART, 115: ENCHANTING_TABLE, 116: BREWING_STAND, 117: CAULDRON,
    118: END_PORTAL, 119: END_PORTAL_FRAME, 120: END_STONE, 121: DRAGON_EGG,
    125: WOOD_DOUBLE_SLAB, 126: WOOD_SLAB, 127: LEAVES,
    128: STONE_BRICK_STAIRS, 129: DIAMOND_ORE, 130: CHEST, 131: LEVER_OFF,
    132: WIRE_BASE, 133: 171, 134: WOOD_STAIRS, 135: WOOD_STAIRS,
    136: WOOD_STAIRS, 137: 142, 138: GLASS, 139: FENCE,
    140: AIR, 141: WHEAT_BASE, 142: WHEAT_BASE, 143: STONE_BUTTON_UP,
    144: AIR, 145: STONE_BRICK, 146: CHEST, 147: STONE_PLATE,
    148: STONE_PLATE, 149: 64, 150: 64, 151: STONE_PLATE,
    152: REDSTONE_ORE, 153: IRON_ORE, 154: FURNACE, 155: END_STONE,
    156: STONE_BRICK_STAIRS, 157: STONE_SLAB, 158: 174, 159: WOOL_COLORS["white"],
    160: GLASS, 161: LEAVES, 162: LOG, 163: WOOD_STAIRS, 164: WOOD_STAIRS,
    165: 171, 166: AIR, 167: TRAPDOOR, 168: 175, 169: GLOWSTONE,
    170: 170, 171: WOOL_COLORS["white"], 172: CLAY, 173: 181, 174: ICE,
    175: TALL_GRASS, 176: AIR,
}


def map_legacy(id_: int, data: int) -> tuple[int, int]:
    """Mapea bloque clásico (ID + metadata) a (id MineRust, kind)."""
    d = data & 0x0F
    if id_ in (35,):  # lana
        return WOOL_COLORS[COLOR_ORDER[d]], 0
    if id_ == 95:  # cristal tintado
        return GLASS, 1
    if id_ == 159:  # arcilla endurecida tintada
        return WOOL_COLORS[COLOR_ORDER[d]], 1
    if id_ == 171:  # moqueta
        return WOOL_COLORS[COLOR_ORDER[d]], 1
    if id_ == 35:
        return WOOL_COLORS[COLOR_ORDER[d]], 0
    if id_ in (251, 252):  # hormigón / hormigón en polvo (moderno legacy)
        return WOOL_COLORS[COLOR_ORDER[d]], 1
    if id_ == 44:  # losa de piedra
        if d & 0x8:
            return STONE_DOUBLE_SLAB, 1
        return STONE_SLAB, 0
    if id_ == 43:
        return STONE_DOUBLE_SLAB, 1
    if id_ == 125:
        return WOOD_DOUBLE_SLAB, 1
    if id_ == 126:
        if d & 0x8:
            return WOOD_DOUBLE_SLAB, 1
        return WOOD_SLAB, 0
    if id_ == 64:
        return (61 if d & 0x8 else 60), 0
    if id_ == 71:
        if d & 0x8:
            return 61, 1
        return 60, 1
    if id_ == 59:  # trigo
        return WHEAT_BASE + min(d, 7), 0
    if id_ == 60:  # tierra de cultivo
        return (FARMLAND_WET if d >= 7 else FARMLAND_DRY), 0
    if id_ == 78:
        return SNOW_LAYER, 0
    if id_ == 119:
        return (END_PORTAL_FRAME_EYE if d & 0x4 else END_PORTAL_FRAME), 0
    if id_ == 17:  # troncos (roble por defecto)
        return LOG, (0 if d == 0 else 1)
    if id_ == 162:
        return LOG, 1
    if id_ == 18:
        return LEAVES, (0 if d == 0 else 1)
    if id_ == 161:
        return LEAVES, 1
    if id_ == 5:
        return PLANKS, (0 if d == 0 else 1)
    if id_ == 6:
        return LEAVES, 1
    if id_ == 31 or id_ == 175:
        return TALL_GRASS, (0 if id_ == 31 else 1)
    if id_ == 38:
        return ROSE, 0
    if id_ == 37:
        return DANDELION, 0
    if id_ == 97:
        return STONE_BRICK, 1
    if id_ == 99 or id_ == 100:
        return MUSHROOM_BROWN_CAP if id_ == 99 else MUSHROOM_RED_CAP, 0
    if id_ == 107:
        return FENCE_GATE, 0
    if id_ == 112:
        return NETHER_BRICK, 0
    if id_ == 113:
        return NETHER_BRICK_FENCE, 0
    if id_ == 115:
        return ENCHANTING_TABLE, 0
    if id_ == 116:
        return BREWING_STAND, 0
    if id_ == 117:
        return CAULDRON, 0
    if id_ == 118:
        return END_PORTAL, 0
    if id_ == 120:
        return END_STONE, 0
    if id_ == 121:
        return DRAGON_EGG, 0
    if id_ in LEGACY_BASE:
        target = LEGACY_BASE[id_]
        exact = id_ in (0, 1, 2, 3, 4, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
                        18, 19, 20, 21, 22, 24, 27, 28, 35, 37, 38, 39, 40, 45,
                        46, 47, 49, 50, 51, 52, 54, 56, 58, 61, 62, 65, 66, 67,
                        69, 70, 72, 73, 75, 76, 77, 79, 80, 81, 82, 83, 84, 85,
                        86, 87, 88, 89, 90, 91, 92, 102, 103, 108, 109, 114,
                        118, 120, 121, 96)
        return target, (0 if exact else 1)
    return -1, 2

# ---------------------------------------------------------------------------
# Parseadores de formatos
# ---------------------------------------------------------------------------

def _palette_block(name: str, props: dict[str, str] | None, stats: Stats,
                   fallback: int, strict: bool) -> int:
    target, kind = map_state(name, props)
    src = name
    if props:
        src += "[" + ",".join(f"{k}={v}" for k, v in sorted(props.items())) + "]"
    if target < 0 or kind == 2:
        if strict:
            raise NBTError(
                f"bloque sin equivalencia en MineRust: '{src}' "
                f"(usa --fallback o quita --strict)"
            )
        stats.add(src, fallback, 2)
        return fallback
    stats.add(src, target, kind)
    return target


def _parse_sponge(root: dict, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    version = int(root.get("Version", 1))
    palette_src = root
    if isinstance(root.get("Blocks"), dict):
        blocks_obj = root["Blocks"]
        palette_src = blocks_obj
        # En Sponge v3 las dimensiones siguen en la raíz.
        data = blocks_obj.get("Data") or blocks_obj.get("BlockData")
    elif isinstance(root.get("Blocks"), (bytes, bytearray)):
        # Variante rara: .schem con campos de bloque clásicos + Palette.
        return _parse_classic(root, stats, fallback, strict)
    else:
        data = root.get("BlockData")
    if data is None:
        palette_src = root if "Palette" in root else root.get("Blocks", {})
        data = palette_src.get("Data") if isinstance(palette_src, dict) else None
    if data is None:
        raise NBTError("Schematic Sponge sin BlockData/Data")
    palette = palette_src.get("Palette")
    if not isinstance(palette, dict) or not palette:
        raise NBTError("Schematic Sponge sin Palette")
    w = int(root.get("Width", 0)); h = int(root.get("Height", 0)); l = int(root.get("Length", 0))
    if w <= 0 or h <= 0 or l <= 0:
        raise NBTError(f"dimensiones Sponge inválidas: {w}×{h}×{l}")
    # Ordenar paleta por índice para decodificar directo a bloque.
    by_idx: list[int] = [0] * (max(int(v) for v in palette.values()) + 1)
    seen_idx = set()
    for name, idx in palette.items():
        idx = int(idx)
        if idx < 0 or idx >= len(by_idx):
            raise NBTError("índice de paleta Sponge fuera de rango")
        if idx not in seen_idx:
            seen_idx.add(idx)
            # El nombre en la paleta puede ser una cadena con propiedades.
            base, props = _parse_state_string(str(name))
            by_idx[idx] = _palette_block(base, props, stats, fallback, strict)
    total = w * h * l
    # Decodificar VarInts (LEB128 sin signo, 7 bits).
    raw = bytes(data)
    blocks = bytearray(total)
    pos = 0
    for i in range(total):
        value = 0
        shift = 0
        while True:
            if pos >= len(raw):
                raise NBTError("BlockData Sponge truncado")
            b = raw[pos]; pos += 1
            value |= (b & 0x7F) << shift
            if not (b & 0x80):
                break
            shift += 7
            if shift > 35:
                raise NBTError("VarInt Sponge inválido")
        if value >= len(by_idx):
            raise NBTError(f"índice de paleta Sponge fuera de rango: {value}")
        blocks[i] = by_idx[value]
    if pos < len(raw) and any(b != 0 for b in raw[pos:]):
        # Algunos exportadores añaden bytes de relleno; avisamos solo si hay datos.
        pass
    return Volume(w, h, l, blocks), f"Sponge Schematic v{version}"


def _parse_classic(root: dict, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    w = int(root.get("Width", 0)); h = int(root.get("Height", 0)); l = int(root.get("Length", 0))
    if w <= 0 or h <= 0 or l <= 0:
        raise NBTError(f"dimensiones .schematic inválidas: {w}×{h}×{l}")
    total = w * h * l
    raw = bytes(root.get("Blocks", b""))
    if len(raw) != total:
        raise NBTError(f".schematic: Blocks mide {len(raw)} y se esperaban {total}")
    data_raw = root.get("Data")
    data = bytes(data_raw) if data_raw is not None else bytes(total)
    if len(data) < total:
        data = data + bytes(total - len(data))
    add_raw = root.get("AddBlocks")
    add = bytes(add_raw) if add_raw is not None else None
    blocks = bytearray(total)
    cache: dict[tuple[int, int], int] = {}
    for i in range(total):
        bid = raw[i]
        if add is not None:
            nib = add[i // 2] if i // 2 < len(add) else 0
            high = (nib & 0x0F) if (i % 2 == 0) else ((nib >> 4) & 0x0F)
            bid |= (high & 0x0F) << 8
        d = data[i]
        key = (bid, d & 0x0F)
        if key not in cache:
            target, kind = map_legacy(bid, d)
            src = f"legacy:{bid}:{d & 0x0F}"
            if target < 0 or kind == 2:
                if strict:
                    raise NBTError(f"bloque legacy sin equivalencia: id={bid} data={d & 0x0F}")
                stats.add(src, fallback, 2)
                cache[key] = fallback
            else:
                stats.add(src, target, kind)
                cache[key] = target
        blocks[i] = cache[key]
    return Volume(w, h, l, blocks), "MCEdit/WorldEdit .schematic clásico"


def _parse_vanilla_structure(root: dict, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    size = root.get("size")
    if not isinstance(size, list) or len(size) != 3:
        raise NBTError("estructura NBT sin campo size[3]")
    w, h, l = [int(x) for x in size]
    if w <= 0 or h <= 0 or l <= 0 or w > 2048 or h > 2048 or l > 2048:
        raise NBTError(f"dimensiones de estructura NBT inválidas: {w}×{h}×{l}")
    palette = root.get("palette")
    blocks_list = root.get("blocks")
    if not isinstance(palette, list) or not isinstance(blocks_list, list):
        raise NBTError("estructura NBT sin palette/blocks")
    palette_ids: list[int] = []
    for entry in palette:
        if isinstance(entry, dict):
            name = str(entry.get("Name", "minecraft:air"))
            props_raw = entry.get("Properties") or {}
            props = {str(k).lower(): str(v).lower() for k, v in props_raw.items()} if isinstance(props_raw, dict) else {}
            base, parsed_props = _parse_state_string(name)
            if not props:
                props = parsed_props
            palette_ids.append(_palette_block(base, props, stats, fallback, strict))
        elif isinstance(entry, str):
            t, kind = map_state_string(entry)
            src = entry
            if t < 0 or kind == 2:
                if strict:
                    raise NBTError(f"bloque sin equivalencia: '{src}'")
                stats.add(src, fallback, 2)
                palette_ids.append(fallback)
            else:
                stats.add(src, t, kind)
                palette_ids.append(t)
        else:
            palette_ids.append(AIR)
    total = w * h * l
    blocks = bytearray(total)
    for b in blocks_list:
        if not isinstance(b, dict):
            continue
        pos = b.get("pos")
        if not isinstance(pos, list) or len(pos) != 3:
            continue
        x, y, z = [int(v) for v in pos]
        state = int(b.get("state", 0))
        if 0 <= x < w and 0 <= y < h and 0 <= z < l and 0 <= state < len(palette_ids):
            blocks[x + w * (z + l * y)] = palette_ids[state]
    return Volume(w, h, l, blocks), "Estructura vanilla (.nbt)"


def _litematic_unpack(longs: list[int], count: int, bits: int) -> list[int]:
    if bits < 1:
        bits = 1
    mask = (1 << bits) - 1
    total_bits = count * bits
    need_longs = (total_bits + 63) // 64
    if len(longs) < need_longs:
        raise NBTError(f"BlockStates litematic truncado ({len(longs)} < {need_longs} longs)")
    out = [0] * count
    for i in range(count):
        start_bit = i * bits
        start_arr = start_bit >> 6
        start_off = start_bit & 63
        end_arr = (start_bit + bits - 1) >> 6
        if start_arr == end_arr:
            out[i] = (longs[start_arr] >> start_off) & mask
        else:
            low = longs[start_arr] >> start_off
            high_bits = bits - (64 - start_off)
            high = longs[end_arr] & ((1 << high_bits) - 1)
            out[i] = (low | (high << (64 - start_off))) & mask
    return out


def _parse_litematic(root: dict, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    regions = root.get("Regions")
    if not isinstance(regions, dict) or not regions:
        raise NBTError("archivo .litematic sin regiones")
    # Calcular caja global en coordenadas relativas al origen del esquema.
    parsed_regions = []
    min_x = min_y = min_z = 1 << 30
    max_x = max_y = max_z = -(1 << 30)
    for rname, reg in regions.items():
        if not isinstance(reg, dict):
            continue
        pos = reg.get("Position") or {}
        size = reg.get("Size") or {}
        px, py, pz = int(pos.get("x", 0)), int(pos.get("y", 0)), int(pos.get("z", 0))
        sx, sy, sz = int(size.get("x", 0)), int(size.get("y", 0)), int(size.get("z", 0))
        if sx == 0 or sy == 0 or sz == 0:
            continue
        x0, x1 = (px, px + sx) if sx > 0 else (px + sx, px)
        y0, y1 = (py, py + sy) if sy > 0 else (py + sy, py)
        z0, z1 = (pz, pz + sz) if sz > 0 else (pz + sz, pz)
        sx, sy, sz = abs(sx), abs(sy), abs(sz)
        palette = reg.get("BlockStatePalette")
        states_raw = reg.get("BlockStates")
        if not isinstance(palette, list) or not isinstance(states_raw, list):
            raise NBTError(f"región litematic '{rname}' sin BlockStatePalette/BlockStates")
        palette_ids: list[int] = []
        for entry in palette:
            if isinstance(entry, dict):
                name = str(entry.get("Name", "minecraft:air"))
                props_raw = entry.get("Properties") or {}
                props = {str(k).lower(): str(v).lower() for k, v in props_raw.items()} if isinstance(props_raw, dict) else {}
                base, parsed_props = _parse_state_string(name)
                if not props:
                    props = parsed_props
                palette_ids.append(_palette_block(base, props, stats, fallback, strict))
            else:
                t, kind = map_state_string(str(entry))
                if t < 0 or kind == 2:
                    if strict:
                        raise NBTError(f"bloque sin equivalencia: '{entry}'")
                    stats.add(str(entry), fallback, 2)
                    t = fallback
                else:
                    stats.add(str(entry), t, kind)
                palette_ids.append(t)
        bits = max(2, (len(palette_ids) - 1).bit_length()) if len(palette_ids) > 2 else 2
        # Algunos guardados usan 1 bit para 2 entradas (litematica >=0.12
        # usa max(2,...) pero aceptamos ambos si el array no alcanza).
        states_u = _litematic_unpack(states_raw, sx * sy * sz, bits)
        parsed_regions.append((x0, y0, z0, sx, sy, sz, palette_ids, states_u))
        min_x = min(min_x, x0); max_x = max(max_x, x1)
        min_y = min(min_y, y0); max_y = max(max_y, y1)
        min_z = min(min_z, z0); max_z = max(max_z, z1)
    if not parsed_regions:
        raise NBTError("litematic sin regiones válidas")
    w, h, l = max_x - min_x, max_y - min_y, max_z - min_z
    if w > 2048 or h > 2048 or l > 2048:
        raise NBTError(f"litematic demasiado grande: {w}×{h}×{l}")
    blocks = bytearray(w * h * l)
    for (rx, ry, rz, sx, sy, sz, palette_ids, states) in parsed_regions:
        ox, oy, oz = rx - min_x, ry - min_y, rz - min_z
        # Orden litematic: x más rápido, luego z, luego y.
        for y in range(sy):
            for z in range(sz):
                dst_base = (oy + y) * l * w + (oz + z) * w + ox
                src_base = y * sz * sx + z * sx
                for x in range(sx):
                    st = states[src_base + x]
                    if st < len(palette_ids):
                        blocks[dst_base + x] = palette_ids[st]
    return Volume(w, h, l, blocks), "Litematica (.litematic)"


def parse_minecraft_file(path: str, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    root = read_nbt_file(path)
    # Detección por estructura del NBT.
    if isinstance(root.get("Regions"), dict):
        return _parse_litematic(root, stats, fallback, strict)
    if "Palette" in root and ("BlockData" in root or isinstance(root.get("Blocks"), dict)):
        return _parse_sponge(root, stats, fallback, strict)
    if isinstance(root.get("Blocks"), dict) and "Palette" in root["Blocks"] and (
        "Data" in root["Blocks"] or "BlockData" in root["Blocks"]
    ):
        return _parse_sponge(root, stats, fallback, strict)
    if isinstance(root.get("Blocks"), (bytes, bytearray)) and "Width" in root and "Height" in root:
        if "Palette" in root:
            # .schem raro con Blocks clásico y Palette
            return _parse_classic(root, stats, fallback, strict)
        return _parse_classic(root, stats, fallback, strict)
    if "palette" in root and "blocks" in root and "size" in root:
        return _parse_vanilla_structure(root, stats, fallback, strict)
    raise NBTError(
        "NBT no reconocido como .schematic, .schem (Sponge v1/v2/v3), "
        "estructura vanilla .nbt o .litematic. "
        "(Los formatos Bedrock little-endian y mundos completos .mca aún no están soportados.)"
    )

# ---------------------------------------------------------------------------
# Transformaciones, recorte, E/S .mcstruct y llamada a MapForge
# ---------------------------------------------------------------------------

def trim_volume(vol: Volume) -> Volume:
    w, h, l = vol.sx, vol.sy, vol.sz
    min_x, min_y, min_z = w, h, l
    max_x = max_y = max_z = -1
    for y in range(h):
        for z in range(l):
            base = z + l * y
            for x in range(w):
                if vol.blocks[x + w * base] != AIR:
                    if x < min_x: min_x = x
                    if x > max_x: max_x = x
                    if y < min_y: min_y = y
                    if y > max_y: max_y = y
                    if z < min_z: min_z = z
                    if z > max_z: max_z = z
    if max_x < 0:
        return Volume(1, 1, 1)
    nw, nh, nl = max_x - min_x + 1, max_y - min_y + 1, max_z - min_z + 1
    out = Volume(nw, nh, nl)
    for y in range(nh):
        for z in range(nl):
            for x in range(nw):
                b = vol.get(min_x + x, min_y + y, min_z + z)
                if b != AIR:
                    out.set(x, y, z, b)
    return out


def transform_volume(vol: Volume, rotate: int = 0, mirror: str = "") -> Volume:
    out = vol
    if rotate % 360:
        turns = (rotate // 90) % 4
        for _ in range(turns):
            w, h, l = out.sx, out.sy, out.sz
            nw, nl = l, w
            blocks = bytearray(w * h * l)
            for y in range(h):
                for z in range(l):
                    for x in range(w):
                        b = out.get(x, y, z)
                        # Rotación 90° horaria vista desde arriba:
                        # (x,z) -> (l-1-z, x)
                        nx, nz = l - 1 - z, x
                        blocks[nx + nw * (nz + nl * y)] = b
            out = Volume(nw, h, nl, blocks)
    if mirror in ("x", "z"):
        w, h, l = out.sx, out.sy, out.sz
        blocks = bytearray(w * h * l)
        for y in range(h):
            for z in range(l):
                for x in range(w):
                    b = out.get(x, y, z)
                    nx = (w - 1 - x) if mirror == "x" else x
                    nz = (l - 1 - z) if mirror == "z" else z
                    blocks[nx + w * (nz + l * y)] = b
        out = Volume(w, h, l, blocks)
    return out


def write_mcstruct(path: str, name: str, vol: Volume) -> None:
    w, h, l = vol.sx, vol.sy, vol.sz
    total = w * h * l
    if total > 512 * 1024 * 1024:
        raise ValueError("volumen demasiado grande para .mcstruct")
    clean = " ".join(name.split())[:64] or "Estructura"
    raw = clean.encode("utf-8")
    out = bytearray()
    out += b"MCFS"
    out += struct.pack("<H", 1)
    out += struct.pack("<III", w, h, l)
    out += struct.pack("<H", len(raw))
    out += raw
    out += struct.pack("<I", total)
    i = 0
    while i < total:
        b = vol.blocks[i]
        run = 1
        while i + run < total and vol.blocks[i + run] == b and run < 0xFFFFFFFF:
            run += 1
        out += struct.pack("<I", run)
        out.append(b)
        i += run
    p = Path(path)
    if p.parent and str(p.parent) not in ("", "."):
        p.parent.mkdir(parents=True, exist_ok=True)
    tmp = str(p) + ".tmp"
    with open(tmp, "wb") as f:
        f.write(out)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def find_mapforge_binary() -> str:
    env = os.environ.get("MAPFORGE_BIN")
    if env and Path(env).is_file():
        return env
    here = Path(__file__).resolve().parent
    root = here.parent
    candidates = [
        here / "target" / "release" / "mapforge",
        here / "target" / "debug" / "mapforge",
        root / "target" / "release" / "mapforge",
        root / "target" / "debug" / "mapforge",
    ]
    for c in candidates:
        if c.is_file() and os.access(c, os.X_OK):
            return str(c)
    found = shutil.which("mapforge")
    if found:
        return found
    raise RuntimeError(
        "no se encontró el binario MapForge. Compílalo con "
        "`cargo build --release --manifest-path mapforge/Cargo.toml` "
        "o indica MAPFORGE_BIN=/ruta/mapforge. Para generar solo .mcstruct no hace falta."
    )


def run_mapforge(args: list[str], *, capture: bool = False) -> subprocess.CompletedProcess:
    bin_path = find_mapforge_binary()
    proc = subprocess.run([bin_path] + args, text=True, capture_output=True)
    if proc.returncode != 0:
        msg = (proc.stderr or proc.stdout or "").strip()
        raise RuntimeError(f"MapForge falló ({' '.join(args)}): {msg}")
    if not capture and proc.stdout:
        print(proc.stdout.rstrip())
    return proc


def choose_spawn(origin: tuple[int, int, int], vol: Volume) -> tuple[float, float, float, float]:
    """Elige un spawn en el suelo (y=5.0) fuera de la construcción."""
    ox, _oy, oz = origin
    w, l = vol.sx, vol.sz
    cx = ox + w // 2
    cz = oz + l // 2
    candidates = [
        (cx, min(190, oz + l + 5), 0.0),       # sur, mirando al norte
        (cx, max(1, oz - 5), 180.0),           # norte, mirando al sur
        (min(190, ox + w + 5), cz, 270.0),     # este, mirando al oeste
        (max(1, ox - 5), cz, 90.0),            # oeste, mirando al este
        (8, 8, 315.0),
        (183, 183, 45.0),
        (8, 183, 45.0),
        (183, 8, 225.0),
    ]
    for x, z, yaw in candidates:
        if 1 <= x <= 190 and 1 <= z <= 190:
            inside = ox <= x < ox + w and oz <= z < oz + l
            if not inside:
                return (x + 0.5, 5.0, z + 0.5, yaw)
    return (96.5, 5.0, 168.5, 0.0)


def parse_triplet(s: str) -> tuple[int, int, int]:
    parts = s.split(",")
    if len(parts) != 3:
        raise argparse.ArgumentTypeError("debe ser x,y,z")
    try:
        return int(parts[0]), int(parts[1]), int(parts[2])
    except ValueError as e:
        raise argparse.ArgumentTypeError("coordenadas enteras x,y,z") from e


def parse_block_arg(s: str) -> int:
    s = s.strip().lower()
    try:
        v = int(s)
        if 0 <= v <= 196:
            return v
        raise argparse.ArgumentTypeError("ID de bloque fuera de 0..196")
    except ValueError:
        pass
    if s in MINERUST_NAMES:
        return MINERUST_NAMES[s]
    if s.replace(" ", "_") in MINERUST_NAMES:
        return MINERUST_NAMES[s.replace(" ", "_")]
    raise argparse.ArgumentTypeError(f"bloque MineRust desconocido: '{s}'")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        prog="mc_import.py",
        description="Convierte construcciones de Minecraft (.schematic/.schem/.nbt/.litematic) "
                    "a MineRust (.mcstruct/.mcworld) mediante MapForge.",
        epilog="Formatos: .schematic clásico, Sponge .schem v1/v2/v3, estructura vanilla .nbt y .litematic.",
    )
    ap.add_argument("input", help="archivo de Minecraft (.schematic, .schem, .nbt, .litematic)")
    ap.add_argument("--out", metavar="ARCHIVO",
                    help="salida: .mcstruct (estructura) o .mcworld (mapa plano nuevo con la construcción)")
    ap.add_argument("--map", metavar="MAPA.mcworld",
                    help="inserta la construcción en un mapa MineRust existente (usa MapForge place)")
    ap.add_argument("--at", metavar="X,Y,Z", type=parse_triplet,
                    help="esquina mínima donde colocar (por defecto centrada; en mapa nuevo y=5)")
    ap.add_argument("--name", default=None, help="nombre del mundo/estructura (defecto: nombre del archivo)")
    ap.add_argument("--seed", type=int, default=1337, help="semilla del mapa nuevo (defecto 1337)")
    ap.add_argument("--rotate", type=int, choices=[0, 90, 180, 270], default=0,
                    help="girar la construcción 90/180/270° (horario visto desde arriba)")
    ap.add_argument("--mirror", choices=["x", "z"], default=None, help="espejar en X o Z")
    ap.add_argument("--trim", action="store_true", help="recortar el aire sobrante alrededor")
    ap.add_argument("--fallback", type=parse_block_arg, default=STONE,
                    help="bloque MineRust para bloques desconocidos (defecto: stone)")
    ap.add_argument("--strict", action="store_true",
                    help="abortar si aparece un bloque sin equivalencia en MineRust")
    ap.add_argument("--structure", metavar="ARCHIVO.mcstruct",
                    help="guardar además una copia reutilizable .mcstruct")
    ap.add_argument("--quiet", action="store_true", help="solo imprimir resumen breve")
    args = ap.parse_args(argv)

    if not args.out and not args.map and not args.structure:
        ap.error("indica --out (archivo .mcstruct/.mcworld), --map (mapa existente) o --structure")

    stats = Stats()
    try:
        vol, source_desc = parse_minecraft_file(args.input, stats, args.fallback, args.strict)
    except (NBTError, OSError, ValueError) as e:
        print(f"Error: {e}", file=sys.stderr)
        return 1
    if args.trim:
        vol = trim_volume(vol)
    if args.rotate or args.mirror:
        vol = transform_volume(vol, args.rotate, args.mirror or "")
    name = args.name or Path(args.input).stem or "Estructura importada"

    print(f"Entrada: {args.input} · {source_desc}")
    print(f"Volumen: {vol.sx}×{vol.sy}×{vol.sz} ({vol.non_air()} bloques no vacíos de {len(vol.blocks)})")
    if not args.quiet:
        for line in stats.format_report():
            print(line)

    if args.strict and stats.totals()[2] > 0:
        print("Error: --strict activo y hay bloques desconocidos", file=sys.stderr)
        return 1

    wrote = False
    struct_path = args.structure
    out = args.out
    out_is_map = bool(out and out.lower().endswith(".mcworld"))
    out_is_struct = bool(out and not out_is_map)

    try:
        if out_is_struct:
            write_mcstruct(out, name, vol)
            print(f"Estructura guardada: {out}")
            wrote = True
        if struct_path and struct_path != out:
            write_mcstruct(struct_path, name, vol)
            print(f"Estructura guardada: {struct_path}")
            wrote = True

        if out_is_map or args.map:
            # Límites del mapa MineRust 192×192×128: y=5 es la primera capa utilizable.
            if vol.sx > 192 or vol.sz > 192 or vol.sy > 123:
                raise RuntimeError(
                    f"la construcción {vol.sx}×{vol.sy}×{vol.sz} no cabe en un mapa MineRust "
                    "192×192×128 (máx. 192×123×192 desde y=5). Recorta/selecciona una región menor "
                    "o guárdala solo como .mcstruct."
                )
            if out_is_map:
                target = out
                if args.at is not None:
                    ox, oy, oz = args.at
                else:
                    ox = (192 - vol.sx) // 2
                    oy = 5
                    oz = (192 - vol.sz) // 2
                run_mapforge(["blank", "--out", target, "--name", name, "--seed", str(args.seed)])
                tmp_struct = struct_path if struct_path else tempfile.mktemp(prefix="mapforge_import_", suffix=".mcstruct")
                keep = bool(struct_path)
                try:
                    write_mcstruct(tmp_struct, name, vol)
                    run_mapforge(["place", target, tmp_struct, str(ox), str(oy), str(oz)])
                finally:
                    if not keep:
                        try:
                            os.remove(tmp_struct)
                        except OSError:
                            pass
                if args.at is None:
                    sx, sy, sz, yaw = choose_spawn((ox, oy, oz), vol)
                    run_mapforge(["spawn", target, f"{sx:.2f}", f"{sy:.2f}", f"{sz:.2f}", f"{yaw:.1f}"])
                    print(f"Spawn fijado en ({sx:.1f},{sy:.1f},{sz:.1f}) mirando hacia la construcción.")
                print(f"Mapa creado: {target} (construcción en {ox},{oy},{oz})")
                wrote = True
            map_path = args.map
            if map_path:
                if args.at is not None:
                    ox, oy, oz = args.at
                else:
                    ox = (192 - vol.sx) // 2
                    oy = 5
                    oz = (192 - vol.sz) // 2
                tmp_struct = struct_path if struct_path else tempfile.mktemp(prefix="mapforge_import_", suffix=".mcstruct")
                keep = bool(struct_path)
                try:
                    if not keep:
                        write_mcstruct(tmp_struct, name, vol)
                    run_mapforge(["place", map_path, tmp_struct, str(ox), str(oy), str(oz)])
                finally:
                    if not keep:
                        try:
                            os.remove(tmp_struct)
                        except OSError:
                            pass
                print(f"Mapa actualizado: {map_path} (construcción en {ox},{oy},{oz})")
                wrote = True
    except (RuntimeError, ValueError, OSError) as e:
        print(f"Error: {e}", file=sys.stderr)
        return 1

    if not wrote:
        print("Error: no se generó ninguna salida", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
