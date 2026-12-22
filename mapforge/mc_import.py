#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""MapForge mc_import — importa construcciones y mapas de Minecraft a MineRust.

Formatos de entrada soportados (solo biblioteca estándar de Python):
  * .schematic    MCEdit / WorldEdit clásico (IDs 0..255 + Data + AddBlocks)
  * .schem        Sponge Schematic v1, v2 y v3 (WorldEdit moderno)
  * .nbt          Estructura vanilla (structure block / data pack / /structure)
  * .litematic    Litematica (regiones, paleta y BlockStates empaquetados)
  * .mcstructure  Estructura de Bedrock Edition (NBT little-endian)

Los bloques modernos sin equivalente directo en MineRust (deepslate, tuff,
blackstone, cobre, madera de mangrove/cherry/bamboo/pale oak, sculk,
amatista, bloques coloreados, etc.) se sustituyen por el bloque más parecido
y se informa de todos los mapeos aproximados.

Salidas:
  * .mcstruct   estructura reutilizable de MapForge
  * .mcworld    mapa plano nuevo de MineRust 192×192×256 (vía MapForge)
  * --map       inserta la construcción en un .mcworld existente (vía MapForge)

Ejemplos:
  python3 mapforge/mc_import.py castillo.schem --out castillo.mcstruct
  python3 mapforge/mc_import.py castillo.schem --out castillo.mcworld --name "Castillo"
  python3 mapforge/mc_import.py torre.schematic --map mundo.mcworld --at 20,5,30
  python3 mapforge/mc_import.py casa.mcstructure --out casa.mcstruct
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
import zlib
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
    "lightgray": "light_gray", "lightblue": "light_blue",
    "darkgray": "gray", "dark_grey": "gray", "dark_gray": "gray",
}

# Límites de seguridad para archivos y volúmenes (evitan OOM ante NBT
# corruptos o maliciosos; las construcciones normales quedan muy lejos).
MAX_NBT_BYTES = 512 * 1024 * 1024
MAX_DIM = 2048
MAX_VOLUME = 128 * 1024 * 1024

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
    def __init__(self, data: bytes, endian: str = ">"):
        self.data = data
        self.pos = 0
        self.endian = endian

    def need(self, n: int) -> None:
        if n < 0 or self.pos + n > len(self.data):
            raise NBTError(f"NBT truncado en el byte {self.pos} (faltan {n})")

    def unpack(self, fmt: str, size: int):
        self.need(size)
        if self.endian == "<" and fmt.startswith(">"):
            fmt = "<" + fmt[1:]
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
        v = struct.unpack_from(f"{self.endian}Q", self.data, self.pos)[0]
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
            # NBT/Java usa Modified UTF-8: los pares surrogados (emojis en
            # carteles, nombres de entidades…) o NUL como C0 80 no son UTF-8
            # estricto. Decodificarlos evita rechazar archivos válidos.
            try:
                fixed = raw.replace(b"\xc0\x80", b"\x00")
                text = fixed.decode("utf-8", errors="surrogatepass")
                return text.encode("utf-16-le", "surrogatepass").decode(
                    "utf-16-le", errors="replace"
                )
            except UnicodeError:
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
            vals = struct.unpack_from(f"{self.endian}{n}i", self.data, self.pos)
            self.pos += 4 * n
            return list(vals)
        if tag == 12:
            n = self.length()
            if n * 8 > len(self.data) - self.pos:
                raise NBTError("LongArray NBT truncado")
            vals = struct.unpack_from(f"{self.endian}{n}Q", self.data, self.pos)
            self.pos += 8 * n
            return list(vals)
        raise NBTError(f"etiqueta NBT desconocida: {tag}")


def read_nbt_raw(path: str) -> bytes:
    """Lee un archivo NBT y descomprime gzip/zlib con límites de seguridad."""
    import io
    try:
        raw = Path(path).read_bytes()
    except OSError as e:
        raise NBTError(f"no se pudo leer '{path}': {e}") from e
    if raw[:2] == b"\x1f\x8b":
        try:
            with gzip.GzipFile(fileobj=io.BytesIO(raw)) as gz:
                raw = gz.read(MAX_NBT_BYTES + 1)
        except (OSError, EOFError, zlib.error) as e:
            raise NBTError(f"gzip corrupto en '{path}': {e}") from e
    elif raw[:2] in (b"\x78\x9c", b"\x78\xda", b"\x78\x01"):
        try:
            obj = zlib.decompressobj()
            raw = obj.decompress(raw, MAX_NBT_BYTES + 1)
        except zlib.error as e:
            raise NBTError(f"zlib corrupto en '{path}': {e}") from e
    if len(raw) > MAX_NBT_BYTES:
        raise NBTError(f"NBT demasiado grande (>{MAX_NBT_BYTES} bytes): '{path}'")
    return raw


def _decode_nbt_root(raw: bytes, endian: str, path: str = "") -> dict:
    r = _NBTReader(raw, endian)
    try:
        root_tag = r.u8()
    except NBTError as e:
        raise NBTError(f"archivo NBT vacío o truncado: {path or e}") from e
    if root_tag != 10:
        where = f" en '{path}'" if path else ""
        order = "little-endian (Bedrock)" if endian == "<" else "big-endian (Java)"
        raise NBTError(
            f"el NBT raíz no es un compuesto (tag {root_tag}, {order}){where}; "
            "¿es un formato no soportado?"
        )
    _root_name = r.string()
    root = r.payload(10)
    if not isinstance(root, dict):
        raise NBTError("raíz NBT inválida")
    return root


def read_nbt_file(path: str) -> dict:
    raw = read_nbt_raw(path)
    return _decode_nbt_root(raw, ">", path)


def read_nbt_file_le(path: str) -> dict:
    raw = read_nbt_raw(path)
    # Los .mcstructure de Bedrock suelen tener raíz compuesta con nombre vacío.
    return _decode_nbt_root(raw, "<", path)


# ---------------------------------------------------------------------------
# Volumen y estadísticas
# ---------------------------------------------------------------------------

def _check_dims(w: int, h: int, l: int, what: str) -> None:
    if w <= 0 or h <= 0 or l <= 0:
        raise NBTError(f"dimensiones {what} inválidas: {w}×{h}×{l}")
    if w > MAX_DIM or h > MAX_DIM or l > MAX_DIM:
        raise NBTError(f"dimensiones {what} demasiado grandes: {w}×{h}×{l} (máx {MAX_DIM})")
    if w * h * l > MAX_VOLUME:
        raise NBTError(f"volumen {what} demasiado grande: {w}×{h}×{l} (> {MAX_VOLUME} celdas)")


def _triple_ints(value, what: str) -> tuple[int, int, int]:
    if isinstance(value, (list, tuple)) and len(value) == 3:
        try:
            return int(value[0]), int(value[1]), int(value[2])
        except (TypeError, ValueError):
            pass
    raise NBTError(f"{what}: se esperaba una terna de enteros")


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
        for kind, title in ((2, "Desconocidos (usaron fallback)"),
                            (1, "Aproximados (sustituidos por bloques similares)")):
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
    "obsidian": (OBSIDIAN, 0),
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

# Ampliación para Minecraft moderno (1.13–1.21+): bloques sin equivalente
# exacto en MineRust que se sustituyen por el bloque más parecido.
MODERN_BASE.update({
    # Nombres legacy/raros que deben seguir siendo exactos o cuasi-exactos
    "stonebrick": (STONE_BRICK, 0), "stone_bricks": (STONE_BRICK, 0),
    "snow_layer": (SNOW_LAYER, 0), "snow_block": (SNOW_BLOCK, 0),
    "brick_block": (BRICKS, 0), "end_bricks": (END_STONE, 1),
    "monster_egg": (STONE, 1), "mob_spawner": (MONSTER_SPAWNER, 0),
    "deadbush": (TALL_GRASS, 1), "waterlily": (LEAVES, 1),
    "tallgrass": (TALL_GRASS, 1), "double_plant": (TALL_GRASS, 1),
    "red_flower": (ROSE, 1), "yellow_flower": (DANDELION, 0),
    "stone_slab": (STONE_SLAB, 0), "double_stone_slab": (STONE_DOUBLE_SLAB, 1),
    "wooden_slab": (WOOD_SLAB, 0), "double_wooden_slab": (WOOD_DOUBLE_SLAB, 1),
    "hardened_clay": (CLAY, 1), "stained_hardened_clay": (CLAY, 1),
    # Deepslate / tuff / blackstone / calcite
    "deepslate": (STONE, 1), "cobbled_deepslate": (COBBLE, 1),
    "polished_deepslate": (STONE, 1), "deepslate_bricks": (STONE_BRICK, 1),
    "cracked_deepslate_bricks": (CRACKED_STONE_BRICK, 1),
    "deepslate_tiles": (STONE_BRICK, 1), "cracked_deepslate_tiles": (CRACKED_STONE_BRICK, 1),
    "chiseled_deepslate": (STONE_BRICK, 1), "reinforced_deepslate": (STONE_BRICK, 1),
    "tuff": (STONE, 1), "polished_tuff": (STONE, 1),
    "tuff_bricks": (STONE_BRICK, 1), "chiseled_tuff": (STONE_BRICK, 1),
    "chiseled_tuff_bricks": (STONE_BRICK, 1),
    "blackstone": (STONE, 1), "polished_blackstone": (STONE, 1),
    "chiseled_polished_blackstone": (STONE_BRICK, 1),
    "polished_blackstone_bricks": (STONE_BRICK, 1),
    "cracked_polished_blackstone_bricks": (CRACKED_STONE_BRICK, 1),
    "gilded_blackstone": (GOLD_ORE, 1), "calcite": (STONE, 1),
    "dripstone_block": (STONE, 1), "pointed_dripstone": (STONE, 1),
    # Madera / plantas modernas (las familias de especie se resuelven aparte)
    "azalea": (LEAVES, 1), "flowering_azalea": (LEAVES, 1),
    "azalea_leaves": (LEAVES, 1), "flowering_azalea_leaves": (LEAVES, 1),
    "mangrove_roots": (LOG, 1), "muddy_mangrove_roots": (DIRT, 1),
    "mangrove_propagule": (LEAVES, 1),
    "bamboo_block": (LOG, 1), "stripped_bamboo_block": (LOG, 1),
    "bamboo_planks": (PLANKS, 1), "bamboo_mosaic": (PLANKS, 1),
    "bamboo_sapling": (SUGAR_CANE, 1), "bamboo": (SUGAR_CANE, 1),
    "pale_moss_block": (LEAVES, 1), "pale_moss_carpet": (TALL_GRASS, 1),
    "pale_hanging_moss": (LEAVES, 1), "leaf_litter": (TALL_GRASS, 1),
    "moss_block": (LEAVES, 1), "moss_carpet": (TALL_GRASS, 1),
    # Nether / crimson / warped
    "nether_sprouts": (TALL_GRASS, 1), "crimson_nylium": (NETHERRACK, 1),
    "warped_nylium": (175, 1), "warped_wart_block": (175, 1),
    "crimson_fungus": (MUSHROOM_RED, 1), "warped_fungus": (MUSHROOM_BROWN, 1),
    "twisting_vines": (LEAVES, 1), "twisting_vines_plant": (LEAVES, 1),
    "weeping_vines": (LEAVES, 1), "weeping_vines_plant": (LEAVES, 1),
    "nether_wart_block": (180, 1), "shroomlight": (GLOWSTONE, 1),
    "soul_fire": (FIRE, 1), "soul_soil": (SOUL_SAND, 1),
    "magma_block": (NETHERRACK, 1), "bone_block": (SANDSTONE, 1),
    "crying_obsidian": (OBSIDIAN, 1), "respawn_anchor": (OBSIDIAN, 1),
    "lodestone": (174, 1), "netherite_block": (181, 1),
    "ancient_debris": (OBSIDIAN, 1), "basalt": (STONE, 1),
    "polished_basalt": (STONE, 1), "smooth_basalt": (STONE, 1),
    # Océano / cuevas / amatista / sculk / luces
    "prismarine": (175, 1), "prismarine_bricks": (175, 1),
    "dark_prismarine": (175, 1),
    "amethyst_block": (176, 1), "budding_amethyst": (176, 1),
    "amethyst_cluster": (176, 1), "large_amethyst_bud": (176, 1),
    "medium_amethyst_bud": (176, 1), "small_amethyst_bud": (176, 1),
    "sculk": (OBSIDIAN, 1), "sculk_catalyst": (OBSIDIAN, 1),
    "sculk_sensor": (OBSIDIAN, 1), "calibrated_sculk_sensor": (OBSIDIAN, 1),
    "sculk_shrieker": (OBSIDIAN, 1), "sculk_vein": (LEAVES, 1),
    "ochre_froglight": (GLOWSTONE, 1), "verdant_froglight": (GLOWSTONE, 1),
    "pearlescent_froglight": (GLOWSTONE, 1),
    "glow_lichen": (LEAVES, 1), "hanging_roots": (TALL_GRASS, 1),
    "spore_blossom": (ROSE, 1), "big_dripleaf": (TALL_GRASS, 1),
    "big_dripleaf_stem": (TALL_GRASS, 1), "small_dripleaf": (TALL_GRASS, 1),
    "cave_vines": (LEAVES, 1), "cave_vines_plant": (LEAVES, 1),
    "sweet_berry_bush": (LEAVES, 1), "cocoa": (TALL_GRASS, 1),
    # End
    "chorus_plant": (END_STONE, 1), "chorus_flower": (END_STONE, 1),
    "end_rod": (TORCH, 1), "end_gateway": (END_PORTAL, 1),
    "end_stone_bricks": (END_STONE, 1),
    "turtle_egg": (DRAGON_EGG, 1), "sniffer_egg": (DRAGON_EGG, 1),
    # Cobre y aleaciones
    "raw_copper_block": (167, 1), "copper_block": (167, 1),
    "exposed_copper": (167, 1), "weathered_copper": (167, 1),
    "oxidized_copper": (171, 1), "cut_copper": (167, 1),
    "exposed_cut_copper": (167, 1), "weathered_cut_copper": (167, 1),
    "oxidized_cut_copper": (171, 1), "chiseled_copper": (167, 1),
    "exposed_chiseled_copper": (167, 1), "weathered_chiseled_copper": (167, 1),
    "oxidized_chiseled_copper": (171, 1), "copper_grate": (IRON_BARS, 1),
    "exposed_copper_grate": (IRON_BARS, 1), "weathered_copper_grate": (IRON_BARS, 1),
    "oxidized_copper_grate": (IRON_BARS, 1), "copper_bulb": (GLOWSTONE, 1),
    "exposed_copper_bulb": (GLOWSTONE, 1), "weathered_copper_bulb": (GLOWSTONE, 1),
    "oxidized_copper_bulb": (GLOWSTONE, 1), "lightning_rod": (IRON_BARS, 1),
    "raw_iron_block": (174, 1), "raw_gold_block": (170, 1),
    "iron_block": (174, 1), "gold_block": (170, 1),
    "diamond_block": (169, 1), "emerald_block": (171, 1),
    "lapis_block": (LAPIS_BLOCK, 0), "lapis_lazuli_block": (LAPIS_BLOCK, 1),
    "coal_block": (181, 1), "redstone_block": (REDSTONE_ORE, 1),
    # Bloques funcionales / decoración / muebles
    "crafter": (CRAFTING_TABLE, 1), "trial_spawner": (MONSTER_SPAWNER, 1),
    "vault": (CHEST, 1), "decorated_pot": (CLAY, 1),
    "chiseled_bookshelf": (BOOKSHELF, 1), "lectern": (BOOKSHELF, 1),
    "composter": (PLANKS, 1), "barrel": (CHEST, 1),
    "cartography_table": (CRAFTING_TABLE, 1), "fletching_table": (CRAFTING_TABLE, 1),
    "smithing_table": (CRAFTING_TABLE, 1), "loom": (CRAFTING_TABLE, 1),
    "stonecutter": (STONE_SLAB, 1), "grindstone": (STONE_SLAB, 1),
    "anvil": (174, 1), "chipped_anvil": (174, 1), "damaged_anvil": (174, 1),
    "bell": (170, 1), "beehive": (PLANKS, 1), "bee_nest": (PLANKS, 1),
    "blast_furnace": (FURNACE, 1), "smoker": (FURNACE, 1),
    "dispenser": (FURNACE, 1), "dropper": (FURNACE, 1),
    "hopper": (FURNACE, 1), "observer": (FURNACE, 1),
    "piston": (STONE_BRICK, 1), "sticky_piston": (STONE_BRICK, 1),
    "piston_head": (STONE_BRICK, 1), "moving_piston": (AIR, 1),
    "redstone_lamp": (GLOWSTONE, 1), "lit_redstone_lamp": (GLOWSTONE, 1),
    "daylight_detector": (STONE_SLAB, 1), "daylight_detector_inverted": (STONE_SLAB, 1),
    "tripwire_hook": (LEVER_OFF, 1), "tripwire": (WIRE_BASE, 1),
    "target": (TNT, 1), "note_block": (PLANKS, 1),
    "soul_campfire": (FIRE, 1), "campfire": (FIRE, 1),
    "soul_lantern": (TORCH, 1), "lantern": (TORCH, 1),
    "soul_torch": (TORCH, 1), "soul_wall_torch": (TORCH, 1),
    "chain": (IRON_BARS, 1), "scaffolding": (LADDER, 1),
    "conduit": (LAPIS_BLOCK, 1), "beacon": (GLASS, 1),
    "heavy_core": (174, 1), "creaking_heart": (LOG, 1),
    "resin_block": (167, 1), "resin_bricks": (BRICKS, 1),
    "chiseled_resin_bricks": (BRICKS, 1), "resin_clump": (TALL_GRASS, 1),
    # Hojas / flores / cultivos / huevos
    "poppy": (ROSE, 0), "rose": (ROSE, 0), "dandelion": (DANDELION, 0),
    "blue_orchid": (ROSE, 1), "allium": (ROSE, 1), "azure_bluet": (ROSE, 1),
    "red_tulip": (ROSE, 1), "orange_tulip": (ROSE, 1),
    "white_tulip": (ROSE, 1), "pink_tulip": (ROSE, 1),
    "oxeye_daisy": (ROSE, 1), "cornflower": (ROSE, 1),
    "lily_of_the_valley": (ROSE, 1), "wither_rose": (ROSE, 1),
    "torchflower": (DANDELION, 1), "pitcher_plant": (ROSE, 1),
    "closed_eyeblossom": (ROSE, 1), "open_eyeblossom": (DANDELION, 1),
    "pink_petals": (ROSE, 1), "wildflowers": (ROSE, 1),
    "sunflower": (DANDELION, 1), "lilac": (ROSE, 1),
    "rose_bush": (ROSE, 1), "peony": (ROSE, 1),
    "cactus_flower": (ROSE, 1), "short_dry_grass": (TALL_GRASS, 1),
    "tall_dry_grass": (TALL_GRASS, 1),
    "wheat": (WHEAT_BASE, 0), "carrots": (WHEAT_BASE, 1),
    "potatoes": (WHEAT_BASE, 1), "beetroots": (WHEAT_BASE, 1),
    # Cabezas / calaveras / macetas / bloques técnicos
    "creeper_head": (AIR, 1), "creeper_wall_head": (AIR, 1),
    "dragon_head": (AIR, 1), "dragon_wall_head": (AIR, 1),
    "player_head": (AIR, 1), "player_wall_head": (AIR, 1),
    "skeleton_skull": (AIR, 1), "skeleton_wall_skull": (AIR, 1),
    "wither_skeleton_skull": (AIR, 1), "wither_skeleton_wall_skull": (AIR, 1),
    "zombie_head": (AIR, 1), "zombie_wall_head": (AIR, 1),
    "piglin_head": (AIR, 1), "piglin_wall_head": (AIR, 1),
    "flower_pot": (AIR, 1), "structure_void": (AIR, 1),
    "barrier": (AIR, 1), "light": (AIR, 1),
    "command_block": (AIR, 1), "chain_command_block": (AIR, 1),
    "repeating_command_block": (AIR, 1), "jigsaw": (AIR, 1),
    "structure_block": (AIR, 1),
    "dried_kelp_block": (178, 1), "hay_block": (170, 1),
    "sea_pickle": (TORCH, 1), "petrified_oak_slab": (WOOD_SLAB, 1),
    "petrified_oak_double_slab": (WOOD_DOUBLE_SLAB, 1),
    # Alias 1.12 y bloques técnicos/nuevos.
    "melon_block": (MELON, 0), "lit_pumpkin": (JACK_O_LANTERN, 0),
    "stone_slab2": (SANDSTONE_SLAB, 1), "double_stone_slab2": (SANDSTONE_DOUBLE_SLAB, 1),
    "slime": (171, 1), "web": (AIR, 1), "skull": (AIR, 1),
    "piston_extension": (AIR, 1), "test_block": (AIR, 1),
    "test_instance_block": (AIR, 1), "dried_ghast": (WHITE_WOOL, 1),
    "sign": (PLANKS, 1), "standing_sign": (PLANKS, 1),
    "wall_sign": (PLANKS, 1), "hanging_sign": (PLANKS, 1),
    "wall_hanging_sign": (PLANKS, 1), "ceiling_hanging_sign": (PLANKS, 1),
    "exposed_lightning_rod": (IRON_BARS, 1), "weathered_lightning_rod": (IRON_BARS, 1),
    "oxidized_lightning_rod": (IRON_BARS, 1), "waxed_lightning_rod": (IRON_BARS, 1),
    "waxed_exposed_lightning_rod": (IRON_BARS, 1),
    "waxed_weathered_lightning_rod": (IRON_BARS, 1),
    "waxed_oxidized_lightning_rod": (IRON_BARS, 1),
    "torchflower_crop": (WHEAT_BASE, 1), "pitcher_crop": (WHEAT_BASE, 1),
    "frogspawn": (WATER, 1), "bush": (TALL_GRASS, 1),
    "firefly_bush": (TALL_GRASS, 1),
    "slime_block": (171, 1), "honey_block": (170, 1),
    "honeycomb_block": (170, 1),
})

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

WOOD_SPECIES = (
    "oak", "spruce", "birch", "jungle", "acacia", "dark_oak",
    "mangrove", "cherry", "bamboo", "crimson", "warped", "pale_oak",
)
WOOD_SPECIES_SET = set(WOOD_SPECIES)

STONE_BRICK_MATS = {
    "stone_brick", "stone_bricks", "mossy_stone_brick", "mossy_stone_bricks",
    "cracked_stone_brick", "cracked_stone_bricks", "chiseled_stone_brick",
    "chiseled_stone_bricks", "deepslate_brick", "deepslate_bricks",
    "deepslate_tile", "deepslate_tiles", "cracked_deepslate_brick",
    "cracked_deepslate_bricks", "cracked_deepslate_tile",
    "cracked_deepslate_tiles", "tuff_brick", "tuff_bricks",
    "chiseled_tuff", "chiseled_tuff_bricks", "polished_blackstone_brick",
    "polished_blackstone_bricks", "cracked_polished_blackstone_bricks",
    "chiseled_polished_blackstone", "end_stone_brick", "end_stone_bricks",
}
SANDSTONE_MATS = {
    "sandstone", "smooth_sandstone", "cut_sandstone", "chiseled_sandstone",
    "red_sandstone", "smooth_red_sandstone", "cut_red_sandstone",
    "chiseled_red_sandstone", "quartz", "quartz_block", "smooth_quartz",
    "quartz_bricks", "chiseled_quartz_block", "quartz_pillar",
    "purpur", "purpur_block", "purpur_pillar",
}
BRICK_MATS = {
    "brick", "bricks", "mud_brick", "mud_bricks", "resin_brick",
    "resin_bricks", "chiseled_resin_bricks",
}
NETHER_MATS = {
    "nether_brick", "nether_bricks", "red_nether_brick",
    "red_nether_bricks",
}

def endswith_any(s: str, suffixes: tuple[str, ...]) -> bool:
    return any(s.endswith(x) for x in suffixes)


def _wood_species_of(mat: str) -> str | None:
    mat = mat.strip()
    if mat.startswith("stripped_"):
        mat = mat[len("stripped_"):]
    if mat in WOOD_SPECIES_SET:
        return mat
    for sp in WOOD_SPECIES:
        if mat == sp + "_block" and sp == "bamboo":
            return sp
        if mat.startswith(sp + "_"):
            return sp
    if mat in ("wooden", "wood"):
        return "oak"
    if mat == "bamboo_mosaic":
        return "bamboo"
    if mat == "petrified_oak":
        return "oak"
    return None


def _is_wood_material(mat: str) -> bool:
    return _wood_species_of(mat) is not None


def _stairs_target(material: str) -> tuple[int, int]:
    m = material
    if m.startswith("waxed_"):
        t, k = _stairs_target(m[len("waxed_"):])
        return t, max(k, 1)
    if m.startswith("stripped_"):
        m = m[len("stripped_"):]
    sp = _wood_species_of(m)
    if sp is not None:
        return WOOD_STAIRS, (0 if sp == "oak" and m in ("oak", "wooden", "wood") else 1)
    if m in ("cobblestone", "mossy_cobblestone"):
        return COBBLE_STAIRS, (0 if m == "cobblestone" else 1)
    if m in ("brick", "bricks"):
        return BRICK_STAIRS, 0
    if m in BRICK_MATS:
        return BRICK_STAIRS, 1
    if m in NETHER_MATS:
        return NETHER_BRICK_STAIRS, (0 if m in ("nether_brick", "nether_bricks") else 1)
    if m in ("stone_brick", "stone_bricks"):
        return STONE_BRICK_STAIRS, 0
    return STONE_BRICK_STAIRS, 1


def _slab_target(material: str, props: dict[str, str]) -> tuple[int, int]:
    m = material
    if m.startswith("waxed_"):
        t, k = _slab_target(m[len("waxed_"):], props)
        return t, max(k, 1)
    is_double = props.get("type", "").lower() == "double"
    sp = _wood_species_of(m)
    if sp is not None:
        single, double = WOOD_SLAB, WOOD_DOUBLE_SLAB
        kind = 0 if sp == "oak" and m in ("oak", "wooden", "wood") else 1
    elif m in ("stone", "smooth_stone"):
        single, double, kind = STONE_SLAB, STONE_DOUBLE_SLAB, 0
    elif m in ("cobblestone", "mossy_cobblestone"):
        single, double = COBBLE_SLAB, COBBLE_DOUBLE_SLAB
        kind = 0 if m == "cobblestone" else 1
    elif m in ("cobbled_deepslate", "deepslate"):
        single, double, kind = COBBLE_SLAB, COBBLE_DOUBLE_SLAB, 1
    elif m in STONE_BRICK_MATS:
        single, double = STONE_BRICK_SLAB, STONE_BRICK_DOUBLE_SLAB
        kind = 0 if m in ("stone_brick", "stone_bricks") else 1
    elif m in BRICK_MATS:
        single, double = BRICK_SLAB, BRICK_DOUBLE_SLAB
        kind = 0 if m in ("brick", "bricks") else 1
    elif m in SANDSTONE_MATS:
        single, double = SANDSTONE_SLAB, SANDSTONE_DOUBLE_SLAB
        kind = 0 if m == "sandstone" else 1
    elif m in NETHER_MATS:
        single, double, kind = STONE_SLAB, STONE_DOUBLE_SLAB, 1
    elif m in ("blaze",):
        single, double, kind = STONE_SLAB, STONE_DOUBLE_SLAB, 1
    else:
        single, double, kind = STONE_SLAB, STONE_DOUBLE_SLAB, 1
    return (double if is_double else single), kind


def _wall_target(material: str) -> tuple[int, int]:
    if material in NETHER_MATS or "nether" in material:
        return NETHER_BRICK_FENCE, 1
    return FENCE, 1


def _fence_target(name: str, material: str) -> tuple[int, int]:
    if material in NETHER_MATS or "nether" in material:
        return NETHER_BRICK_FENCE, (0 if material in ("nether_brick", "nether_bricks") else 1)
    sp = _wood_species_of(material)
    if sp is not None:
        return FENCE, (0 if sp == "oak" and material in ("oak", "wooden", "wood") else 1)
    return FENCE, 1


def _door_target(name: str, props: dict[str, str], material: str) -> tuple[int, int]:
    half = props.get("half", "lower").lower()
    is_open = _is_true(props.get("open", "false"))
    top = half == "upper"
    if top:
        target = 63 if is_open else 61
    else:
        target = 62 if is_open else 60
    sp = _wood_species_of(material)
    exact = (sp == "oak" and material in ("oak", "wooden", "wood")) or name in (
        "oak_door", "wooden_door", "wood_door"
    )
    return target, (0 if exact else 1)


def _pressure_plate_target(name: str, material: str) -> tuple[int, int]:
    if "weighted" in name or "stone" in material or "blackstone" in material or "copper" in material:
        return STONE_PLATE, (0 if name == "stone_pressure_plate" and not "weighted" in name else 1)
    sp = _wood_species_of(material)
    if sp is not None:
        return WOOD_PLATE, (0 if sp == "oak" and material in ("oak", "wooden", "wood") else 1)
    return WOOD_PLATE, 1


def _ore_target(name: str) -> tuple[int, int]:
    material = name[:-4] if name.endswith("_ore") else name
    kind = 1 if material.startswith(("deepslate_", "nether_", "raw_")) else 0
    base = material
    for prefix in ("deepslate_", "nether_", "raw_"):
        if base.startswith(prefix):
            base = base[len(prefix):]
    if base in ("coal",):
        return COAL_ORE, kind
    if base in ("iron", "copper"):
        return IRON_ORE, (0 if base == "iron" and kind == 0 else 1)
    if base in ("gold",):
        return GOLD_ORE, kind
    if base in ("diamond", "emerald"):
        return DIAMOND_ORE, (0 if base == "diamond" and kind == 0 else 1)
    if base in ("redstone",):
        return REDSTONE_ORE, kind
    if base in ("lapis", "lapis_lazuli"):
        return LAPIS_ORE, kind
    if base in ("quartz",):
        return IRON_ORE, 1
    return IRON_ORE, 1


def _keyword_fallback(name: str) -> tuple[int, int]:
    """Sustituye bloques modernos desconocidos por el material y la forma
    más parecidos de MineRust. Devuelve (-1, 2) si no hay pista alguna."""
    if "deepslate" in name:
        if "cracked" in name:
            return CRACKED_STONE_BRICK, 1
        if "cobbled" in name:
            return COBBLE, 1
        if "brick" in name or "tile" in name or "chiseled" in name:
            return STONE_BRICK, 1
        return STONE, 1
    if "blackstone" in name:
        if "gilded" in name:
            return GOLD_ORE, 1
        if "cracked" in name:
            return CRACKED_STONE_BRICK, 1
        if "brick" in name or "chiseled" in name:
            return STONE_BRICK, 1
        return STONE, 1
    if "tuff" in name:
        return (STONE_BRICK if "brick" in name else STONE), 1
    if "amethyst" in name:
        return 176, 1
    if "sculk" in name:
        return (LEAVES if "vein" in name else OBSIDIAN), 1
    if "froglight" in name:
        return GLOWSTONE, 1
    if "copper" in name:
        return (171 if "oxidized" in name else 167), 1
    if "prismarine" in name:
        return 175, 1
    if "purpur" in name:
        return END_STONE, 1
    if "cinnabar" in name:
        return (BRICKS if "brick" in name else 180), 1
    if "quartz" in name or "sandstone" in name:
        return SANDSTONE, 1
    if "end_stone" in name or name.startswith("end_brick"):
        return END_STONE, 1
    if "nether" in name and "brick" in name:
        return NETHER_BRICK, 1
    if "netherrack" in name or "magma" in name:
        return NETHERRACK, 1
    if "mud" in name:
        return (CLAY if "brick" in name else DIRT), 1
    if "resin" in name:
        return (BRICKS if "brick" in name else 167), 1
    if "crying_obsidian" in name or "respawn_anchor" in name or "obsidian" in name:
        return OBSIDIAN, 1
    if "iron" in name:
        return 174, 1
    if "gold" in name:
        return 170, 1
    if "diamond" in name:
        return 169, 1
    if "emerald" in name:
        return 171, 1
    if "lapis" in name:
        return LAPIS_BLOCK, 1
    if "coal" in name:
        return 181, 1
    if "redstone" in name:
        return REDSTONE_ORE, 1
    if "coral" in name:
        if "block" in name:
            if "dead" in name:
                return 174, 1
            for key, cid in (("tube", 168), ("brain", 172), ("bubble", 176),
                             ("fire", 180), ("horn", 170)):
                if key in name:
                    return cid, 1
            return 172, 1
        return TALL_GRASS, 1
    if "sea_pickle" in name or "glow" in name or "lantern" in name or "torch" in name or "candle" in name:
        return (GLOWSTONE if "glow" in name or "frog" in name else TORCH), 1
    if "wood" in name or "log" in name or "stem" in name or "hyphae" in name:
        return LOG, 1
    if "plank" in name or "mosaic" in name:
        return PLANKS, 1
    if "leaf" in name or "leaves" in name or "vine" in name:
        return LEAVES, 1
    if "flower" in name or "blossom" in name or "tulip" in name or "rose" in name \
            or "poppy" in name or "daisy" in name or "orchid" in name or "lily" in name \
            or "allium" in name or "cornflower" in name or "petal" in name \
            or "eyeblossom" in name or "wildflower" in name:
        return (DANDELION if "yellow" in name or "sun" in name or "torch" in name else ROSE), 1
    if "moss" in name or "lichen" in name:
        return (TALL_GRASS if "carpet" in name else LEAVES), 1
    if "root" in name or "grass" in name or "fern" in name or "bush" in name or "dripleaf" in name:
        return TALL_GRASS, 1
    if "mushroom" in name or "fungus" in name:
        return (MUSHROOM_RED if "red" in name or "crimson" in name else MUSHROOM_BROWN), 1
    if "glass" in name or "pane" in name:
        return (GLASS_PANE if "pane" in name else GLASS), 1
    if "brick" in name:
        if "cracked" in name:
            return CRACKED_STONE_BRICK, 1
        if "nether" in name:
            return NETHER_BRICK, 1
        return STONE_BRICK, 1
    if "tile" in name:
        return (CRACKED_STONE_BRICK if "cracked" in name else STONE_BRICK), 1
    return -1, 2


def map_state_string(state: str) -> tuple[int, int]:
    """Mapea una cadena de estado ('minecraft:oak_stairs[half=top]') o un
    nombre simple a (id_bloque_MineRust, tipo)."""
    if not state or not state.strip():
        return AIR, 0
    base, props = _parse_state_string(state)
    return map_state(base, props)


def map_state(name: str, props: dict[str, str] | None = None) -> tuple[int, int]:
    """Devuelve (id MineRust, tipo): 0 exacto, 1 aproximado, 2 desconocido."""
    props = props or {}
    name = _strip_ns(name)
    if not name:
        return AIR, 0

    # Prefijos modernos que no cambian la forma/material salvo textura.
    for prefix in ("waxed_", "infested_"):
        if name.startswith(prefix):
            t, k = map_state(name[len(prefix):], props)
            if t >= 0 and k != 2:
                return t, max(k, 1)
            return t, k
    if name.startswith("potted_"):
        return AIR, 1
    if name.startswith("stripped_"):
        t, k = map_state(name[len("stripped_"):], props)
        if t >= 0 and k != 2:
            return t, max(k, 1)
        return t, k

    # Colores por propiedad (1.12 y anteriores) y por prefijo (1.13+).
    color_prop = _norm_color(props.get("color", ""))
    if color_prop in WOOL_COLORS:
        cid = WOOL_COLORS[color_prop]
        if name == "wool":
            return cid, 0
        if name in ("carpet", "concrete", "concrete_powder", "terracotta",
                    "hardened_clay", "stained_hardened_clay", "glazed_terracotta",
                    "shulker_box", "banner", "wall_banner"):
            return cid, 1
        if name in ("stained_glass",):
            return GLASS, 1
        if name in ("stained_glass_pane",):
            return GLASS_PANE, 1
        if name == "bed":
            return BED, 1
        if name == "candle":
            return TORCH, 1
        if name == "candle_cake":
            return CAKE, 1
    # Bloques 1.12 con propiedad color opcional (por defecto blanco).
    if name in ("bed", "banner", "wall_banner", "shulker_box",
                "glazed_terracotta", "candle", "candle_cake",
                "stained_glass", "stained_glass_pane", "terracotta",
                "hardened_clay", "stained_hardened_clay", "concrete",
                "concrete_powder", "carpet", "wool"):
        c = color_prop if color_prop in WOOL_COLORS else "white"
        if name == "wool":
            return WOOL_COLORS[c], 0
        if name in ("terracotta", "hardened_clay", "stained_hardened_clay"):
            return CLAY, 1
        if name in ("bed",):
            return BED, 1
        if name in ("candle",):
            return TORCH, 1
        if name == "candle_cake":
            return CAKE, 1
        if name == "stained_glass":
            return GLASS, 1
        if name == "stained_glass_pane":
            return GLASS_PANE, 1
        return WOOL_COLORS[c], 1
    cprefix, rest = _split_color_prefix(name)
    if cprefix:
        cid = WOOL_COLORS[cprefix]
        if rest == "wool":
            return cid, 0
        if rest in ("carpet", "concrete", "concrete_powder", "terracotta",
                    "glazed_terracotta", "shulker_box", "banner", "wall_banner"):
            return cid, 1
        if rest == "stained_glass":
            return GLASS, 1
        if rest == "stained_glass_pane":
            return GLASS_PANE, 1
        if rest == "bed":
            return BED, 1
        if rest == "candle":
            return TORCH, 1
        if rest == "candle_cake":
            return CAKE, 1

    # Familias de madera (incluye todas las especies modernas → roble).
    for sp in sorted(WOOD_SPECIES, key=len, reverse=True):
        prefix = sp + "_"
        if not name.startswith(prefix):
            continue
        rest = name[len(prefix):]
        exact_sp = sp == "oak"
        if rest == "planks":
            return PLANKS, (0 if exact_sp else 1)
        if rest == "mosaic":
            return PLANKS, 1
        if rest == "block" and sp == "bamboo":
            return LOG, 1
        if rest in ("log", "wood", "stem", "hyphae"):
            return LOG, (0 if exact_sp and rest in ("log", "wood") else 1)
        if rest == "leaves":
            return LEAVES, (0 if exact_sp else 1)
        if rest in ("sapling", "propagule"):
            return LEAVES, 1
        if rest == "roots" and sp == "mangrove":
            return LOG, 1
        if rest == "fungus":
            return (MUSHROOM_RED if sp == "crimson" else MUSHROOM_BROWN), 1
        if rest == "nylium":
            return (NETHERRACK if sp == "crimson" else 175), 1
        if rest == "stairs":
            return WOOD_STAIRS, (0 if exact_sp else 1)
        if rest == "slab":
            return _slab_target(sp, props)
        if rest == "fence":
            return FENCE, (0 if exact_sp else 1)
        if rest == "fence_gate":
            return FENCE_GATE, (0 if exact_sp else 1)
        if rest == "door":
            return _door_target(name, props, sp)
        if rest == "trapdoor":
            return TRAPDOOR, (0 if exact_sp or (sp == "oak" and name == "trapdoor") else 1)
        if rest == "pressure_plate":
            return WOOD_PLATE, (0 if exact_sp else 1)
        if rest == "button":
            return STONE_BUTTON_UP, 1
        if rest in ("sign", "wall_sign", "hanging_sign", "wall_hanging_sign", "ceiling_hanging_sign"):
            return PLANKS, 1
        if rest in ("boat", "chest_boat", "raft", "chest_raft"):
            return AIR, 1
        if rest == "wall":
            return FENCE, 1
        if rest == "mosaic_stairs":
            return WOOD_STAIRS, 1
        if rest == "mosaic_slab":
            return _slab_target("bamboo_mosaic", props)

    # Casos con propiedades específicas (antes de los atajos por sufijo).
    if name == "farmland":
        try:
            moisture = int(props.get("moisture", "0"))
        except ValueError:
            moisture = 0
        return (FARMLAND_WET if moisture >= 7 else FARMLAND_DRY), 0
    if name in ("wheat", "crops", "carrots", "potatoes", "beetroots"):
        try:
            age = int(props.get("age", "0"))
        except ValueError:
            age = 0
        return WHEAT_BASE + max(0, min(7, age)), (0 if name in ("wheat", "crops") else 1)
    if name in ("redstone_wire",):
        try:
            p = max(0, min(15, int(props.get("power", "0"))))
        except ValueError:
            p = 0
        return WIRE_BASE + p, 0
    if name in ("repeater", "unpowered_repeater", "powered_repeater"):
        return 64, (0 if name in ("unpowered_repeater", "powered_repeater") else 1)
    if name in ("comparator", "unpowered_comparator", "powered_comparator"):
        return 64, 1
    if name in ("redstone_torch",):
        return (REDSTONE_TORCH_ON if _is_true(props.get("lit", "false")) else REDSTONE_TORCH_OFF), 0
    if name in ("lit_redstone_torch", "lit_redstone_wall_torch"):
        return REDSTONE_TORCH_ON, (0 if name == "lit_redstone_torch" else 1)
    if name in ("unlit_redstone_torch", "unlit_redstone_wall_torch"):
        return REDSTONE_TORCH_OFF, (0 if name == "unlit_redstone_torch" else 1)
    if name == "end_portal_frame":
        return (END_PORTAL_FRAME_EYE if _is_true(props.get("eye", "false")) else END_PORTAL_FRAME), 0
    if name in ("stone", "granite", "diorite", "andesite") and props.get("variant"):
        v = props["variant"]
        return (STONE, 0) if v == "stone" else (STONE, 1)
    if name in ("stonebrick", "stone_bricks"):
        v = str(props.get("variant", "default")).lower()
        if v in ("default", "stone", "normal"):
            return STONE_BRICK, 0
        if "mossy" in v:
            return MOSSY_STONE_BRICK, 0
        if "cracked" in v:
            return CRACKED_STONE_BRICK, 0
        return STONE_BRICK, 1
    if name in ("monster_egg", "infested_stone") and props.get("variant"):
        v = props["variant"]
        if "mossy" in v:
            return MOSSY_STONE_BRICK, 1
        if "cracked" in v:
            return CRACKED_STONE_BRICK, 1
        if "cobble" in v:
            return COBBLE, 1
        if "stone_brick" in v:
            return STONE_BRICK, 1
        return STONE, 1
    if name in ("sandstone", "red_sandstone") and props.get("type"):
        return SANDSTONE, (0 if props.get("type") == "default" else 1)
    if name in ("quartz_block",) and props.get("variant"):
        return SANDSTONE, 1
    if name in ("prismarine",) and props.get("variant"):
        return 175, 1
    if name in ("planks",):
        v = str(props.get("variant", props.get("wood", "oak"))).lower()
        return PLANKS, (0 if v == "oak" else 1)
    if name in ("log", "log2", "wood", "wooden_log"):
        v = str(props.get("variant", props.get("wood", "oak"))).lower().replace("minecraft:", "")
        return LOG, (0 if v in ("oak", "oak_wood", "oak_log") else 1)
    if name in ("leaves", "leaves2", "leaves_2"):
        return LEAVES, 1
    if name in ("sapling",):
        return LEAVES, 1
    if name in ("wool",):
        c = _norm_color(props.get("color", "white"))
        return WOOL_COLORS.get(c, WHITE_WOOL), (0 if c in WOOL_COLORS else 1)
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
        return ROSE, (0 if name == "yellow_flower" else 1)
    if name in ("yellow_flower",):
        return DANDELION, 0
    if name in ("waterlily",):
        return LEAVES, 1
    if name in ("stone_slab", "double_stone_slab"):
        variant = props.get("variant", props.get("type", "stone"))
        variant = _strip_ns(variant)
        mapping = {
            "stone": "stone", "sandstone": "sandstone",
            "petrified_oak": "oak", "cobblestone": "cobblestone",
            "brick": "brick", "stone_brick": "stone_brick",
            "nether_brick": "nether_brick", "quartz": "quartz",
            "smooth_stone": "smooth_stone", "smooth_sandstone": "sandstone",
        }
        if variant == "petrified_oak":
            is_double = name.startswith("double_") or props.get("type") == "double"
            return (WOOD_DOUBLE_SLAB if is_double else WOOD_SLAB), 1
        mat = mapping.get(variant, variant)
        p2 = dict(props)
        if name.startswith("double_") or props.get("type") == "double":
            p2["type"] = "double"
        return _slab_target(mat, p2)
    if name in ("wooden_slab", "double_wooden_slab"):
        variant = props.get("variant", props.get("type", "oak"))
        sp = _strip_ns(variant)
        p2 = dict(props)
        if name.startswith("double_") or props.get("type") == "double":
            p2["type"] = "double"
        return _slab_target(sp if sp in WOOD_SPECIES_SET else "oak", p2)
    if name in ("oak_slab", "spruce_slab", "birch_slab", "jungle_slab",
                "acacia_slab", "dark_oak_slab", "mangrove_slab", "cherry_slab",
                "bamboo_slab", "crimson_slab", "warped_slab", "pale_oak_slab"):
        sp = name[:-len("_slab")]
        return _slab_target(sp, props)
    if name in ("petrified_oak_slab", "petrified_oak_double_slab"):
        return (WOOD_DOUBLE_SLAB if "double" in name else WOOD_SLAB), 1
    if name in ("oak_door", "wooden_door", "wood_door"):
        return _door_target(name, props, "oak")
    if name == "iron_door":
        return _door_target(name, props, "iron")
    if name in ("oak_trapdoor", "trapdoor"):
        return TRAPDOOR, 0

    # Formas genéricas con material (escaleras, losas, muros, puertas…).
    if name.endswith("_stairs"):
        return _stairs_target(name[:-len("_stairs")])
    if name.startswith("double_") and name.endswith("_slab"):
        return _slab_target(name[len("double_"):-len("_slab")], {"type": "double"})
    if name.endswith("_slab"):
        return _slab_target(name[:-len("_slab")], props)
    if name.endswith("_wall"):
        return _wall_target(name[:-len("_wall")])
    if name.endswith("_fence_gate"):
        mat = name[:-len("_fence_gate")]
        sp = _wood_species_of(mat)
        return FENCE_GATE, (0 if sp == "oak" and mat in ("oak", "wooden", "wood") else 1)
    if name.endswith("_fence"):
        mat = name[:-len("_fence")]
        return _fence_target(name, mat)
    if name.endswith("_door"):
        mat = name[:-len("_door")]
        return _door_target(name, props, mat)
    if name.endswith("_trapdoor"):
        mat = name[:-len("_trapdoor")]
        sp = _wood_species_of(mat)
        return TRAPDOOR, (0 if sp == "oak" and mat in ("oak", "wooden", "wood") else 1)
    if name.endswith("_button"):
        return STONE_BUTTON_UP, (0 if name == "stone_button" else 1)
    if name.endswith("_pressure_plate"):
        return _pressure_plate_target(name, name[:-len("_pressure_plate")])
    if name.endswith("_sign"):
        return PLANKS, 1
    if name.endswith("_shelf"):
        return PLANKS, 1
    if name.endswith("_lightning_rod"):
        return IRON_BARS, 1
    if name.endswith("_bed"):
        return BED, (0 if name == "bed" else 1)
    if name.endswith("_glass_pane"):
        return GLASS_PANE, (0 if name == "glass_pane" else 1)
    if name.endswith("_furnace"):
        return FURNACE, (0 if name in ("furnace", "lit_furnace") else 1)
    if name.endswith("_chest"):
        return CHEST, (0 if name in ("chest", "trapped_chest") else 1)
    if name.endswith("_torch"):
        if "redstone" in name:
            return (REDSTONE_TORCH_ON if _is_true(props.get("lit", "false")) else REDSTONE_TORCH_OFF), (0 if name == "redstone_torch" else 1)
        return TORCH, (0 if name in ("torch", "wall_torch") else 1)
    # Casos exactos y especiales modernos: tienen prioridad sobre los
    # atajos genéricos de sufijo (p. ej. mossy_stone_bricks, quartz_bricks,
    # tinted_glass, azalea_leaves o cualquier entrada ampliada).
    if name in MODERN_BASE:
        return MODERN_BASE[name]

    if name.endswith("_glass"):
        return GLASS, (0 if name == "glass" else 1)
    if name.endswith("_ore"):
        return _ore_target(name)
    if name.endswith("_bricks") or name.endswith("_brick"):
        base = name[:-7] if name.endswith("_bricks") else name[:-6]
        if "cracked" in name:
            return CRACKED_STONE_BRICK, 1
        if "nether" in name:
            return NETHER_BRICK, 1
        if "mud" in name:
            return CLAY, 1
        if "resin" in name:
            return BRICKS, 1
        if "quartz" in name or "sandstone" in name:
            return SANDSTONE, 1
        if "end_stone" in name or base.startswith("end"):
            return END_STONE, 1
        if "mossy" in name:
            return MOSSY_STONE_BRICK, 1
        return STONE_BRICK, 1
    if name.endswith("_tiles"):
        return (CRACKED_STONE_BRICK if "cracked" in name else STONE_BRICK), 1
    if name.endswith("_planks") or name.endswith("_mosaic"):
        return PLANKS, (0 if name == "oak_planks" else 1)
    if name.endswith("_leaves"):
        return LEAVES, (0 if name == "oak_leaves" else 1)
    if name.endswith("_sapling") or name.endswith("_propagule"):
        return LEAVES, 1
    if name.endswith("_fungus"):
        return (MUSHROOM_RED if "crimson" in name or "red" in name else MUSHROOM_BROWN), 1
    if name.endswith("_roots"):
        if name.startswith("mangrove"):
            return LOG, 1
        return TALL_GRASS, 1
    if name.endswith("_vines") or name.endswith("_vines_plant"):
        return LEAVES, 1
    if name.endswith("_log") or name.endswith("_wood") or name.endswith("_stem") or name.endswith("_hyphae"):
        return LOG, (0 if name in ("oak_log", "oak_wood") else 1)
    if name.endswith("_carpet"):
        return WHITE_WOOL, 1
    if name.endswith("_banner"):
        return WHITE_WOOL, 1
    if name.endswith("_head") or name.endswith("_skull"):
        return AIR, 1

    # Alias legacy con nombres sin separador.
    alias = {
        "oakwoodstairs": WOOD_STAIRS, "stonestairs": STONE_BRICK_STAIRS,
        "brickstairs": BRICK_STAIRS,
        "mossycobblestone": MOSSY_STONE_BRICK,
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
        "lilypad": LEAVES, "cobweb": AIR,
        "noteblock": PLANKS, "music": JUKEBOX,
        "deadbush": TALL_GRASS, "vine": LEAVES, "vines": LEAVES,
        "ironbars": IRON_BARS, "glasspane": GLASS_PANE,
        "netherbrickfence": NETHER_BRICK_FENCE, "netherbrick": NETHER_BRICK,
        "netherbricks": NETHER_BRICK, "stonebrickstairs": STONE_BRICK_STAIRS,
        "netherbrickstairs": NETHER_BRICK_STAIRS, "brickslab": BRICK_SLAB,
        "stoneslab": STONE_SLAB, "woodenslab": WOOD_SLAB,
        "cobblestoneslab": COBBLE_SLAB, "stonebrickslab": STONE_BRICK_SLAB,
        "sandstoneslab": SANDSTONE_SLAB, "double_stoneslab": STONE_DOUBLE_SLAB,
        "doublestoneslab": STONE_DOUBLE_SLAB,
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
        "powdersnow": SNOW_BLOCK, "mudbricks": CLAY,
        "mossblock": LEAVES, "mosscarpet": TALL_GRASS,
        "cryingobsidian": OBSIDIAN, "respawnanchor": OBSIDIAN,
        "target": TNT, "drykelpblock": 178, "dried_kelp_block": 178,
        "bamboo_block": LOG, "bamboo_planks": PLANKS,
        "mangrove_planks": PLANKS, "cherry_planks": PLANKS,
        "crimson_planks": PLANKS, "warped_planks": PLANKS,
    }
    if name in alias:
        return alias[name], (0 if name in ("water", "lava") else 1)
    compact = name.replace("_", "")
    if compact != name:
        if compact in alias:
            return alias[compact], 1
        t, k = map_state(compact, props)
        return t, k

    # Último recurso razonado: materiales/formas modernos desconocidos.
    t, k = _keyword_fallback(name)
    if t >= 0:
        return t, k
    return -1, 2


# ---------------------------------------------------------------------------
# Mapeo de IDs numéricos clásicos (.schematic)
# ---------------------------------------------------------------------------

# IDs clásicos 0..255 (Java <=1.12) → MineRust. El metadata (Data) se
# interpreta en map_legacy (colores, especies de madera, mitades de puerta,
# variantes de losa, bloques de 1.8–1.12, etc.).
LEGACY_BASE: dict[int, int] = {
    0: AIR, 1: STONE, 2: GRASS, 3: DIRT, 4: COBBLE, 5: PLANKS, 6: LEAVES,
    7: BEDROCK, 8: WATER, 9: WATER, 10: LAVA, 11: LAVA, 12: SAND, 13: GRAVEL,
    14: GOLD_ORE, 15: IRON_ORE, 16: COAL_ORE, 17: LOG, 18: LEAVES, 19: SPONGE,
    20: GLASS, 21: LAPIS_ORE, 22: LAPIS_BLOCK, 23: FURNACE, 24: SANDSTONE,
    25: PLANKS, 26: BED, 27: POWERED_RAIL, 28: DETECTOR_RAIL,
    29: STONE, 30: AIR, 31: TALL_GRASS, 32: TALL_GRASS, 33: STONE, 34: STONE,
    35: WOOL_COLORS["white"], 36: AIR, 37: DANDELION, 38: ROSE,
    39: MUSHROOM_BROWN, 40: MUSHROOM_RED, 41: WOOL_COLORS["yellow"],
    42: WOOL_COLORS["light_gray"], 43: STONE_DOUBLE_SLAB, 44: STONE_SLAB,
    45: BRICKS, 46: TNT, 47: BOOKSHELF, 48: MOSSY_STONE_BRICK, 49: OBSIDIAN,
    50: TORCH, 51: FIRE, 52: MONSTER_SPAWNER, 53: WOOD_STAIRS, 54: CHEST,
    55: WIRE_BASE, 56: DIAMOND_ORE, 57: WOOL_COLORS["light_blue"],
    58: CRAFTING_TABLE, 59: WHEAT_BASE, 60: FARMLAND_DRY, 61: FURNACE,
    62: FURNACE, 63: PLANKS, 64: 60, 65: LADDER, 66: RAIL, 67: COBBLE_STAIRS,
    68: PLANKS, 69: LEVER_OFF, 70: STONE_PLATE, 71: 60, 72: WOOD_PLATE,
    73: REDSTONE_ORE, 74: GLOWING_REDSTONE_ORE, 75: REDSTONE_TORCH_OFF,
    76: REDSTONE_TORCH_ON, 77: STONE_BUTTON_UP, 78: SNOW_LAYER, 79: ICE,
    80: SNOW_BLOCK, 81: CACTUS, 82: CLAY, 83: SUGAR_CANE, 84: JUKEBOX,
    85: FENCE, 86: PUMPKIN, 87: NETHERRACK, 88: SOUL_SAND, 89: GLOWSTONE,
    90: NETHER_PORTAL, 91: JACK_O_LANTERN, 92: CAKE, 93: 64, 94: 64,
    95: GLASS, 96: TRAPDOOR, 97: STONE, 98: STONE_BRICK,
    99: MUSHROOM_BROWN_CAP, 100: MUSHROOM_RED_CAP, 101: IRON_BARS,
    102: GLASS_PANE, 103: MELON, 104: PUMPKIN_STEM, 105: MELON_STEM,
    106: LEAVES, 107: FENCE_GATE, 108: BRICK_STAIRS, 109: STONE_BRICK_STAIRS,
    110: MYCELIUM, 111: LEAVES, 112: NETHER_BRICK, 113: NETHER_BRICK_FENCE,
    114: NETHER_BRICK_STAIRS, 115: NETHER_WART, 116: ENCHANTING_TABLE,
    117: BREWING_STAND, 118: CAULDRON, 119: END_PORTAL, 120: END_PORTAL_FRAME,
    121: END_STONE, 122: DRAGON_EGG, 123: GLOWSTONE, 124: GLOWSTONE,
    125: WOOD_DOUBLE_SLAB, 126: WOOD_SLAB, 127: TALL_GRASS,
    128: STONE_BRICK_STAIRS, 129: DIAMOND_ORE, 130: CHEST, 131: LEVER_OFF,
    132: WIRE_BASE, 133: WOOL_COLORS["lime"], 134: WOOD_STAIRS,
    135: WOOD_STAIRS, 136: WOOD_STAIRS, 137: AIR, 138: GLASS, 139: FENCE,
    140: AIR, 141: WHEAT_BASE, 142: WHEAT_BASE, 143: STONE_BUTTON_UP,
    144: AIR, 145: WOOL_COLORS["light_gray"], 146: CHEST, 147: STONE_PLATE,
    148: STONE_PLATE, 149: 64, 150: 64, 151: STONE_SLAB,
    152: REDSTONE_ORE, 153: IRON_ORE, 154: FURNACE, 155: SANDSTONE,
    156: STONE_BRICK_STAIRS, 157: POWERED_RAIL, 158: FURNACE,
    159: WOOL_COLORS["white"], 160: GLASS, 161: LEAVES, 162: LOG,
    163: WOOD_STAIRS, 164: WOOD_STAIRS, 165: WOOL_COLORS["lime"],
    166: AIR, 167: TRAPDOOR, 168: 175, 169: GLOWSTONE,
    170: WOOL_COLORS["yellow"], 171: WOOL_COLORS["white"], 172: CLAY,
    173: WOOL_COLORS["black"], 174: ICE, 175: TALL_GRASS,
    176: WOOL_COLORS["white"], 177: WOOL_COLORS["white"], 178: STONE_SLAB,
    179: SANDSTONE, 180: STONE_BRICK_STAIRS, 181: SANDSTONE_DOUBLE_SLAB,
    182: SANDSTONE_SLAB,
    183: FENCE_GATE, 184: FENCE_GATE, 185: FENCE_GATE, 186: FENCE_GATE,
    187: FENCE_GATE, 188: FENCE, 189: FENCE, 190: FENCE, 191: FENCE,
    192: FENCE, 193: 60, 194: 60, 195: 60, 196: 60, 197: 60,
    198: TORCH, 199: END_STONE, 200: END_STONE, 201: END_STONE,
    202: END_STONE, 203: STONE_BRICK_STAIRS, 204: STONE_DOUBLE_SLAB,
    205: STONE_SLAB, 206: END_STONE, 207: WHEAT_BASE, 208: DIRT,
    209: END_PORTAL, 210: AIR, 211: AIR, 212: ICE, 213: NETHERRACK,
    214: WOOL_COLORS["red"], 215: NETHER_BRICK, 216: SANDSTONE, 217: AIR,
    218: FURNACE,
    219: WOOL_COLORS["white"], 220: WOOL_COLORS["orange"],
    221: WOOL_COLORS["magenta"], 222: WOOL_COLORS["light_blue"],
    223: WOOL_COLORS["yellow"], 224: WOOL_COLORS["lime"],
    225: WOOL_COLORS["pink"], 226: WOOL_COLORS["gray"],
    227: WOOL_COLORS["light_gray"], 228: WOOL_COLORS["cyan"],
    229: WOOL_COLORS["purple"], 230: WOOL_COLORS["blue"],
    231: WOOL_COLORS["brown"], 232: WOOL_COLORS["green"],
    233: WOOL_COLORS["red"], 234: WOOL_COLORS["black"],
    235: WOOL_COLORS["white"], 236: WOOL_COLORS["orange"],
    237: WOOL_COLORS["magenta"], 238: WOOL_COLORS["light_blue"],
    239: WOOL_COLORS["yellow"], 240: WOOL_COLORS["lime"],
    241: WOOL_COLORS["pink"], 242: WOOL_COLORS["gray"],
    243: WOOL_COLORS["light_gray"], 244: WOOL_COLORS["cyan"],
    245: WOOL_COLORS["purple"], 246: WOOL_COLORS["blue"],
    247: WOOL_COLORS["brown"], 248: WOOL_COLORS["green"],
    249: WOOL_COLORS["red"], 250: WOOL_COLORS["black"],
    251: WOOL_COLORS["white"], 252: WOOL_COLORS["white"],
    255: AIR,
}

# IDs cuyo bloque destino es equivalente directo (kind 0). El resto de
# LEGACY_BASE son aproximaciones (kind 1).
LEGACY_EXACT = {
    0, 1, 2, 3, 4, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22, 24,
    26, 27, 28, 37, 38, 39, 40, 45, 46, 47, 49, 50, 51, 52, 53, 54, 56, 58,
    59, 60, 61, 62, 64, 65, 66, 67, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78,
    79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 96, 98, 99, 100,
    101, 102, 103, 104, 105, 107, 108, 109, 110, 112, 113, 114, 115, 116,
    117, 118, 119, 120, 121, 122,
}

_LEGACY_DOUBLE_SLABS = {
    0: (STONE_DOUBLE_SLAB, 0), 1: (SANDSTONE_DOUBLE_SLAB, 0),
    2: (WOOD_DOUBLE_SLAB, 1), 3: (COBBLE_DOUBLE_SLAB, 0),
    4: (BRICK_DOUBLE_SLAB, 0), 5: (STONE_BRICK_DOUBLE_SLAB, 0),
    6: (STONE_DOUBLE_SLAB, 1), 7: (SANDSTONE_DOUBLE_SLAB, 1),
}
_LEGACY_SLABS = {
    0: (STONE_SLAB, 0), 1: (SANDSTONE_SLAB, 0),
    2: (WOOD_SLAB, 1), 3: (COBBLE_SLAB, 0),
    4: (BRICK_SLAB, 0), 5: (STONE_BRICK_SLAB, 0),
    6: (STONE_SLAB, 1), 7: (SANDSTONE_SLAB, 1),
}


def map_legacy(id_: int, data: int) -> tuple[int, int]:
    """Mapea un bloque clásico (ID + metadata 0..15) a (id MineRust, kind)."""
    d = data & 0x0F
    if id_ == 5:  # planks (especies)
        return PLANKS, (0 if d == 0 else 1)
    if id_ == 6:
        return LEAVES, 1
    if id_ == 17:  # log (roble/spruce/abedul/jungla)
        return LOG, (0 if (d & 3) == 0 else 1)
    if id_ == 18:  # leaves
        return LEAVES, (0 if (d & 3) == 0 else 1)
    if id_ == 24:  # sandstone (normal/chiseled/smooth)
        return SANDSTONE, (0 if (d & 3) == 0 else 1)
    if id_ == 31:  # tallgrass (tall grass/fern/matorral)
        return TALL_GRASS, (0 if d == 1 else 1)
    if id_ == 35:  # lana
        return WOOL_COLORS[COLOR_ORDER[d]], 0
    if id_ == 43:  # double_stone_slab
        return _LEGACY_DOUBLE_SLABS.get(d & 7, (STONE_DOUBLE_SLAB, 1))
    if id_ == 44:  # stone_slab (bit 8 = mitad superior, no doble)
        return _LEGACY_SLABS.get(d & 7, (STONE_SLAB, 1))
    if id_ == 55:  # redstone wire con potencia
        return WIRE_BASE + max(0, min(15, d)), 0
    if id_ == 59:  # trigo
        return WHEAT_BASE + min(d, 7), 0
    if id_ == 60:  # farmland
        return (FARMLAND_WET if d >= 7 else FARMLAND_DRY), 0
    if id_ in (64, 71):  # puertas de madera / hierro
        upper = bool(d & 0x8)
        is_open = bool(d & 0x4)
        target = (63 if is_open else 61) if upper else (62 if is_open else 60)
        return target, (0 if id_ == 64 else 1)
    if id_ in (193, 194, 195, 196, 197):  # puertas de madera modernas (1.8)
        upper = bool(d & 0x8)
        is_open = bool(d & 0x4)
        target = (63 if is_open else 61) if upper else (62 if is_open else 60)
        return target, 1
    if id_ == 93 or id_ == 94:
        return 64, 1
    if id_ == 120:  # end_portal_frame con ojo en bit 0x4
        return (END_PORTAL_FRAME_EYE if d & 0x4 else END_PORTAL_FRAME), 0
    if id_ == 95:  # stained glass
        return GLASS, 1
    if id_ == 97:  # monster egg (variantes de piedra)
        variants = {
            0: (STONE, 1), 1: (COBBLE, 1), 2: (STONE_BRICK, 1),
            3: (MOSSY_STONE_BRICK, 1), 4: (CRACKED_STONE_BRICK, 1),
            5: (STONE_BRICK, 1),
        }
        return variants.get(d & 7, (STONE, 1))
    if id_ == 98:  # stone bricks
        variants = {0: (STONE_BRICK, 0), 1: (MOSSY_STONE_BRICK, 0),
                    2: (CRACKED_STONE_BRICK, 0)}
        return variants.get(d & 3, (STONE_BRICK, 1))
    if id_ == 125:  # double_wooden_slab (variante en bits bajos)
        return WOOD_DOUBLE_SLAB, (0 if (d & 7) == 0 else 1)
    if id_ == 126:  # wooden_slab (bit 8 = mitad superior, no doble)
        return WOOD_SLAB, (0 if (d & 7) == 0 else 1)
    if id_ == 127:
        return TALL_GRASS, 1
    if id_ == 139:
        return FENCE, 1
    if id_ == 144:  # cabezas
        return AIR, 1
    if id_ == 151 or id_ == 178:
        return STONE_SLAB, 1
    if id_ == 155:  # quartz block
        return SANDSTONE, 1
    if id_ == 159:  # stained hardened clay
        return WOOL_COLORS[COLOR_ORDER[d]], 1
    if id_ == 160:
        return GLASS, 1
    if id_ == 161:
        return LEAVES, 1
    if id_ == 162:
        return LOG, 1
    if id_ == 171:  # carpet
        return WOOL_COLORS[COLOR_ORDER[d]], 1
    if id_ == 172:
        return CLAY, 1
    if id_ == 175:
        return TALL_GRASS, 1
    if id_ in (176, 177):  # banners (color en tile entity)
        return WHITE_WOOL, 1
    if id_ in (198,):
        return TORCH, 1
    if id_ in (199, 200):
        return END_STONE, 1
    if id_ in (201, 202, 206):
        return END_STONE, 1
    if id_ == 203:
        return STONE_BRICK_STAIRS, 1
    if id_ == 204:
        return STONE_DOUBLE_SLAB, 1
    if id_ == 205:
        return STONE_SLAB, 1
    if id_ == 207:
        return WHEAT_BASE, 1
    if id_ == 208:
        return DIRT, 1
    if id_ == 209:
        return END_PORTAL, 1
    if id_ == 210 or id_ == 211:
        return AIR, 1
    if id_ == 212:
        return ICE, 1
    if id_ == 213:
        return NETHERRACK, 1
    if id_ == 214:
        return WOOL_COLORS["red"], 1
    if id_ == 215:
        return NETHER_BRICK, 1
    if id_ == 216:
        return SANDSTONE, 1
    if id_ == 217:
        return AIR, 1
    if id_ == 218:
        return FURNACE, 1
    if 219 <= id_ <= 234:  # shulker boxes
        return WOOL_COLORS[COLOR_ORDER[id_ - 219]], 1
    if 235 <= id_ <= 250:  # glazed terracotta
        return WOOL_COLORS[COLOR_ORDER[id_ - 235]], 1
    if id_ == 251 or id_ == 252:  # concrete / concrete powder
        return WOOL_COLORS[COLOR_ORDER[d]], 1
    if id_ == 255:
        return AIR, 1
    if id_ in LEGACY_BASE:
        return LEGACY_BASE[id_], (0 if id_ in LEGACY_EXACT else 1)
    return -1, 2

# ---------------------------------------------------------------------------
# Parseadores de formatos
# ---------------------------------------------------------------------------

def _map_palette_entry(name: str, props: dict[str, str] | None, fallback: int,
                       strict: bool) -> tuple[int, str, int]:
    """Devuelve (bloque MineRust, etiqueta de origen, kind) sin tocar Stats."""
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
        return fallback, src, 2
    return target, src, kind


def _palette_block(name: str, props: dict[str, str] | None, stats: Stats,
                   fallback: int, strict: bool) -> int:
    """Compatibilidad: mapea una entrada de paleta y anota 1 uso."""
    target, src, kind = _map_palette_entry(name, props, fallback, strict)
    stats.add(src, target, kind)
    return target


def _record_palette_stats(stats: Stats, entries: list[tuple[int, str, int] | None],
                          usage: list[int]) -> None:
    """Anota en Stats los bloques REALES usados (no entradas de paleta)."""
    for entry, n in zip(entries, usage):
        if n <= 0 or entry is None:
            continue
        target, src, kind = entry
        if target == AIR and kind == 0:
            continue
        stats.add(src, target, kind, n)


def _parse_sponge(root: dict, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    # Sponge Schematic v3 envuelve todo en un compuesto "Schematic".
    if isinstance(root.get("Schematic"), dict):
        root = root["Schematic"]
    try:
        version = int(root.get("Version", 1))
    except (TypeError, ValueError):
        version = 1
    palette_src = root
    blocks_obj = root.get("Blocks")
    if isinstance(blocks_obj, dict):
        palette_src = blocks_obj
        data = blocks_obj.get("Data")
        if data is None:
            data = blocks_obj.get("BlockData")
        if data is None:
            data = root.get("BlockData")
    elif isinstance(blocks_obj, (bytes, bytearray)):
        # Variante rara: .schem con campos de bloque clásicos + Palette.
        return _parse_classic(root, stats, fallback, strict)
    else:
        data = root.get("BlockData")
    if data is None and isinstance(root.get("Blocks"), dict):
        data = root["Blocks"].get("Data")
    if data is None:
        raise NBTError("Schematic Sponge sin BlockData/Data")
    palette = palette_src.get("Palette")
    if not isinstance(palette, dict) or not palette:
        raise NBTError("Schematic Sponge sin Palette")
    w, h, l = _triple_ints([root.get("Width", 0), root.get("Height", 0), root.get("Length", 0)],
                           "Sponge")
    _check_dims(w, h, l, "Sponge")
    try:
        max_idx = max(int(v) for v in palette.values())
    except (TypeError, ValueError) as e:
        raise NBTError("paleta Sponge con índices no enteros") from e
    if max_idx < 0 or max_idx >= MAX_VOLUME:
        raise NBTError("índice de paleta Sponge fuera de rango")
    by_idx: list[tuple[int, str, int] | None] = [None] * (max_idx + 1)
    seen_idx = set()
    for name, idx in palette.items():
        try:
            idx = int(idx)
        except (TypeError, ValueError) as e:
            raise NBTError("índice de paleta Sponge no entero") from e
        if idx < 0 or idx >= len(by_idx):
            raise NBTError("índice de paleta Sponge fuera de rango")
        if idx in seen_idx:
            continue
        seen_idx.add(idx)
        base, props = _parse_state_string(str(name))
        by_idx[idx] = _map_palette_entry(base, props, fallback, strict)
    total = w * h * l
    # Decodificar VarInts (LEB128 sin signo, 7 bits).
    if isinstance(data, (bytes, bytearray, memoryview)):
        raw = bytes(data)
    elif isinstance(data, list):
        if any(not isinstance(b, int) or b < 0 or b > 255 for b in data):
            raise NBTError("BlockData Sponge contiene valores fuera de rango")
        raw = bytes(data)
    else:
        raise NBTError("BlockData Sponge con tipo inválido")
    blocks = bytearray(total)
    usage = [0] * len(by_idx)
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
        if value >= len(by_idx) or by_idx[value] is None:
            raise NBTError(f"índice de paleta Sponge fuera de rango o ausente: {value}")
        entry = by_idx[value]
        blocks[i] = entry[0]
        usage[value] += 1
    _record_palette_stats(stats, by_idx, usage)
    desc = f"Sponge Schematic v{version}"
    dv = root.get("DataVersion")
    if dv is not None:
        try:
            desc += f" (DataVersion {int(dv)})"
        except (TypeError, ValueError):
            pass
    return Volume(w, h, l, blocks), desc


def _parse_classic(root: dict, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    w, h, l = _triple_ints([root.get("Width", 0), root.get("Height", 0), root.get("Length", 0)],
                           ".schematic")
    _check_dims(w, h, l, ".schematic")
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
    cache: dict[tuple[int, int], tuple[int, str, int]] = {}
    usage: dict[tuple[int, int], int] = defaultdict(int)
    for i in range(total):
        bid = raw[i]
        if add is not None:
            nib = add[i // 2] if i // 2 < len(add) else 0
            high = (nib & 0x0F) if (i % 2 == 0) else ((nib >> 4) & 0x0F)
            bid |= (high & 0x0F) << 8
        d = data[i] & 0x0F
        key = (bid, d)
        entry = cache.get(key)
        if entry is None:
            target, kind = map_legacy(bid, d)
            src = f"legacy:{bid}:{d}"
            if target < 0 or kind == 2:
                if strict:
                    raise NBTError(f"bloque legacy sin equivalencia: id={bid} data={d}")
                entry = (fallback, src, 2)
            else:
                entry = (target, src, kind)
            cache[key] = entry
        blocks[i] = entry[0]
        usage[key] += 1
    for key, entry in cache.items():
        target, src, kind = entry
        if target == AIR and kind == 0:
            continue
        stats.add(src, target, kind, usage[key])
    return Volume(w, h, l, blocks), "MCEdit/WorldEdit .schematic clásico"


def _parse_vanilla_structure(root: dict, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    w, h, l = _triple_ints(root.get("size"), "estructura NBT (size)")
    _check_dims(w, h, l, "estructura NBT")
    palette = root.get("palette")
    if palette is None and isinstance(root.get("palettes"), list):
        # Estructuras con variantes aleatorias (p. ej. naufragios): se usa
        # la primera paleta; todas comparten el índice state de cada bloque.
        palettes = root["palettes"]
        palette = palettes[0] if palettes else None
    blocks_list = root.get("blocks")
    if not isinstance(palette, list) or not isinstance(blocks_list, list):
        raise NBTError("estructura NBT sin palette(s)/blocks")
    palette_entries: list[tuple[int, str, int] | None] = []
    for entry in palette:
        if isinstance(entry, dict):
            name = str(entry.get("Name", "minecraft:air"))
            props_raw = entry.get("Properties") or {}
            props = {str(k).lower(): str(v).lower() for k, v in props_raw.items()} if isinstance(props_raw, dict) else {}
            base, parsed_props = _parse_state_string(name)
            if props:
                merged = dict(parsed_props)
                merged.update(props)
                props = merged
            else:
                props = parsed_props
            palette_entries.append(_map_palette_entry(base, props, fallback, strict))
        elif isinstance(entry, str):
            base, props = _parse_state_string(entry)
            palette_entries.append(_map_palette_entry(base, props, fallback, strict))
        else:
            palette_entries.append((AIR, "air", 0))
    total = w * h * l
    blocks = bytearray(total)
    usage = [0] * len(palette_entries)
    for b in blocks_list:
        if not isinstance(b, dict):
            continue
        pos = b.get("pos")
        if not isinstance(pos, list) or len(pos) != 3:
            continue
        try:
            x, y, z = [int(v) for v in pos]
            state = int(b.get("state", 0))
        except (TypeError, ValueError):
            continue
        if 0 <= x < w and 0 <= y < h and 0 <= z < l and 0 <= state < len(palette_entries):
            entry = palette_entries[state]
            if entry is None:
                continue
            blocks[x + w * (z + l * y)] = entry[0]
            usage[state] += 1
    _record_palette_stats(stats, palette_entries, usage)
    desc = "Estructura vanilla (.nbt)"
    dv = root.get("DataVersion")
    if dv is not None:
        try:
            desc += f" (DataVersion {int(dv)})"
        except (TypeError, ValueError):
            pass
    return Volume(w, h, l, blocks), desc


def _litematic_bits(palette_len: int, count: int, states_len: int) -> int:
    """Litematica empaqueta con max(2, bits_necesarios), pero algunos
    exportadores antiguos usan 1 bit para 2 estados: elegimos el mayor
    ancho que quepa en el array de longs."""
    if palette_len <= 1:
        needed = 1
    else:
        needed = max(1, (palette_len - 1).bit_length())
    standard = max(2, needed)
    candidates = [standard]
    if needed != standard:
        candidates.append(needed)
    for bits in candidates:
        need_longs = (count * bits + 63) // 64
        if states_len >= need_longs:
            return bits
    return standard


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
    parsed_regions = []
    min_x = min_y = min_z = 1 << 30
    max_x = max_y = max_z = -(1 << 30)
    for rname, reg in regions.items():
        if not isinstance(reg, dict):
            continue
        pos = reg.get("Position") or {}
        size = reg.get("Size") or {}
        try:
            px, py, pz = int(pos.get("x", 0)), int(pos.get("y", 0)), int(pos.get("z", 0))
            sx, sy, sz = int(size.get("x", 0)), int(size.get("y", 0)), int(size.get("z", 0))
        except (TypeError, ValueError, AttributeError) as e:
            raise NBTError(f"región litematic '{rname}' con posición/tamaño inválido") from e
        if sx == 0 or sy == 0 or sz == 0:
            continue
        ax, ay, az = abs(sx), abs(sy), abs(sz)
        _check_dims(ax, ay, az, f"región litematic '{rname}'")
        x0, x1 = (px, px + sx) if sx > 0 else (px + sx, px)
        y0, y1 = (py, py + sy) if sy > 0 else (py + sy, py)
        z0, z1 = (pz, pz + sz) if sz > 0 else (pz + sz, pz)
        sx, sy, sz = ax, ay, az
        palette = reg.get("BlockStatePalette")
        states_raw = reg.get("BlockStates")
        if not isinstance(palette, list) or not palette:
            raise NBTError(f"región litematic '{rname}' sin BlockStatePalette")
        if states_raw is None:
            states_raw = []
        if not isinstance(states_raw, list):
            raise NBTError(f"región litematic '{rname}' con BlockStates inválido")
        palette_entries: list[tuple[int, str, int] | None] = []
        for entry in palette:
            if isinstance(entry, dict):
                name = str(entry.get("Name", "minecraft:air"))
                props_raw = entry.get("Properties") or {}
                props = {str(k).lower(): str(v).lower() for k, v in props_raw.items()} if isinstance(props_raw, dict) else {}
                base, parsed_props = _parse_state_string(name)
                if props:
                    merged = dict(parsed_props)
                    merged.update(props)
                    props = merged
                else:
                    props = parsed_props
                palette_entries.append(_map_palette_entry(base, props, fallback, strict))
            elif isinstance(entry, str):
                base, props = _parse_state_string(entry)
                palette_entries.append(_map_palette_entry(base, props, fallback, strict))
            else:
                palette_entries.append((AIR, "air", 0))
        count = sx * sy * sz
        if not states_raw:
            if len(palette_entries) == 1:
                states_u = [0] * count
            else:
                raise NBTError(f"región litematic '{rname}' sin BlockStates")
        else:
            bits = _litematic_bits(len(palette_entries), count, len(states_raw))
            states_u = _litematic_unpack(states_raw, count, bits)
        parsed_regions.append((x0, y0, z0, sx, sy, sz, palette_entries, states_u))
        min_x = min(min_x, x0); max_x = max(max_x, x1)
        min_y = min(min_y, y0); max_y = max(max_y, y1)
        min_z = min(min_z, z0); max_z = max(max_z, z1)
    if not parsed_regions:
        raise NBTError("litematic sin regiones válidas")
    w, h, l = max_x - min_x, max_y - min_y, max_z - min_z
    _check_dims(w, h, l, "litematic")
    blocks = bytearray(w * h * l)
    for (rx, ry, rz, sx, sy, sz, palette_entries, states) in parsed_regions:
        ox, oy, oz = rx - min_x, ry - min_y, rz - min_z
        usage = [0] * len(palette_entries)
        # Orden litematic: x más rápido, luego z, luego y.
        for y in range(sy):
            for z in range(sz):
                dst_base = (oy + y) * l * w + (oz + z) * w + ox
                src_base = y * sz * sx + z * sx
                for x in range(sx):
                    st = states[src_base + x]
                    if st < 0 or st >= len(palette_entries):
                        raise NBTError("índice de BlockStates litematic fuera de rango")
                    entry = palette_entries[st]
                    if entry is None:
                        continue
                    blocks[dst_base + x] = entry[0]
                    usage[st] += 1
        _record_palette_stats(stats, palette_entries, usage)
    desc = "Litematica (.litematic)"
    dv = root.get("MinecraftDataVersion")
    if dv is not None:
        try:
            desc += f" (DataVersion {int(dv)})"
        except (TypeError, ValueError):
            pass
    return Volume(w, h, l, blocks), desc


def _bedrock_states(raw) -> dict[str, str]:
    """Normaliza los estados de Bedrock (booleanos, tipos de piedra/madera,
    color, mitad de puerta…) a las propiedades que entiende map_state."""
    if not isinstance(raw, dict):
        return {}
    out: dict[str, str] = {}
    for k, v in raw.items():
        ks = str(k).lower()
        if isinstance(v, bool):
            val = "true" if v else "false"
        else:
            val = str(v).lower()
        if ks == "color":
            out["color"] = val
        elif ks in ("stone_type", "stone_brick_type", "wood_type", "old_log_type",
                    "new_log_type", "prismarine_block_type",
                    "monster_egg_stone_type"):
            out["variant"] = val
        elif ks == "sand_type":
            out["type"] = val
        elif ks == "half":
            out["half"] = val
        elif ks in ("open_bit",):
            out["open"] = val
        elif ks in ("upper_block_bit",):
            out["half"] = "upper" if val in ("1", "true") else "lower"
        elif ks in ("moisture", "age", "power", "lit"):
            out[ks] = val
    return out


def _parse_mcstructure(root: dict, stats: Stats, fallback: int,
                       strict: bool) -> tuple[Volume, str]:
    """Bedrock Edition .mcstructure (NBT little-endian)."""
    fmt_ver = int(root.get("format_version", 1) or 1)
    size = root.get("size")
    if not isinstance(size, list) or len(size) != 3:
        raise NBTError(".mcstructure sin size[3]")
    w, h, l = _triple_ints(size, ".mcstructure (size)")
    _check_dims(w, h, l, ".mcstructure")
    structure = root.get("structure")
    compression = int(root.get("compression", 0) or 0)
    if isinstance(structure, (bytes, bytearray)) or compression == 1:
        raw = bytes(structure.get("structure") if isinstance(structure, dict) else (structure or b""))
        try:
            dec = zlib.decompress(raw)
        except zlib.error as e:
            raise NBTError(f".mcstructure con structure comprimido corrupto: {e}") from e
        if dec[:1] == b"\x0a":
            structure = _decode_nbt_root(dec, "<")
        else:
            r = _NBTReader(dec, "<")
            structure = r.payload(10)
    if not isinstance(structure, dict):
        raise NBTError(".mcstructure sin structure")
    palette_root = structure.get("palette") or {}
    default_palette = palette_root.get("default") if isinstance(palette_root, dict) else None
    if not isinstance(default_palette, dict):
        raise NBTError(".mcstructure sin palette.default")
    block_palette = default_palette.get("block_palette")
    if not isinstance(block_palette, list) or not block_palette:
        raise NBTError(".mcstructure sin block_palette")
    entries: list[tuple[int, str, int] | None] = []
    for entry in block_palette:
        if not isinstance(entry, dict):
            entries.append(None)
            continue
        name = str(entry.get("name", entry.get("Name", "minecraft:air")))
        states = _bedrock_states(entry.get("states", entry.get("States")))
        base, parsed_props = _parse_state_string(name)
        merged = dict(parsed_props)
        merged.update(states)
        entries.append(_map_palette_entry(base, merged, fallback, strict))
    block_indices = structure.get("block_indices")
    if not isinstance(block_indices, list) or not block_indices:
        raise NBTError(".mcstructure sin block_indices")
    primary = block_indices[0]
    if not isinstance(primary, list):
        raise NBTError(".mcstructure con block_indices inválidos")
    total = w * h * l
    if len(primary) < total:
        raise NBTError(f".mcstructure truncado: {len(primary)} < {total} celdas")
    blocks = bytearray(total)
    usage = [0] * len(entries)
    # Orden Bedrock: index = x*(sizeY*sizeZ) + y*sizeZ + z; Volume: x + sx*(z + sz*y).
    for i in range(total):
        idx = int(primary[i]) if isinstance(primary[i], int) else 0
        x = i // (h * l)
        rem = i % (h * l)
        y = rem // l
        z = rem % l
        if 0 <= x < w and 0 <= y < h and 0 <= z < l:
            dst = x + w * (z + l * y)
            if idx < 0 or idx >= len(entries):
                blocks[dst] = AIR
            else:
                entry = entries[idx]
                if entry is None:
                    continue
                blocks[dst] = entry[0]
                usage[idx] += 1
    _record_palette_stats(stats, entries, usage)
    return Volume(w, h, l, blocks), f"Bedrock .mcstructure (formato v{fmt_ver})"


def _parse_minecraft_file_inner(path: str, stats: Stats, fallback: int,
                                strict: bool) -> tuple[Volume, str]:
    if path.lower().endswith(".mcstructure"):
        root = read_nbt_file_le(path)
        return _parse_mcstructure(root, stats, fallback, strict)
    first_err: NBTError | None = None
    try:
        root = read_nbt_file(path)
    except NBTError as e:
        first_err = e
        root = None
    if root is not None:
        # Detección por estructura del NBT Java (big-endian).
        if isinstance(root.get("Regions"), dict):
            return _parse_litematic(root, stats, fallback, strict)
        if isinstance(root.get("Schematic"), dict) and "Blocks" in root["Schematic"]:
            return _parse_sponge(root, stats, fallback, strict)
        if "Palette" in root and ("BlockData" in root or isinstance(root.get("Blocks"), dict)):
            return _parse_sponge(root, stats, fallback, strict)
        if isinstance(root.get("Blocks"), dict) and "Palette" in root["Blocks"] and (
            "Data" in root["Blocks"] or "BlockData" in root["Blocks"]
        ):
            return _parse_sponge(root, stats, fallback, strict)
        if isinstance(root.get("Blocks"), (bytes, bytearray)) and "Width" in root and "Height" in root:
            return _parse_classic(root, stats, fallback, strict)
        if ("palette" in root or "palettes" in root) and "blocks" in root and "size" in root:
            return _parse_vanilla_structure(root, stats, fallback, strict)
        if "structure" in root and "size" in root:
            # Un .mcstructure Bedrock renombrado a .nbt (big-endian no
            # debería tener 'structure' como compuesto de Bedrock, pero
            # algunos exportadores lo aceptan; se intenta LE abajo).
            pass
    # Segundo intento: NBT little-endian de Bedrock (.mcstructure renombrado).
    try:
        root_le = read_nbt_file_le(path)
    except NBTError:
        if first_err is not None:
            raise first_err
        root_le = None
    if isinstance(root_le, dict) and "structure" in root_le and "size" in root_le:
        return _parse_mcstructure(root_le, stats, fallback, strict)
    if first_err is not None:
        raise first_err
    raise NBTError(
        "NBT no reconocido como .schematic, .schem (Sponge v1/v2/v3), "
        "estructura vanilla .nbt, .litematic o .mcstructure de Bedrock. "
        "(Los mundos completos .mca/.mcworld aún no están soportados.)"
    )


def parse_minecraft_file(path: str, stats: Stats, fallback: int, strict: bool) -> tuple[Volume, str]:
    try:
        return _parse_minecraft_file_inner(path, stats, fallback, strict)
    except NBTError:
        raise
    except (struct.error, IndexError, KeyError, OverflowError, TypeError, UnicodeError) as e:
        raise NBTError(f"archivo de Minecraft corrupto o no soportado: {e}") from e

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
        description="Convierte construcciones de Minecraft (.schematic/.schem/.nbt/.litematic/"
                    ".mcstructure) a MineRust (.mcstruct/.mcworld) mediante MapForge, "
                    "sustituyendo bloques modernos por equivalentes similares.",
        epilog="Formatos: .schematic clásico, Sponge .schem v1/v2/v3, estructura vanilla .nbt, "
               ".litematic y .mcstructure de Bedrock.",
    )
    ap.add_argument("input", help="archivo de Minecraft (.schematic, .schem, .nbt, .litematic, .mcstructure)")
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
            # Límites del mapa MineRust 192×192×256: y=5 es la primera capa utilizable.
            if vol.sx > 192 or vol.sz > 192 or vol.sy > 251:
                raise RuntimeError(
                    f"la construcción {vol.sx}×{vol.sy}×{vol.sz} no cabe en un mapa MineRust "
                    "192×192×256 (máx. 192×251×192 desde y=5). Recorta/selecciona una región menor "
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
