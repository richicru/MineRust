#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Tests del importador de Minecraft de MapForge (solo stdlib)."""

import gzip
import os
import struct
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mc_import as mi


# --- codificador NBT mínimo para construir fixtures ------------------------

def _s(txt: str) -> bytes:
    b = txt.encode("utf-8")
    return struct.pack(">H", len(b)) + b


def _tag(t: int, name: str, payload: bytes) -> bytes:
    return bytes([t]) + _s(name) + payload


def _compound_body(items: dict) -> bytes:
    out = bytearray()
    for k, (t, payload) in items.items():
        out += _tag(t, k, payload)
    out += b"\x00"
    return bytes(out)


def nbt_root(items: dict) -> bytes:
    return b"\x0a" + _s("") + _compound_body(items) + b""  # compound_body ya cierra


def nbt_compound(items: dict):
    return 10, _compound_body(items)


def nbt_list(elem_type: int, payloads: list[bytes]):
    return 9, bytes([elem_type]) + struct.pack(">i", len(payloads)) + b"".join(payloads)


def nbt_str(s: str):
    return 8, _s(s)


def nbt_i32(v: int):
    return 3, struct.pack(">i", v)


def nbt_i16(v: int):
    return 2, struct.pack(">h", v)


def nbt_i64(v: int):
    return 4, struct.pack(">q", v)


def nbt_bytearray(data: bytes):
    return 7, struct.pack(">i", len(data)) + data


def nbt_longarray(vals: list[int]):
    return 12, struct.pack(">i", len(vals)) + b"".join(struct.pack(">Q", v & ((1 << 64) - 1)) for v in vals)


def nbt_intarray(vals: list[int]):
    return 11, struct.pack(">i", len(vals)) + b"".join(struct.pack(">i", v) for v in vals)


def pack_longs(vals: list[int], bits: int) -> list[int]:
    out: list[int] = []
    for i, v in enumerate(vals):
        bit = i * bits
        for b in range(bits):
            if (v >> b) & 1:
                pos = bit + b
                arr = pos >> 6
                off = pos & 63
                while len(out) <= arr:
                    out.append(0)
                out[arr] |= 1 << off
    return out


# --- Codificador NBT little-endian mínimo (Bedrock .mcstructure) --------

def _s_le(txt: str) -> bytes:
    b = txt.encode("utf-8")
    return struct.pack("<H", len(b)) + b


def _tag_le(t: int, name: str, payload: bytes) -> bytes:
    return bytes([t]) + _s_le(name) + payload


def _compound_body_le(items: dict) -> bytes:
    out = bytearray()
    for k, (t, payload) in items.items():
        out += _tag_le(t, k, payload)
    out += b"\x00"
    return bytes(out)


def nbt_root_le(items: dict) -> bytes:
    return b"\x0a" + _s_le("") + _compound_body_le(items)


def nbt_compound_le(items: dict):
    return 10, _compound_body_le(items)


def nbt_list_le(elem_type: int, payloads: list[bytes]):
    return 9, bytes([elem_type]) + struct.pack("<i", len(payloads)) + b"".join(payloads)


def nbt_str_le(s: str):
    return 8, _s_le(s)


def nbt_i32_le(v: int):
    return 3, struct.pack("<i", v)


def nbt_intarray_le(vals: list[int]):
    return 11, struct.pack("<i", len(vals)) + b"".join(struct.pack("<i", v) for v in vals)


class ImportTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="mcimport_test_")

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, name: str, raw_nbt: bytes, gz: bool = True) -> str:
        data = gzip.compress(raw_nbt) if gz else raw_nbt
        p = os.path.join(self.tmp.name, name)
        with open(p, "wb") as f:
            f.write(data)
        return p

    def test_schematic_clasico_con_data_y_wool(self):
        w, h, l = 3, 2, 2
        # Orden clásico: x + z*W + y*W*L
        blocks = bytes([
            1, 3, 35,       # y=0,z=0: stone, dirt, wool
            5, 44, 45,      # y=0,z=1: planks, slab, bricks
            50, 53, 109,    # y=1,z=0: torch, oak stairs, stone brick stairs
            20, 4, 17,      # y=1,z=1: glass, cobble, log
        ])
        data = bytearray(12)
        data[2] = 14      # lana roja (data 14)
        data[11] = 0      # tronco de roble
        root = {
            "Width": nbt_i16(w), "Height": nbt_i16(h), "Length": nbt_i16(l),
            "Blocks": nbt_bytearray(blocks), "Data": nbt_bytearray(bytes(data)),
        }
        path = self.write("casa.schematic", nbt_root(root))
        stats = mi.Stats()
        vol, desc = mi.parse_minecraft_file(path, stats, mi.STONE, True)
        self.assertIn("schematic", desc)
        self.assertEqual((vol.sx, vol.sy, vol.sz), (3, 2, 2))
        expected = [
            [mi.STONE, mi.DIRT, 180],
            [mi.PLANKS, mi.STONE_SLAB, mi.BRICKS],
            [mi.TORCH, mi.WOOD_STAIRS, mi.STONE_BRICK_STAIRS],
            [mi.GLASS, mi.COBBLE, mi.LOG],
        ]
        for y in range(h):
            for z in range(l):
                for x in range(w):
                    self.assertEqual(vol.get(x, y, z), expected[y * l + z][x], (x, y, z))
        self.assertEqual(stats.totals()[2], 0)

    def test_sponge_v2_y_v3(self):
        w, h, l = 2, 2, 2
        palette = {
            "minecraft:air": 0,
            "minecraft:stone_bricks": 1,
            "minecraft:red_wool": 2,
            "minecraft:oak_stairs[half=top,facing=north]": 3,
            "minecraft:oak_door[half=lower]": 4,
            "minecraft:oak_door[half=upper]": 5,
            "minecraft:granite": 6,
            "minecraft:poppy": 7,
            "minecraft:oak_leaves[persistent=true]": 8,
        }
        # Orden Sponge: x + z*W + y*W*L
        indices = [1, 2, 4, 5, 3, 0, 6, 7]
        data = bytes(indices)  # índices <128: VarInt de 1 byte
        base = {
            "Version": nbt_i32(2), "Width": nbt_i16(w), "Height": nbt_i16(h),
            "Length": nbt_i16(l),
            "Palette": nbt_compound({k: nbt_i32(v) for k, v in palette.items()}),
            "BlockData": nbt_bytearray(data),
        }
        p2 = self.write("sponge2.schem", nbt_root(base))
        stats = mi.Stats()
        vol, desc = mi.parse_minecraft_file(p2, stats, mi.STONE, True)
        self.assertIn("v2", desc)
        self.assertEqual(vol.get(0, 0, 0), mi.STONE_BRICK)
        self.assertEqual(vol.get(1, 0, 0), 180)
        self.assertEqual(vol.get(0, 0, 1), 60)
        self.assertEqual(vol.get(1, 0, 1), 61)
        self.assertEqual(vol.get(0, 1, 0), mi.WOOD_STAIRS)
        self.assertEqual(vol.get(1, 1, 0), mi.AIR)
        self.assertEqual(vol.get(0, 1, 1), mi.STONE)   # granite aprox
        self.assertEqual(vol.get(1, 1, 1), mi.ROSE)
        self.assertGreaterEqual(stats.totals()[1], 1)

        # Sponge v3: BlockData dentro de Blocks; probar índice VarInt >127.
        pal3 = {f"minecraft:stone": 0}
        for i in range(1, 130):
            pal3[f"minecraft:air"] = pal3.get("minecraft:air", 0)
        # Generar paleta con 130 entradas válidas no triviales.
        pal3 = {"minecraft:stone": 0, "minecraft:dirt": 1, "minecraft:air": 129}
        # 3 celdas: índices 0, 1, 129 (129 => VarInt 0x81 0x01)
        root3 = {
            "Version": nbt_i32(3), "Width": nbt_i16(3), "Height": nbt_i16(1),
            "Length": nbt_i16(1),
            "Blocks": nbt_compound({
                "Palette": nbt_compound({k: nbt_i32(v) for k, v in pal3.items()}),
                "Data": nbt_bytearray(bytes([0, 1, 0x81, 0x01])),
            }),
        }
        p3 = self.write("sponge3.schem", nbt_root(root3))
        v3, desc3 = mi.parse_minecraft_file(p3, mi.Stats(), mi.STONE, True)
        self.assertIn("v3", desc3)
        self.assertEqual([v3.get(0, 0, 0), v3.get(1, 0, 0), v3.get(2, 0, 0)],
                         [mi.STONE, mi.DIRT, mi.AIR])

    def test_estructura_vanilla_nbt(self):
        root = {
            "size": nbt_list(3, [struct.pack(">i", 2)] * 3),
            "palette": nbt_list(10, [
                _compound_body({"Name": nbt_str("minecraft:oak_log"),
                                "Properties": nbt_compound({"axis": nbt_str("y")})}),
                _compound_body({"Name": nbt_str("minecraft:white_wool")}),
                _compound_body({"Name": nbt_str("minecraft:poppy")}),
            ]),
            "blocks": nbt_list(10, [
                _compound_body({"pos": nbt_intarray([0, 0, 0]), "state": nbt_i32(0)}),
                _compound_body({"pos": nbt_intarray([1, 0, 1]), "state": nbt_i32(1)}),
                _compound_body({"pos": nbt_intarray([0, 1, 1]), "state": nbt_i32(2)}),
            ]),
        }
        path = self.write("struct.nbt", nbt_root(root))
        vol, desc = mi.parse_minecraft_file(path, mi.Stats(), mi.STONE, True)
        self.assertIn("vanilla", desc)
        self.assertEqual((vol.sx, vol.sy, vol.sz), (2, 2, 2))
        self.assertEqual(vol.get(0, 0, 0), mi.LOG)
        self.assertEqual(vol.get(0, 0, 1), mi.AIR)
        self.assertEqual(vol.get(1, 0, 1), mi.WHITE_WOOL)
        self.assertEqual(vol.get(0, 1, 1), mi.ROSE)

    def test_litematica_y_bitpacking(self):
        # Verifica el empaquetado que cruza límites de long (bits=5).
        vals = [0, 1, 2, 3, 4, 7, 15, 31] * 3
        longs = pack_longs(vals, 5)
        self.assertEqual(mi._litematic_unpack(longs, len(vals), 5), vals)
        # Fixture litematic: 2×2×2 con 3 estados (bits=2), 2 regiones.
        palette = [
            _compound_body({"Name": nbt_str("minecraft:stone")}),
            _compound_body({"Name": nbt_str("minecraft:red_wool")}),
            _compound_body({"Name": nbt_str("minecraft:air")}),
        ]
        # Orden litematic: x + z*sx + y*sx*sz
        values = [0, 1, 2, 0, 1, 1, 0, 0]
        longs = pack_longs(values, 2)
        reg = {
            "Position": nbt_compound({"x": nbt_i32(-2), "y": nbt_i32(0), "z": nbt_i32(3)}),
            "Size": nbt_compound({"x": nbt_i32(2), "y": nbt_i32(2), "z": nbt_i32(2)}),
            "BlockStatePalette": nbt_list(10, palette),
            "BlockStates": nbt_longarray(longs),
        }
        root = {
            "Version": nbt_i32(5),
            "MinecraftDataVersion": nbt_i32(2586),
            "Metadata": nbt_compound({"Name": nbt_str("Prueba")}),
            "Regions": nbt_compound({"Region0": nbt_compound(reg)}),
        }
        path = self.write("test.litematic", nbt_root(root))
        vol, desc = mi.parse_minecraft_file(path, mi.Stats(), mi.STONE, True)
        self.assertIn("Litematica", desc)
        self.assertEqual((vol.sx, vol.sy, vol.sz), (2, 2, 2))
        # Valores esperados: (x,z,y) en valores originales
        for y in range(2):
            for z in range(2):
                for x in range(2):
                    v = values[x + 2 * z + 4 * y]
                    expected = [mi.STONE, 180, mi.AIR][v]
                    self.assertEqual(vol.get(x, y, z), expected, (x, y, z))

    def test_rotacion_espejo_recorte_y_mcstruct(self):
        v = mi.Volume(3, 2, 2)
        v.set(0, 0, 0, mi.STONE)
        v.set(2, 1, 1, mi.BRICKS)
        r = mi.transform_volume(v, 90, "")
        self.assertEqual((r.sx, r.sy, r.sz), (2, 2, 3))
        self.assertEqual(r.get(1, 0, 0), mi.STONE)  # (x=0,z=0)->(l-1-z=1, x=0)
        self.assertEqual(r.get(0, 1, 2), mi.BRICKS)  # (2,1)->(0,2)
        m = mi.transform_volume(v, 0, "x")
        self.assertEqual(m.get(2, 0, 0), mi.STONE)
        t = mi.trim_volume(v)
        self.assertEqual((t.sx, t.sy, t.sz), (3, 2, 2))
        # Estructura con hueco en el borde izquierdo
        v2 = mi.Volume(4, 1, 1)
        v2.set(3, 0, 0, mi.GLASS)
        t2 = mi.trim_volume(v2)
        self.assertEqual((t2.sx, t2.sy, t2.sz), (1, 1, 1))
        # E/S .mcstruct RLE (MCFS v1)
        p = os.path.join(self.tmp.name, "s.mcstruct")
        mi.write_mcstruct(p, "Prueba", v)
        raw = Path(p).read_bytes()
        self.assertEqual(raw[:4], b"MCFS")
        self.assertEqual(struct.unpack_from("<H", raw, 4)[0], 1)
        self.assertEqual(struct.unpack_from("<III", raw, 6), (3, 2, 2))
        nlen = struct.unpack_from("<H", raw, 18)[0]
        self.assertEqual(raw[20:20 + nlen], b"Prueba")

    def test_bloques_modernos_se_sustituyen_por_similares(self):
        cases = {
            "minecraft:white_concrete": (mi.WHITE_WOOL, 1),
            "minecraft:red_concrete": (180, 1),
            "minecraft:orange_concrete_powder": (167, 1),
            "minecraft:light_blue_wool": (169, 0),
            "minecraft:light_gray_glazed_terracotta": (174, 1),
            "minecraft:black_carpet": (181, 1),
            "minecraft:deepslate_bricks": (mi.STONE_BRICK, 1),
            "minecraft:cracked_deepslate_tiles": (mi.CRACKED_STONE_BRICK, 1),
            "minecraft:deepslate_tile_stairs": (mi.STONE_BRICK_STAIRS, 1),
            "minecraft:deepslate_tile_slab[type=double]": (mi.STONE_BRICK_DOUBLE_SLAB, 1),
            "minecraft:tuff_bricks": (mi.STONE_BRICK, 1),
            "minecraft:polished_blackstone_bricks": (mi.STONE_BRICK, 1),
            "minecraft:mud_brick_stairs": (mi.BRICK_STAIRS, 1),
            "minecraft:mud_brick_slab": (mi.BRICK_SLAB, 1),
            "minecraft:mangrove_planks": (mi.PLANKS, 1),
            "minecraft:cherry_log": (mi.LOG, 1),
            "minecraft:bamboo_mosaic": (mi.PLANKS, 1),
            "minecraft:pale_oak_stairs": (mi.WOOD_STAIRS, 1),
            "minecraft:crimson_hyphae": (mi.LOG, 1),
            "minecraft:warped_planks": (mi.PLANKS, 1),
            "minecraft:spruce_door[half=upper]": (61, 1),
            "minecraft:oak_door[half=lower,open=true]": (62, 0),
            "minecraft:stripped_oak_log": (mi.LOG, 1),
            "minecraft:copper_block": (167, 1),
            "minecraft:waxed_oxidized_copper": (171, 1),
            "minecraft:cut_copper_stairs": (mi.STONE_BRICK_STAIRS, 1),
            "minecraft:copper_bulb": (mi.GLOWSTONE, 1),
            "minecraft:copper_grate": (mi.IRON_BARS, 1),
            "minecraft:copper_door[half=upper]": (61, 1),
            "minecraft:deepslate_coal_ore": (mi.COAL_ORE, 1),
            "minecraft:raw_gold_block": (170, 1),
            "minecraft:amethyst_block": (176, 1),
            "minecraft:sculk": (mi.OBSIDIAN, 1),
            "minecraft:ochre_froglight": (mi.GLOWSTONE, 1),
            "minecraft:chiseled_bookshelf": (mi.BOOKSHELF, 1),
            "minecraft:trial_spawner": (mi.MONSTER_SPAWNER, 1),
            "minecraft:crafter": (mi.CRAFTING_TABLE, 1),
            "minecraft:decorated_pot": (mi.CLAY, 1),
            "minecraft:end_rod": (mi.TORCH, 1),
            "minecraft:red_nether_brick_wall": (mi.NETHER_BRICK_FENCE, 1),
            "minecraft:white_banner": (mi.WHITE_WOOL, 1),
            "minecraft:potted_red_tulip": (mi.AIR, 1),
            "minecraft:player_head": (mi.AIR, 1),
            "minecraft:azalea_leaves": (mi.LEAVES, 1),
            "minecraft:spore_blossom": (mi.ROSE, 1),
            "minecraft:big_dripleaf": (mi.TALL_GRASS, 1),
            "minecraft:hanging_roots": (mi.TALL_GRASS, 1),
            "minecraft:polished_blackstone_pressure_plate": (mi.STONE_PLATE, 1),
            "minecraft:spruce_pressure_plate": (mi.WOOD_PLATE, 1),
            "minecraft:stone_slab[variant=quartz,half=top]": (mi.SANDSTONE_SLAB, 1),
            "minecraft:sign[rotation=4]": (mi.PLANKS, 1),
            "minecraft:standing_sign": (mi.PLANKS, 1),
            "minecraft:wall_sign": (mi.PLANKS, 1),
            "minecraft:oxidized_lightning_rod[facing=down]": (mi.IRON_BARS, 1),
            "minecraft:waxed_oxidized_lightning_rod": (mi.IRON_BARS, 1),
            "minecraft:oak_shelf": (mi.PLANKS, 1),
            "minecraft:pale_oak_shelf": (mi.PLANKS, 1),
            "minecraft:dried_ghast": (mi.WHITE_WOOL, 1),
            "minecraft:test_block": (mi.AIR, 1),
            "minecraft:test_instance_block": (mi.AIR, 1),
            "minecraft:polished_cinnabar": (180, 1),
            "minecraft:melon_block": (mi.MELON, 0),
            "minecraft:lit_pumpkin": (mi.JACK_O_LANTERN, 0),
            "minecraft:stone_slab2[variant=red_sandstone]": (mi.SANDSTONE_SLAB, 1),
            "minecraft:double_stone_slab2": (mi.SANDSTONE_DOUBLE_SLAB, 1),
            "minecraft:slime": (171, 1),
            "minecraft:web": (mi.AIR, 1),
            "minecraft:skull": (mi.AIR, 1),
            "minecraft:lit_redstone_torch": (53, 0),
            "minecraft:unlit_redstone_torch": (52, 0),
            "minecraft:redstone_torch[lit=true]": (53, 0),
            "minecraft:redstone_wall_torch[lit=true]": (53, 1),
            "minecraft:lit_redstone_wall_torch": (53, 1),
        }
        for state, expected in cases.items():
            self.assertEqual(mi.map_state_string(state), expected, state)
        # Un nombre realmente desconocido sigue siendo desconocido.
        self.assertEqual(mi.map_state_string("minecraft:bloque_inventado_xyz"), (-1, 2))
        # Las variantes 1.12 con propiedades siguen funcionando.
        self.assertEqual(mi.map_state_string("minecraft:wool[color=silver]"), (174, 0))
        self.assertEqual(mi.map_state_string("minecraft:stonebrick[variant=mossy]"), (mi.MOSSY_STONE_BRICK, 0))
        self.assertEqual(mi.map_state_string("minecraft:log[variant=spruce]"), (mi.LOG, 1))
        self.assertEqual(mi.map_state_string("minecraft:log[variant=oak]"), (mi.LOG, 0))
        self.assertEqual(mi.map_state_string("minecraft:planks[variant=oak]"), (mi.PLANKS, 0))
        self.assertEqual(mi.map_state_string("minecraft:planks[variant=dark_oak]"), (mi.PLANKS, 1))

    def test_ids_legacy_1_12_y_variantes(self):
        expected = {
            114: mi.NETHER_BRICK_STAIRS, 115: mi.NETHER_WART,
            116: mi.ENCHANTING_TABLE, 117: mi.BREWING_STAND,
            118: mi.CAULDRON, 119: mi.END_PORTAL,
            120: mi.END_PORTAL_FRAME, 121: mi.END_STONE,
            122: mi.DRAGON_EGG, 155: mi.SANDSTONE,
            157: mi.POWERED_RAIL, 158: mi.FURNACE,
        }
        for legacy_id, target in expected.items():
            self.assertEqual(mi.map_legacy(legacy_id, 0)[0], target, legacy_id)
        self.assertEqual(mi.map_legacy(159, 14), (180, 1))   # terracota roja
        self.assertEqual(mi.map_legacy(251, 4), (170, 1))    # hormigón amarillo
        self.assertEqual(mi.map_legacy(252, 11), (177, 1))   # hormigón en polvo azul
        self.assertEqual(mi.map_legacy(214, 0), (180, 1))    # nether wart block
        self.assertEqual(mi.map_legacy(219, 0), (20, 1))     # shulker blanco
        self.assertEqual(mi.map_legacy(234, 0), (181, 1))    # shulker negro
        self.assertEqual(mi.map_legacy(235, 0), (20, 1))     # glazed blanco
        self.assertEqual(mi.map_legacy(250, 0), (181, 1))    # glazed negro
        self.assertEqual(mi.map_legacy(198, 0), (mi.TORCH, 1))
        self.assertEqual(mi.map_legacy(201, 0), (mi.END_STONE, 1))
        self.assertEqual(mi.map_legacy(203, 0), (mi.STONE_BRICK_STAIRS, 1))
        self.assertEqual(mi.map_legacy(206, 0), (mi.END_STONE, 1))
        self.assertEqual(mi.map_legacy(255, 0), (mi.AIR, 1))
        # Losas: el bit 8 es mitad superior, no doble.
        self.assertEqual(mi.map_legacy(44, 1), (mi.SANDSTONE_SLAB, 0))
        self.assertEqual(mi.map_legacy(44, 8), (mi.STONE_SLAB, 0))
        self.assertEqual(mi.map_legacy(43, 3), (mi.COBBLE_DOUBLE_SLAB, 0))
        self.assertEqual(mi.map_legacy(126, 8), (mi.WOOD_SLAB, 0))
        # Variantes de stone bricks y monster egg.
        self.assertEqual(mi.map_legacy(98, 1), (mi.MOSSY_STONE_BRICK, 0))
        self.assertEqual(mi.map_legacy(98, 2), (mi.CRACKED_STONE_BRICK, 0))
        self.assertEqual(mi.map_legacy(97, 2), (mi.STONE_BRICK, 1))
        # Puertas clásicas: mitad superior y abierta.
        self.assertEqual(mi.map_legacy(64, 8), (61, 0))
        self.assertEqual(mi.map_legacy(64, 12), (63, 0))
        self.assertEqual(mi.map_legacy(197, 8), (61, 1))
        self.assertEqual(mi.map_legacy(176, 0), (mi.WHITE_WOOL, 1))
        self.assertEqual(mi.map_legacy(253, 0), (-1, 2))
        # Fixture .schematic con IDs de 1.8–1.12 (antes caían al fallback).
        blocks = bytes([114, 155, 251, 159, 198, 219])
        data = bytes([0, 0, 4, 14, 0, 0])
        root = {
            "Width": nbt_i16(3), "Height": nbt_i16(2), "Length": nbt_i16(1),
            "Blocks": nbt_bytearray(blocks), "Data": nbt_bytearray(data),
        }
        path = self.write("moderno_legacy.schematic", nbt_root(root))
        stats = mi.Stats()
        vol, _ = mi.parse_minecraft_file(path, stats, mi.STONE, True)
        self.assertEqual(vol.get(0, 0, 0), mi.NETHER_BRICK_STAIRS)
        self.assertEqual(vol.get(1, 0, 0), mi.SANDSTONE)
        self.assertEqual(vol.get(2, 0, 0), 170)
        self.assertEqual(vol.get(0, 1, 0), 180)
        self.assertEqual(vol.get(1, 1, 0), mi.TORCH)
        self.assertEqual(vol.get(2, 1, 0), mi.WHITE_WOOL)
        self.assertEqual(stats.totals()[2], 0)

    def test_stats_ponderadas_zlib_y_errores_corruptos(self):
        # Sponge v2 con zlib: 3 bloques de piedra + 1 de aire; Stats debe
        # contar bloques reales (3), no entradas de paleta (1).
        w, h, l = 2, 1, 2
        root = {
            "Version": nbt_i32(2), "Width": nbt_i16(w), "Height": nbt_i16(h),
            "Length": nbt_i16(l),
            "Palette": nbt_compound({"minecraft:stone": nbt_i32(1),
                                      "minecraft:air": nbt_i32(0)}),
            "BlockData": nbt_bytearray(bytes([1, 1, 1, 0])),
            "DataVersion": nbt_i32(3465),
        }
        raw = nbt_root(root)
        path = os.path.join(self.tmp.name, "zlib.schem")
        with open(path, "wb") as f:
            f.write(zlib.compress(raw))
        stats = mi.Stats()
        vol, desc = mi.parse_minecraft_file(path, stats, mi.STONE, True)
        self.assertIn("DataVersion 3465", desc)
        self.assertEqual(vol.non_air(), 3)
        self.assertEqual(stats.totals(), (3, 0, 0))
        # Paleta moderna con bloques no existentes: ninguno cae a fallback.
        modern_palette = {
            "minecraft:air": 0, "minecraft:deepslate_bricks": 1,
            "minecraft:white_concrete": 2, "minecraft:copper_bulb": 3,
            "minecraft:mangrove_stairs": 4, "minecraft:tuff_brick_wall": 5,
        }
        root3 = {
            "Version": nbt_i32(3), "Width": nbt_i16(5), "Height": nbt_i16(1),
            "Length": nbt_i16(1),
            "Blocks": nbt_compound({
                "Palette": nbt_compound({k: nbt_i32(v) for k, v in modern_palette.items()}),
                "Data": nbt_bytearray(bytes([1, 2, 3, 4, 5])),
            }),
        }
        p3 = self.write("moderno.schem", nbt_root(root3))
        st3 = mi.Stats()
        v3, _ = mi.parse_minecraft_file(p3, st3, mi.STONE, True)
        self.assertEqual(st3.totals()[2], 0)
        self.assertEqual(
            [v3.get(x, 0, 0) for x in range(5)],
            [mi.STONE_BRICK, mi.WHITE_WOOL, mi.GLOWSTONE, mi.WOOD_STAIRS, mi.FENCE],
        )
        # Un archivo truncado/corrupto da NBTError, no una traza interna.
        bad = os.path.join(self.tmp.name, "roto.schem")
        with open(bad, "wb") as f:
            f.write(b"\x1f\x8b\x08\x00no-es-gzip-valido")
        with self.assertRaises(mi.NBTError):
            mi.parse_minecraft_file(bad, mi.Stats(), mi.STONE, False)

    def test_litematica_bits_1_paleta_unica_y_moderna(self):
        # Paleta de 2 estados empaquetada con 1 bit (exportadores antiguos).
        palette_2 = [
            _compound_body({"Name": nbt_str("minecraft:stone")}),
            _compound_body({"Name": nbt_str("minecraft:deepslate_tiles")}),
        ]
        # 8×4×4 = 128 celdas: con 1 bit ocupa 2 longs; con 2 bits haría
        # falta 4 longs, así que la detección puede desambiguar el ancho.
        values = [i % 2 for i in range(128)]
        longs = pack_longs(values, 1)
        reg = {
            "Position": nbt_compound({"x": nbt_i32(0), "y": nbt_i32(0), "z": nbt_i32(0)}),
            "Size": nbt_compound({"x": nbt_i32(8), "y": nbt_i32(4), "z": nbt_i32(4)}),
            "BlockStatePalette": nbt_list(10, palette_2),
            "BlockStates": nbt_longarray(longs),
        }
        root = {
            "Version": nbt_i32(5),
            "Regions": nbt_compound({"R": nbt_compound(reg)}),
        }
        path = self.write("bits1.litematic", nbt_root(root))
        stats = mi.Stats()
        vol, _ = mi.parse_minecraft_file(path, stats, mi.STONE, True)
        self.assertEqual(vol.get(0, 0, 0), mi.STONE)
        self.assertEqual(vol.get(1, 0, 0), mi.STONE_BRICK)
        self.assertEqual(vol.get(0, 0, 1), mi.STONE)
        self.assertEqual(vol.get(1, 0, 1), mi.STONE_BRICK)
        self.assertEqual(vol.get(7, 3, 3), mi.STONE_BRICK)
        self.assertEqual(stats.totals()[2], 0)
        # Paleta única con BlockStates vacío (todo el volumen es ese bloque).
        palette_1 = [_compound_body({"Name": nbt_str("minecraft:oak_planks")})]
        reg1 = {
            "Position": nbt_compound({"x": nbt_i32(0), "y": nbt_i32(0), "z": nbt_i32(0)}),
            "Size": nbt_compound({"x": nbt_i32(2), "y": nbt_i32(1), "z": nbt_i32(1)}),
            "BlockStatePalette": nbt_list(10, palette_1),
            "BlockStates": nbt_longarray([]),
        }
        path1 = self.write("unica.litematic", nbt_root({
            "Version": nbt_i32(5),
            "Regions": nbt_compound({"R": nbt_compound(reg1)}),
        }))
        v1, _ = mi.parse_minecraft_file(path1, mi.Stats(), mi.STONE, True)
        self.assertEqual([v1.get(0, 0, 0), v1.get(1, 0, 0)], [mi.PLANKS, mi.PLANKS])

    def test_mcstructure_bedrock_little_endian(self):
        palette = [
            {"name": "minecraft:air", "states": {}},
            {"name": "minecraft:deepslate_bricks", "states": {}},
            {"name": "minecraft:wool", "states": {"color": "red"}},
            {"name": "minecraft:oak_stairs", "states": {}},
        ]
        primary = [1, 2, 3, 0, 1, 2, 3, -1]
        secondary = [-1] * 8
        structure = {
            "block_indices": nbt_list_le(9, [
                nbt_list_le(3, [struct.pack("<i", v) for v in primary])[1],
                nbt_list_le(3, [struct.pack("<i", v) for v in secondary])[1],
            ]),
            "palette": nbt_compound_le({
                "default": nbt_compound_le({
                    "block_palette": nbt_list_le(10, [
                        _compound_body_le({
                            "name": nbt_str_le(e["name"]),
                            "states": nbt_compound_le({
                                k: nbt_str_le(v) for k, v in e["states"].items()
                            }),
                        }) for e in palette
                    ]),
                }),
            }),
        }
        root = {
            "format_version": nbt_i32_le(1),
            "size": nbt_list_le(3, [struct.pack("<i", 2)] * 3),
            "structure": nbt_compound_le(structure),
        }
        path = os.path.join(self.tmp.name, "casa.mcstructure")
        with open(path, "wb") as f:
            f.write(nbt_root_le(root))
        stats = mi.Stats()
        vol, desc = mi.parse_minecraft_file(path, stats, mi.STONE, True)
        self.assertIn("Bedrock", desc)
        self.assertIn("v1", desc)
        self.assertEqual((vol.sx, vol.sy, vol.sz), (2, 2, 2))
        # Orden Bedrock ZYX: index = x*(sy*sz) + y*sz + z.
        self.assertEqual(vol.get(0, 0, 0), mi.STONE_BRICK)
        self.assertEqual(vol.get(0, 0, 1), 180)
        self.assertEqual(vol.get(0, 1, 0), mi.WOOD_STAIRS)
        self.assertEqual(vol.get(0, 1, 1), mi.AIR)
        self.assertEqual(vol.get(1, 0, 0), mi.STONE_BRICK)
        self.assertEqual(vol.get(1, 0, 1), 180)
        self.assertEqual(vol.get(1, 1, 0), mi.WOOD_STAIRS)
        self.assertEqual(vol.get(1, 1, 1), mi.AIR)  # índice -1 = void
        self.assertEqual(stats.totals()[2], 0)

    def test_sponge_v3_envuelto_en_schematic(self):
        # WorldEdit 7.4+ / Sponge v3 puede envolver todo en "Schematic".
        schem = {
            "Version": nbt_i32(3), "DataVersion": nbt_i32(3955),
            "Width": nbt_i16(3), "Height": nbt_i16(1), "Length": nbt_i16(1),
            "Blocks": nbt_compound({
                "Palette": nbt_compound({
                    "minecraft:air": nbt_i32(0),
                    "minecraft:oak_planks": nbt_i32(1),
                    "minecraft:sign[rotation=4]": nbt_i32(2),
                }),
                "Data": nbt_bytearray(bytes([1, 2, 0])),
            }),
        }
        path = self.write("v3_envuelto.schem", nbt_root({
            "Schematic": nbt_compound(schem),
        }))
        stats = mi.Stats()
        vol, desc = mi.parse_minecraft_file(path, stats, mi.STONE, True)
        self.assertIn("v3", desc)
        self.assertEqual((vol.sx, vol.sy, vol.sz), (3, 1, 1))
        self.assertEqual([vol.get(x, 0, 0) for x in range(3)],
                         [mi.PLANKS, mi.PLANKS, mi.AIR])
        self.assertEqual(stats.totals()[2], 0)

    def test_vanilla_palettes_multiples(self):
        # Naufragios y otras estructuras usan "palettes" (lista de paletas);
        # se elige la primera y se indexa con el state de cada bloque.
        pal_a = nbt_list(10, [
            _compound_body({"Name": nbt_str("minecraft:spruce_planks")}),
            _compound_body({"Name": nbt_str("minecraft:oak_planks")}),
            _compound_body({"Name": nbt_str("minecraft:air")}),
        ])
        pal_b = nbt_list(10, [
            _compound_body({"Name": nbt_str("minecraft:cobblestone")}),
            _compound_body({"Name": nbt_str("minecraft:stone")}),
            _compound_body({"Name": nbt_str("minecraft:air")}),
        ])
        root = {
            "DataVersion": nbt_i32(1976),
            "size": nbt_list(3, [struct.pack(">i", 3), struct.pack(">i", 1), struct.pack(">i", 1)]),
            "palettes": nbt_list(9, [pal_a[1], pal_b[1]]),
            "blocks": nbt_list(10, [
                _compound_body({"pos": nbt_intarray([0, 0, 0]), "state": nbt_i32(0)}),
                _compound_body({"pos": nbt_intarray([1, 0, 0]), "state": nbt_i32(1)}),
                _compound_body({"pos": nbt_intarray([2, 0, 0]), "state": nbt_i32(2)}),
            ]),
        }
        path = self.write("palettes.nbt", nbt_root(root))
        vol, desc = mi.parse_minecraft_file(path, mi.Stats(), mi.STONE, True)
        self.assertIn("DataVersion 1976", desc)
        self.assertEqual([vol.get(x, 0, 0) for x in range(3)],
                         [mi.PLANKS, mi.PLANKS, mi.AIR])

    def test_nbt_mutf8_emojis_y_nul(self):
        # Java NBT escribe cadenas en Modified UTF-8: los emojis van como
        # pares surrogados CESU-8 y NUL como C0 80. No debe fallar el lector.
        emoji = "🤭".encode("utf-16-be")
        # Codificar el par surrogado como dos secuencias UTF-8 de 3 bytes.
        units = struct.unpack(">HH", emoji)
        raw = bytearray()
        for u in units:
            raw += bytes([
                0xE0 | (u >> 12),
                0x80 | ((u >> 6) & 0x3F),
                0x80 | (u & 0x3F),
            ])
        raw += b"\xc0\x80"  # NUL en Modified UTF-8
        root = {
            "Version": nbt_i32(5),
            "Metadata": nbt_compound({
                "Name": (8, struct.pack(">H", len(raw)) + bytes(raw)),
            }),
            "Regions": nbt_compound({"R": nbt_compound({
                "Position": nbt_compound({"x": nbt_i32(0), "y": nbt_i32(0), "z": nbt_i32(0)}),
                "Size": nbt_compound({"x": nbt_i32(1), "y": nbt_i32(1), "z": nbt_i32(1)}),
                "BlockStatePalette": nbt_list(10, [
                    _compound_body({"Name": nbt_str("minecraft:stone")}),
                ]),
                "BlockStates": nbt_longarray([]),
            })}),
        }
        path = self.write("mutf8.litematic", nbt_root(root))
        parsed = mi.read_nbt_file(path)
        self.assertEqual(parsed["Metadata"]["Name"], "🤭\x00")
        vol, _ = mi.parse_minecraft_file(path, mi.Stats(), mi.STONE, True)
        self.assertEqual(vol.get(0, 0, 0), mi.STONE)

    def test_mcstructure_v2_intarrays(self):
        # Formato v2 de Bedrock: block_indices como IntArray (sin segunda capa).
        structure = {
            "block_indices": nbt_list_le(11, [
                nbt_intarray_le([0, 1, 1, 0])[1],
            ]),
            "palette": nbt_compound_le({
                "default": nbt_compound_le({
                    "block_palette": nbt_list_le(10, [
                        _compound_body_le({"name": nbt_str_le("minecraft:stone")}),
                        _compound_body_le({"name": nbt_str_le("minecraft:oak_planks")}),
                    ]),
                }),
            }),
        }
        root = {
            "format_version": nbt_i32_le(2),
            "size": nbt_list_le(3, [struct.pack("<i", 2), struct.pack("<i", 1), struct.pack("<i", 2)]),
            "structure": nbt_compound_le(structure),
        }
        path = os.path.join(self.tmp.name, "v2.mcstructure")
        with open(path, "wb") as f:
            f.write(nbt_root_le(root))
        vol, desc = mi.parse_minecraft_file(path, mi.Stats(), mi.STONE, True)
        self.assertIn("v2", desc)
        self.assertEqual([vol.get(x, 0, z) for z in range(2) for x in range(2)],
                         [mi.STONE, mi.PLANKS, mi.PLANKS, mi.STONE])

    def test_strict_falla_con_desconocido(self):
        root = {
            "Version": nbt_i32(2), "Width": nbt_i16(1), "Height": nbt_i16(1),
            "Length": nbt_i16(1),
            "Palette": nbt_compound({"minecraft:bloque_inventado_xyz": nbt_i32(0)}),
            "BlockData": nbt_bytearray(bytes([0])),
        }
        path = self.write("malo.schem", nbt_root(root))
        with self.assertRaises(mi.NBTError):
            mi.parse_minecraft_file(path, mi.Stats(), mi.STONE, True)
        st = mi.Stats()
        vol, _ = mi.parse_minecraft_file(path, st, mi.DIRT, False)
        self.assertEqual(vol.get(0, 0, 0), mi.DIRT)
        self.assertEqual(st.totals()[2], 1)


if __name__ == "__main__":
    unittest.main(verbosity=2)
