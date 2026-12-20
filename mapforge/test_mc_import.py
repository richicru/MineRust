#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Tests del importador de Minecraft de MapForge (solo stdlib)."""

import gzip
import os
import struct
import sys
import tempfile
import unittest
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
