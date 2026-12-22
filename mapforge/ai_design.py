#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""MapForge AI Design — texto e imágenes -> diseño 3D real -> construcción MineRust.

Pipeline (solo biblioteca estándar de Python + binario MapForge):
  1. Un proveedor de IA (Ollama local, endpoint OpenAI-compatible opcional o
     el planificador heurístico offline) convierte el texto y/o la imagen en
     un plano arquitectónico JSON (tipo, proporciones, paleta y rasgos).
  2. MapForge genera un volumen 3D real, .mcstruct, .mcworld, malla .obj/.mtl
     para Blender/visores 3D y un render isométrico sombreado .png.
  3. Opcionalmente instala la estructura en `estructuras/` del servidor en
     vivo y muestra el comando `place`/`/place` que la adapta al terreno
     (cimientos, desmonte y limpieza) mediante el servidor MineRust.

Sin claves API ni red: usa Ollama local si está disponible; si no, el
generador heurístico offline integrado (y para imágenes sin texto el
relieve 3D de MapForge). Proveedores opcionales: variables de entorno
MINERUST_AI_PROVIDER=ollama|openai|offline, MINERUST_AI_MODEL,
MINERUST_AI_BASE_URL, MINERUST_AI_API_KEY, MINERUST_OLLAMA_URL/OLLAMA_HOST.

Ejemplos:
  python3 mapforge/ai_design.py --text "castillo medieval con torres y banderas" \\
      --out castillo.mcworld --structure castillo.mcstruct --obj castillo.obj \\
      --preview castillo.png
  python3 mapforge/ai_design.py --image foto.png --text "faro rojo y blanco" \\
      --structure faro.mcstruct --preview faro.png --server-dir estructuras
  python3 mapforge/ai_design.py --image dibujo.png --structure relieve.mcstruct
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import mimetypes
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import unicodedata
import urllib.error
import urllib.request
from pathlib import Path


class DesignError(RuntimeError):
    """Error controlado del pipeline (se muestra sin traza)."""


class HttpError(DesignError):
    def __init__(self, msg: str, status: int | None = None, body: str = ""):
        super().__init__(msg)
        self.status = status
        self.body = body


# ---------------------------------------------------------------------------
# Catálogo de bloques de MineRust (sincronizado con mapforge/src/blocks.rs)
# ---------------------------------------------------------------------------
BLOCKS = [
    (0, 'Air'), (1, 'Stone'), (2, 'Grass Block'), (3, 'Dirt'),
    (4, 'Cobblestone'), (5, 'Oak Planks'), (6, 'Oak Log'), (7, 'Oak Leaves'),
    (8, 'Sand'), (9, 'Gravel'), (10, 'Glass'), (11, 'Bedrock'),
    (16, 'Torch'), (17, 'Chest'), (18, 'Furnace'), (20, 'Wool'),
    (12, 'Coal Ore'), (13, 'Iron Ore'), (14, 'Diamond Ore'), (15, 'Crafting Table'),
    (19, 'Bed'), (21, 'Water'), (29, 'Lava'), (33, 'Obsidian'),
    (34, 'Redstone Ore'), (35, 'Glowing Redstone Ore'), (52, 'Redstone Torch'), (54, 'Lever'),
    (56, 'Stone Button'), (58, 'Oak Pressure Plate'), (59, 'Stone Pressure Plate'), (60, 'Oak Door'),
    (96, 'Gold Ore'), (97, 'Rail'), (98, 'Powered Rail'), (99, 'Detector Rail'),
    (100, 'Fire'), (101, 'Nether Portal'), (102, 'Netherrack'), (103, 'Soul Sand'),
    (104, 'Glowstone'), (105, 'Nether Brick'), (106, 'Nether Brick Fence'), (107, 'Nether Wart'),
    (108, 'Monster Spawner'), (109, 'Stone Brick'), (110, 'End Stone'), (111, 'End Portal Frame'),
    (112, 'End Portal'), (114, 'Dragon Egg'), (115, 'Sugar Cane'), (116, 'Bookshelf'),
    (117, 'Enchantment Table'), (118, 'Lapis Ore'), (119, 'Lapis Block'), (120, 'Brewing Stand'),
    (121, 'Brown Mushroom'), (122, 'Red Mushroom'), (123, 'Melon'), (124, 'Brown Mushroom Cap'),
    (125, 'Red Mushroom Cap'), (126, 'Mushroom Stalk'), (127, 'Melon Stem'), (128, 'Wood Stairs'),
    (129, 'Cobblestone Stairs'), (130, 'Stone Brick Stairs'), (131, 'Nether Brick Stairs'), (132, 'Stone Slab'),
    (133, 'Wood Slab'), (134, 'Cobblestone Slab'), (135, 'Stone Brick Slab'), (136, 'Stone Double Slab'),
    (137, 'Wood Double Slab'), (138, 'Cobblestone Double Slab'), (139, 'Stone Brick Double Slab'), (140, 'Snow Layer'),
    (141, 'Snow Block'), (142, 'Jukebox'), (143, 'Tall Grass'), (144, 'Farmland'),
    (145, 'Wet Farmland'), (154, 'Cake'), (155, 'Pumpkin'), (156, 'Jack-O-Lantern'),
    (157, 'Pumpkin Stem'), (158, 'Rose'), (159, 'Dandelion'), (160, 'Fence'),
    (161, 'Iron Bars'), (162, 'Glass Pane'), (163, 'Ladder'), (164, 'Trapdoor'),
    (165, 'Fence Gate'), (166, 'Cactus'), (167, 'Orange Wool'), (168, 'Magenta Wool'),
    (169, 'Light Blue Wool'), (170, 'Yellow Wool'), (171, 'Lime Wool'), (172, 'Pink Wool'),
    (173, 'Gray Wool'), (174, 'Light Gray Wool'), (175, 'Cyan Wool'), (176, 'Purple Wool'),
    (177, 'Blue Wool'), (178, 'Brown Wool'), (179, 'Green Wool'), (180, 'Red Wool'),
    (181, 'Black Wool'), (182, 'Sandstone'), (183, 'Sandstone Slab'), (184, 'Sandstone Double Slab'),
    (185, 'Clay'), (186, 'Bricks'), (187, 'Brick Stairs'), (188, 'Brick Slab'),
    (189, 'Brick Double Slab'), (190, 'Ice'), (191, 'Mycelium'), (192, 'Sponge'),
    (193, 'Mossy Stone Brick'), (194, 'Cracked Stone Brick'), (195, 'TNT'), (196, 'Cauldron'),
]
NAME_BY_ID = {i: n for i, n in BLOCKS}
ID_BY_NAME = {n: i for i, n in BLOCKS}
ALLOWED_PALETTE = {i for i, _ in BLOCKS if i not in (0, 21, 29, 100, 101, 111, 112)}
SAFE_IMAGE_BLOCKS = {
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 20, 33, 104, 109, 140, 141, 142,
    158, 159, 160, 161, 162, 166, 167, 168, 169, 170, 171, 172, 173,
    174, 175, 176, 177, 178, 179, 180, 181, 182, 185, 186, 190, 191,
    192, 193, 194, 195, 196,
}

# Nombres y sinónimos en español/inglés aceptados para la paleta.
BLOCK_ALIASES = {
    'piedra': 1, 'stone': 1, 'grass': 2, 'grassblock': 2, 'hierba': 2, 'cesped': 2,
    'dirt': 3, 'tierra': 3, 'cobblestone': 4, 'adoquin': 4, 'adoquines': 4,
    'oakplanks': 5, 'planks': 5, 'tablones': 5, 'madera': 5, 'wood': 5,
    'oaklog': 6, 'log': 6, 'tronco': 6, 'oakleaves': 7, 'leaves': 7,
    'hojas': 7, 'follaje': 7, 'sand': 8, 'arena': 8, 'gravel': 9, 'grava': 9,
    'glass': 10, 'vidrio': 10, 'cristal': 10, 'bedrock': 11, 'torch': 16,
    'antorcha': 16, 'wool': 20, 'lana': 20, 'whitewool': 20, 'lanablanca': 20,
    'blanco': 20, 'white': 20, 'obsidian': 33, 'obsidiana': 33,
    'glowstone': 104, 'piedraluminosa': 104, 'stonebrick': 109,
    'stonebricks': 109, 'ladrillobasedepiedra': 109, 'ladrillodepiedra': 109,
    'ladrillopiedra': 109, 'snowblock': 141, 'nieve': 141, 'snow': 141,
    'fence': 160, 'valla': 160, 'ironbars': 161, 'barrotes': 161,
    'glasspane': 162, 'panedevidrio': 162, 'orangewool': 167, 'lananaranja': 167,
    'magentawool': 168, 'lightbluewool': 169, 'yellowwool': 170,
    'lanamarilla': 170, 'amarillo': 170, 'gold': 170, 'dorado': 170, 'oro': 170,
    'limewool': 171, 'pinkwool': 172, 'lanarosa': 172, 'rosa': 172,
    'graywool': 173, 'lanagris': 173, 'gris': 173, 'gray': 173, 'grey': 173,
    'lightgraywool': 174, 'lanagrisclaro': 174, 'grisclaro': 174,
    'cyanwool': 175, 'lanacian': 175, 'cian': 175, 'cyan': 175,
    'purplewool': 176, 'lanamorada': 176, 'morado': 176, 'purple': 176,
    'bluewool': 177, 'lanaazul': 177, 'azul': 177, 'blue': 177,
    'brownwool': 178, 'lanamarron': 178, 'marron': 178, 'brown': 178,
    'greenwool': 179, 'lanaverde': 179, 'verde': 179, 'green': 179,
    'redwool': 180, 'lanaroja': 180, 'rojo': 180, 'red': 180,
    'blackwool': 181, 'lananegra': 181, 'negro': 181, 'black': 181,
    'sandstone': 182, 'arenisca': 182, 'clay': 185, 'arcilla': 185,
    'bricks': 186, 'brick': 186, 'ladrillo': 186, 'ladrillos': 186,
    'teja': 186, 'roof_tiles': 186, 'ice': 190, 'hielo': 190,
    'mossystonebrick': 193, 'mossystonebricks': 193, 'musgo': 193,
    'crackedstonebrick': 194, 'crackedstonebricks': 194, 'agrietado': 194,
    'lapisblock': 119, 'lapislazuli': 119, 'bookshelf': 116, 'estanteria': 116,
    'andesite': 1, 'diorite': 1, 'granite': 1, 'deepslate': 194,
    'cobbleddeepslate': 4, 'blackstone': 181, 'basalt': 173,
    'quartz': 182, 'quartzblock': 182, 'prismarine': 175, 'terracotta': 185,
    'hardenedclay': 185, 'whiteconcrete': 20, 'redconcrete': 180,
    'blueconcrete': 177, 'yellowconcrete': 170, 'blackconcrete': 181,
    'grayconcrete': 173, 'lightgrayconcrete': 174, 'greenconcrete': 179,
    'orangeconcrete': 167, 'brownconcrete': 178, 'spruceplanks': 5,
    'darkoakplanks': 5, 'birchplanks': 5, 'sprucelog': 6, 'darkoaklog': 6,
    'darkoakleaves': 7, 'spruceleaves': 7, 'grasspath': 2, 'podzol': 3,
    'mossy_cobblestone': 4, 'mossycobblestone': 4, 'copperblock': 167,
}
for _id, _name in BLOCKS:
    _key = re.sub(r'[^a-z0-9]', '', _name.lower())
    BLOCK_ALIASES.setdefault(_key, _id)


def fold_text(s: str) -> str:
    """Minúsculas sin acentos (para comparar texto español/inglés)."""
    s = str(s).lower()
    s = unicodedata.normalize('NFKD', s)
    return ''.join(c for c in s if not unicodedata.combining(c))


def norm_key(s: str) -> str:
    return re.sub(r'[^a-z0-9]', '', fold_text(s))


def slugify(s: str, fallback: str = 'diseno_ia') -> str:
    t = re.sub(r'[^a-z0-9]+', '_', fold_text(s)).strip('_')
    return (t[:44] or fallback)


def resolve_block(value) -> int | None:
    if isinstance(value, bool) or value is None:
        return None
    if isinstance(value, (int, float)):
        i = int(round(float(value)))
        return i if i in ALLOWED_PALETTE else None
    s = str(value).strip()
    if not s:
        return None
    if s.lstrip('-').isdigit():
        i = int(s)
        return i if i in ALLOWED_PALETTE else None
    low = s.lower()
    if low.startswith('minecraft:'):
        s = s.split(':', 1)[1]
    key = norm_key(s)
    if key in BLOCK_ALIASES:
        return BLOCK_ALIASES[key]
    if key in ID_BY_NAME:
        return ID_BY_NAME[key]
    # "Stone Bricks" / "stone_brick" singular/plural
    if key.endswith('s') and key[:-1] in BLOCK_ALIASES:
        return BLOCK_ALIASES[key[:-1]]
    if key + 's' in BLOCK_ALIASES:
        return BLOCK_ALIASES[key + 's']
    for k, v in BLOCK_ALIASES.items():
        if len(k) >= 4 and k in key:
            return v
    return None


# ---------------------------------------------------------------------------
# Planes: tipos, dimensiones por defecto y paletas por defecto
# ---------------------------------------------------------------------------
DEFAULT_DIMS = {
    'castle': (64, 64, 48), 'tower': (18, 18, 56), 'lighthouse': (18, 18, 48),
    'house': (28, 22, 20), 'church': (28, 48, 52), 'palace': (72, 48, 46),
    'temple': (48, 36, 30), 'pyramid': (64, 64, 42), 'windmill': (24, 24, 46),
    'bridge': (80, 14, 26), 'ship': (24, 68, 42), 'tree': (32, 32, 40),
    'statue': (24, 24, 44), 'robot': (24, 18, 44), 'arena': (112, 84, 40),
    'skyscraper': (32, 32, 96), 'spaceship': (28, 28, 56),
    'fountain': (24, 24, 16), 'wall': (64, 12, 22), 'greenhouse': (40, 28, 20),
    'observatory': (36, 36, 34), 'factory': (64, 40, 34), 'barn': (32, 24, 24),
    'civic': (56, 36, 32),
}
KINDS = list(DEFAULT_DIMS.keys())
KIND_TITLES = {
    'castle': 'Castillo', 'tower': 'Torre', 'lighthouse': 'Faro', 'house': 'Casa',
    'church': 'Iglesia', 'palace': 'Palacio', 'temple': 'Templo', 'pyramid': 'Pirámide',
    'windmill': 'Molino', 'bridge': 'Puente', 'ship': 'Barco', 'tree': 'Árbol',
    'statue': 'Estatua', 'robot': 'Robot', 'arena': 'Arena', 'skyscraper': 'Rascacielos',
    'spaceship': 'Nave espacial', 'fountain': 'Fuente', 'wall': 'Muralla',
    'greenhouse': 'Invernadero', 'observatory': 'Observatorio', 'factory': 'Fábrica',
    'barn': 'Granero', 'civic': 'Edificio cívico',
}
KIND_ALIASES = {
    'castle': ['castle', 'fort', 'fortress', 'fortaleza', 'castillo', 'alcazar', 'citadel', 'ciudadela'],
    'tower': ['tower', 'torre', 'watchtower', 'torre_vigia', 'atalaya', 'bell_tower', 'campanario', 'torre_magica'],
    'lighthouse': ['lighthouse', 'faro'],
    'house': ['house', 'casa', 'cabin', 'cabana', 'cottage', 'villa', 'chalet', 'hogar', 'building', 'edificio', 'casa_rural'],
    'church': ['church', 'iglesia', 'cathedral', 'catedral', 'chapel', 'capilla', 'basilica', 'abadia', 'abtei'],
    'palace': ['palace', 'palacio', 'mansion', 'mansion_victoriana'],
    'temple': ['temple', 'templo', 'santuario', 'shrine'],
    'pyramid': ['pyramid', 'piramide', 'zigurat', 'ziggurat'],
    'windmill': ['windmill', 'molino', 'molino_de_viento'],
    'bridge': ['bridge', 'puente', 'viaducto', 'viaduct'],
    'ship': ['ship', 'barco', 'galeon', 'galleon', 'boat', 'velero', 'embarcacion', 'pirate_ship', 'barco_pirata'],
    'tree': ['tree', 'arbol', 'arbol_gigante', 'giant_tree', 'roble'],
    'statue': ['statue', 'estatua', 'monument', 'monumento', 'obelisk', 'obelisco', 'escultura'],
    'robot': ['robot', 'mecha', 'androide', 'android', 'golem', 'automa'],
    'arena': ['arena', 'colosseum', 'coliseo', 'anfiteatro', 'amphitheater', 'estadio', 'stadium'],
    'skyscraper': ['skyscraper', 'rascacielos', 'torre_moderna', 'office', 'oficina', 'hotel'],
    'spaceship': ['spaceship', 'spacecraft', 'nave', 'nave_espacial', 'rocket', 'cohete', 'lanzadera', 'satellite', 'satelite'],
    'fountain': ['fountain', 'fuente', 'fuente_publica'],
    'wall': ['wall', 'muralla', 'city_wall', 'defensive_wall', 'muro'],
    'greenhouse': ['greenhouse', 'invernadero', 'jardin_botanico', 'conservatory'],
    'observatory': ['observatory', 'observatorio', 'planetario'],
    'factory': ['factory', 'fabrica', 'planta', 'industrial', 'factory_plant'],
    'barn': ['barn', 'granero', 'granja', 'establo', 'silo'],
    'civic': ['civic', 'school', 'escuela', 'museum', 'museo', 'library', 'biblioteca', 'ayuntamiento', 'city_hall', 'university', 'universidad', 'town_hall', 'teatro', 'theater', 'capitol', 'capitolio'],
}
KIND_BY_ALIAS = {}
for _k, _aliases in KIND_ALIASES.items():
    for _a in _aliases:
        KIND_BY_ALIAS[_a] = _k


def canonical_kind(raw: str) -> str | None:
    if not raw:
        return None
    key = re.sub(r'[\s-]+', '_', fold_text(raw).strip()).strip('_')
    if key in KIND_BY_ALIAS:
        return KIND_BY_ALIAS[key]
    nk = norm_key(key)
    for k, aliases in KIND_ALIASES.items():
        if nk == norm_key(k):
            return k
        for a in aliases:
            if nk == norm_key(a):
                return k
    return None


def palette(wall, wall2, roof, accent, trim, floor, glass=10, light=104, wood=5, base=4):
    return {
        'wall': wall, 'wall2': wall2, 'roof': roof, 'accent': accent, 'trim': trim,
        'floor': floor, 'glass': glass, 'light': light, 'wood': wood, 'base': base,
    }


BASE_PALETTES = {
    'castle': palette(109, 193, 186, 180, 1, 4),
    'tower': palette(109, 194, 186, 180, 1, 4),
    'lighthouse': palette(20, 174, 186, 180, 181, 4),
    'house': palette(5, 6, 186, 178, 6, 5),
    'church': palette(109, 194, 186, 170, 182, 182, wood=6),
    'palace': palette(182, 109, 186, 170, 109, 182),
    'temple': palette(182, 1, 182, 170, 109, 182),
    'pyramid': palette(182, 8, 182, 170, 194, 182, base=8),
    'windmill': palette(20, 6, 186, 20, 6, 5),
    'bridge': palette(109, 4, 5, 180, 109, 5),
    'ship': palette(5, 6, 20, 180, 6, 5),
    'tree': palette(7, 179, 7, 158, 6, 3, wood=6, base=3),
    'statue': palette(109, 194, 182, 170, 1, 109, wood=6),
    'robot': palette(174, 173, 173, 177, 181, 1, wood=6),
    'arena': palette(182, 109, 186, 180, 1, 8, wood=6),
    'skyscraper': palette(174, 109, 173, 177, 1, 1, wood=6),
    'spaceship': palette(20, 174, 180, 170, 181, 1, wood=6),
    'fountain': palette(109, 182, 182, 175, 1, 4, wood=6),
    'wall': palette(109, 193, 186, 180, 1, 4),
    'greenhouse': palette(10, 10, 10, 158, 6, 3, base=186),
    'observatory': palette(20, 109, 174, 177, 109, 1, wood=6),
    'factory': palette(186, 194, 173, 181, 1, 4),
    'barn': palette(180, 186, 173, 20, 6, 5),
    'civic': palette(109, 182, 186, 170, 1, 182),
}


def default_palette(kind: str, style: str = '') -> dict:
    """Debe coincidir con `default_palette` de mapforge/src/design.rs."""
    p = dict(BASE_PALETTES.get(kind, BASE_PALETTES['house']))
    st = fold_text(style)
    modern = any(k in st for k in ('modern', 'futur', 'contempor', 'minimal'))
    if modern and kind in ('house', 'palace', 'civic', 'tower', 'factory'):
        p.update(wall=174, wall2=109, roof=173, accent=177, trim=1, floor=1, wood=6, base=4)
    if any(k in st for k in ('japon', 'japan', 'oriental', 'pagoda')) and kind in ('house', 'tower', 'castle', 'temple'):
        p.update(wall=(5 if kind == 'house' else 182), wall2=6, roof=33, trim=6, wood=5)
    if any(k in st for k in ('egip', 'egypt', 'faraon', 'pharaoh')) and kind in ('temple', 'pyramid', 'statue', 'civic'):
        p.update(wall=182, wall2=8, roof=182, accent=170, trim=182, floor=182, base=8)
    if any(k in st for k in ('gotic', 'gothic')) and kind in ('church', 'palace', 'tower', 'civic'):
        if kind == 'church':
            p['wall'] = 109
        p.update(wall2=194, roof=109, trim=182)
    if any(k in st for k in ('ruin', 'abandon', 'antigu', 'old', 'ancient')) and kind not in ('greenhouse', 'spaceship', 'lighthouse'):
        if p['wall'] in (109, 182, 186, 1, 4):
            p['wall2'] = 193
        if p['floor'] == 5:
            p['floor'] = 4
    if any(k in st for k in ('hielo', 'ice', 'gelid', 'invernal', 'winter')) and kind in ('house', 'tower', 'castle', 'palace', 'civic'):
        p.update(wall=141, wall2=190, roof=177, accent=180, trim=141, floor=190, base=141)
    return p


# ---------------------------------------------------------------------------
# Utilidades de red / MapForge
# ---------------------------------------------------------------------------
def http_json(url: str, payload=None, timeout: float = 120.0, headers: dict | None = None) -> dict:
    hdrs = {'Accept': 'application/json'}
    if headers:
        hdrs.update(headers)
    data = None
    method = 'GET'
    if payload is not None:
        data = json.dumps(payload).encode('utf-8')
        hdrs['Content-Type'] = 'application/json'
        method = 'POST'
    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    try:
        with urllib.request.urlopen(req, timeout=max(0.5, float(timeout))) as r:
            raw = r.read().decode('utf-8', errors='replace')
    except urllib.error.HTTPError as e:
        try:
            body = e.read().decode('utf-8', errors='replace')
        except Exception:
            body = ''
        raise HttpError(f"HTTP {e.code} en {url}: {body[:300]}", e.code, body) from e
    except urllib.error.URLError as e:
        raise HttpError(f"no se pudo conectar a {url}: {e.reason}") from e
    except TimeoutError as e:
        raise HttpError(f"tiempo de espera agotado en {url}") from e
    try:
        return json.loads(raw)
    except json.JSONDecodeError as e:
        raise HttpError(f"respuesta JSON inválida de {url}: {raw[:200]}") from e


def find_mapforge_binary() -> str | None:
    env = os.environ.get('MAPFORGE_BIN')
    if env and Path(env).is_file():
        return env
    here = Path(__file__).resolve().parent
    root = here.parent
    candidates = [
        here / 'target' / 'release' / 'mapforge',
        here / 'target' / 'debug' / 'mapforge',
        root / 'target' / 'release' / 'mapforge',
        root / 'target' / 'debug' / 'mapforge',
    ]
    for c in candidates:
        if c.is_file() and os.access(c, os.X_OK):
            return str(c)
    return shutil.which('mapforge')


def run_mapforge(binp: str, args: list[str], *, echo: bool = True) -> subprocess.CompletedProcess:
    proc = subprocess.run([binp] + args, text=True, capture_output=True)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout or '').strip()
        raise DesignError(f"MapForge falló ({' '.join(args)}): {detail}")
    if echo and proc.stdout.strip():
        print(proc.stdout.strip())
    return proc


def mapforge_image_info(binp: str | None, path: str) -> dict | None:
    if not binp:
        return None
    try:
        p = subprocess.run([binp, 'image-info', str(path)], text=True, capture_output=True, timeout=30)
        if p.returncode != 0:
            return None
        for line in reversed(p.stdout.strip().splitlines()):
            try:
                obj = json.loads(line)
                if isinstance(obj, dict):
                    return obj
            except json.JSONDecodeError:
                continue
    except Exception:
        return None
    return None


def read_mcstruct_dims(path: str | Path) -> tuple[int, int, int]:
    raw = Path(path).read_bytes()[:18]
    if len(raw) < 18 or raw[:4] != b'MCFS':
        raise DesignError(f"'{path}' no es un .mcstruct válido")
    return struct.unpack_from('<III', raw, 6)


def write_text_atomic(path: str | Path, text: str) -> None:
    p = Path(path)
    if p.parent and str(p.parent) not in ('', '.'):
        p.parent.mkdir(parents=True, exist_ok=True)
    tmp = p.with_name(p.name + '.tmp')
    tmp.write_text(text, encoding='utf-8')
    os.replace(tmp, p)


# ---------------------------------------------------------------------------
# Proveedores de IA
# ---------------------------------------------------------------------------
SYSTEM_PROMPT = """Eres un estudio de arquitectura y diseño 3D voxel. A partir del texto y/o la imagen del usuario diseñas una construcción u objeto 3D real y volumétrico (no una fachada plana) para MineRust, un clon voxel de Minecraft 1.0. Devuelve SOLO un objeto JSON válido, sin markdown ni explicaciones, con este esquema exacto:
{
  "name": "nombre breve en español (máx. 40 caracteres)",
  "kind": "uno de: castle, tower, lighthouse, house, church, palace, temple, pyramid, windmill, bridge, ship, tree, statue, robot, arena, skyscraper, spaceship, fountain, wall, greenhouse, observatory, factory, barn, civic",
  "style": "estilo arquitectónico en una o dos palabras (medieval, moderno, gótico, japonés, egipcio, clásico, industrial, pirata, invernal, ruinas...)",
  "width": entero 10..110 (ancho, eje X),
  "depth": entero 10..110 (fondo, eje Z),
  "height": entero 14..251 (altura total),
  "palette": {
    "wall": "bloque principal", "wall2": "bloque secundario", "roof": "tejado/cubierta",
    "accent": "acento (banderas, dorados, detalles)", "trim": "molduras/marcos",
    "floor": "suelo", "glass": "ventanas (normalmente Glass)", "light": "luz (normalmente Glowstone)",
    "wood": "madera (normalmente Oak Planks)", "base": "zócalo/cimientos"
  },
  "features": ["rasgos breves en español o inglés"]
}
Bloques MineRust válidos (usa SOLO estos nombres o su ID): Air, Stone, Grass Block, Dirt, Cobblestone, Oak Planks, Oak Log, Oak Leaves, Sand, Gravel, Glass, Obsidian, Glowstone, Stone Brick, Cracked Stone Brick, Mossy Stone Brick, Sandstone, Clay, Bricks, Ice, Snow Block, Wool, White Wool, Black Wool, Red Wool, Blue Wool, Yellow Wool, Green Wool, Gray Wool, Light Gray Wool, Brown Wool, Orange Wool, Cyan Wool, Pink Wool, Purple Wool, Lapis Block, Fence, Iron Bars, Glass Pane.
features útiles: torres/towers, almenas/battlements, banderas/flags, foso/moat, jardín/garden, árboles/trees, luces/lights, cúpula/dome, aguja/spire, columnas/columns, chimenea/chimney, balcón/balcony, velas/sails, puente/bridge, agua/water, piscina/pool, valla/fence, escalonada/stepped, obelisco/obelisk, espada/sword, bastón/staff, corona/crown, andamio/gantry, casa_arbol/treehouse, techo_plano/flat_roof, heno/hay.
Respeta la imagen y el texto: colores y materiales dominantes -> palette; forma, proporciones y tipo -> kind, width, depth, height, features. No incluyas claves extra ni texto fuera del JSON."""


def _prepare_images(paths: list[str], binp: str | None, tmpdir: Path) -> list[dict]:
    out = []
    for idx, p in enumerate(paths):
        path = Path(p)
        if not path.is_file():
            raise DesignError(f"no existe la imagen '{p}'")
        data = path.read_bytes()
        suffix = path.suffix.lower()
        mime = mimetypes.guess_type(str(path))[0] or 'image/png'
        # Normalizar imágenes grandes o en formatos que el modelo no entienda
        # usando el transcodificador nativo de MapForge si está disponible.
        need_convert = suffix not in ('.png', '.jpg', '.jpeg') or len(data) > 2_500_000
        if need_convert and binp:
            out_png = tmpdir / f'vision_{idx}.png'
            try:
                proc = subprocess.run(
                    [binp, 'image-resize', str(path), str(out_png), '--max', '1024'],
                    text=True, capture_output=True, timeout=45,
                )
                if proc.returncode == 0 and out_png.is_file():
                    data = out_png.read_bytes()
                    mime = 'image/png'
            except Exception:
                pass
        if mime not in ('image/png', 'image/jpeg'):
            mime = 'image/png' if suffix == '.png' else 'image/jpeg'
        out.append({'path': str(path), 'bytes': data, 'b64': base64.b64encode(data).decode('ascii'), 'mime': mime})
    return out


def build_user_prompt(text: str, has_images: bool) -> str:
    if has_images:
        if text:
            return f"Texto del usuario: {text}\n\nAnaliza la(s) imagen(es) adjunta(s) y diseña la construcción u objeto 3D que mejor las represente, respetando colores, materiales, silueta y proporciones."
        return "Analiza la(s) imagen(es) adjunta(s) y diseña la construcción u objeto 3D que mejor las represente, respetando colores, materiales, silueta y proporciones."
    return f"Diseña una construcción 3D original a partir de esta petición: {text}"


def ollama_base(args) -> str:
    url = args.ollama_url or os.environ.get('MINERUST_OLLAMA_URL') or os.environ.get('OLLAMA_HOST') or 'http://127.0.0.1:11434'
    url = url.strip()
    if not re.match(r'^https?://', url):
        url = 'http://' + url
    return url.rstrip('/')


def ollama_models(args) -> list[dict]:
    data = http_json(ollama_base(args) + '/api/tags', timeout=min(4.0, max(1.0, args.timeout)))
    models = data.get('models', []) if isinstance(data, dict) else []
    return [m for m in models if isinstance(m, dict) and m.get('name')]


def choose_ollama_model(models: list[dict], want_vision: bool, explicit: str | None) -> str:
    if explicit:
        return explicit
    if not models:
        raise DesignError("Ollama no tiene modelos descargados (prueba `ollama pull qwen3.5:9b` o usa --provider offline)")
    vision_models = [m for m in models if 'vision' in [str(c).lower() for c in (m.get('capabilities') or [])]]
    pool = vision_models if (want_vision and vision_models) else models

    def key(m):
        try:
            size = int(m.get('size') or 0)
        except Exception:
            size = 0
        return (size if size > 0 else 10 ** 18, str(m.get('name', '')))
    return str(sorted(pool, key=key)[0]['name'])


def call_ollama(args, text: str, images: list[str], binp: str | None, tmpdir: Path) -> tuple[str, str]:
    base = ollama_base(args)
    explicit = args.model or os.environ.get('MINERUST_AI_MODEL')
    models = []
    if not explicit:
        try:
            models = ollama_models(args)
        except Exception as e:
            raise DesignError(f"no se pudo consultar Ollama en {base}: {e}") from e
    model = choose_ollama_model(models, bool(images), explicit)
    prepared = _prepare_images(images, binp, tmpdir)
    user_msg = {'role': 'user', 'content': build_user_prompt(text, bool(prepared))}
    if prepared:
        user_msg['images'] = [im['b64'] for im in prepared]
    payload = {
        'model': model,
        'messages': [
            {'role': 'system', 'content': SYSTEM_PROMPT},
            user_msg,
        ],
        'stream': False,
        'format': 'json',
        'think': False,
        'options': {'temperature': 0.35, 'num_predict': 1400, 'num_ctx': 8192},
    }
    data = http_json(base + '/api/chat', payload=payload, timeout=args.timeout)
    if isinstance(data, dict) and data.get('error'):
        raise DesignError(f"Ollama error: {data['error']}")
    msg = data.get('message') if isinstance(data, dict) else None
    content = ''
    thinking = ''
    if isinstance(msg, dict):
        content = msg.get('content') or ''
        thinking = msg.get('thinking') or ''
    if not content:
        content = data.get('response', '') if isinstance(data, dict) else ''
    if not content.strip():
        # Algunos modelos con modo razonamiento dejan el JSON en `thinking`.
        m = re.search(r'\{.*\}', str(thinking), flags=re.S)
        if m:
            content = m.group(0)
    if not content.strip():
        raise DesignError("Ollama devolvió una respuesta vacía")
    print(f"[IA] Ollama · modelo {model}", file=sys.stderr)
    return content, model


def openai_base(args) -> str:
    base = args.base_url or os.environ.get('MINERUST_AI_BASE_URL') or os.environ.get('OPENAI_BASE_URL') or 'https://api.openai.com/v1'
    return base.strip().rstrip('/')


def openai_configured(args) -> bool:
    explicit = bool(args.base_url or os.environ.get('MINERUST_AI_BASE_URL') or os.environ.get('OPENAI_BASE_URL'))
    key = bool(args.api_key or os.environ.get('MINERUST_AI_API_KEY') or os.environ.get('OPENAI_API_KEY'))
    return explicit and (key or bool(args.model or os.environ.get('MINERUST_AI_MODEL') or os.environ.get('OPENAI_MODEL')))


def openai_endpoint(base: str) -> str:
    if base.endswith('/chat/completions'):
        return base
    if base.endswith('/v1'):
        return base + '/chat/completions'
    return base + '/v1/chat/completions'


def call_openai(args, text: str, images: list[str], binp: str | None, tmpdir: Path) -> tuple[str, str]:
    base = openai_base(args)
    endpoint = openai_endpoint(base)
    model = args.model or os.environ.get('MINERUST_AI_MODEL') or os.environ.get('OPENAI_MODEL') or 'gpt-4o-mini'
    api_key = args.api_key or os.environ.get('MINERUST_AI_API_KEY') or os.environ.get('OPENAI_API_KEY') or ''
    prepared = _prepare_images(images, binp, tmpdir)
    if prepared:
        content = [{'type': 'text', 'text': build_user_prompt(text, True)}]
        for im in prepared:
            content.append({'type': 'image_url', 'image_url': {'url': f"data:{im['mime']};base64,{im['b64']}"}})
    else:
        content = build_user_prompt(text, False)
    payload = {
        'model': model,
        'messages': [
            {'role': 'system', 'content': SYSTEM_PROMPT},
            {'role': 'user', 'content': content},
        ],
        'temperature': 0.35,
        'max_tokens': 1600,
        'response_format': {'type': 'json_object'},
    }
    headers = {'Authorization': f'Bearer {api_key}'} if api_key else {}
    try:
        data = http_json(endpoint, payload=payload, timeout=args.timeout, headers=headers)
    except HttpError as e:
        # Algunos servidores compatibles no aceptan response_format.
        if e.status in (400, 422):
            payload.pop('response_format', None)
            data = http_json(endpoint, payload=payload, timeout=args.timeout, headers=headers)
        else:
            raise
    choices = data.get('choices') if isinstance(data, dict) else None
    content = ''
    if choices and isinstance(choices, list):
        msg = choices[0].get('message') if isinstance(choices[0], dict) else None
        if isinstance(msg, dict):
            c = msg.get('content')
            if isinstance(c, str):
                content = c
            elif isinstance(c, list):
                content = ''.join(str(p.get('text', '')) for p in c if isinstance(p, dict))
        if not content and isinstance(choices[0], dict):
            content = str(choices[0].get('text', ''))
    if not content.strip():
        raise DesignError(f"respuesta vacía o inesperada de {endpoint}: {str(data)[:200]}")
    print(f"[IA] OpenAI-compatible · modelo {model} · {endpoint}", file=sys.stderr)
    return content, model


def extract_json_object(text: str) -> dict:
    s = text.strip()
    if s.startswith('```'):
        s = re.sub(r'^```(?:json)?\s*', '', s, flags=re.I)
        s = re.sub(r'\s*```\s*$', '', s)
    start = s.find('{')
    if start < 0:
        raise DesignError("la IA no devolvió un objeto JSON")
    dec = json.JSONDecoder()
    for idx in range(start, min(len(s), start + 4000)):
        if s[idx] != '{':
            continue
        try:
            obj, _end = dec.raw_decode(s[idx:])
            if isinstance(obj, dict):
                return obj
        except json.JSONDecodeError:
            continue
    raise DesignError(f"JSON de la IA inválido: {s[:180]}")


# ---------------------------------------------------------------------------
# Normalización de planes y planificador heurístico offline
# ---------------------------------------------------------------------------
def _dict_get_any(d: dict, keys: tuple[str, ...], default=None):
    if not isinstance(d, dict):
        return default
    lowered = {}
    for k, v in d.items():
        lowered.setdefault(fold_text(str(k)).replace(' ', '_').replace('-', '_'), v)
    for k in keys:
        if k in d:
            return d[k]
        if k in lowered:
            return lowered[k]
    return default


def to_int(v, default: int) -> int:
    if isinstance(v, bool) or v is None:
        return default
    if isinstance(v, (int, float)):
        try:
            return int(round(float(v)))
        except Exception:
            return default
    m = re.search(r'-?\d+', str(v))
    return int(m.group(0)) if m else default


def fit_dims(w: int, d: int, h: int, args) -> tuple[int, int, int]:
    w = max(10, int(w))
    d = max(10, int(d))
    h = max(14, int(h))
    max_wd = int(args.size)
    max_h = int(args.max_height)
    if w > max_wd or d > max_wd:
        s = min(max_wd / w, max_wd / d)
        w = max(10, int(round(w * s)))
        d = max(10, int(round(d * s)))
    w = min(w, max_wd)
    d = min(d, max_wd)
    h = min(h, max_h)
    return w, d, h


FEATURE_SYNONYMS = {
    'towers': 'torres', 'tower': 'torres', 'torre': 'torres', 'torres': 'torres',
    'battlements': 'almenas', 'battlement': 'almenas', 'almena': 'almenas', 'almenas': 'almenas',
    'crenellations': 'almenas', 'crenelas': 'almenas', 'batalla': 'almenas',
    'flags': 'banderas', 'flag': 'banderas', 'bandera': 'banderas', 'banderas': 'banderas',
    'banner': 'banderas', 'banners': 'banderas', 'estandarte': 'banderas',
    'moat': 'foso', 'foso': 'foso',
    'garden': 'jardin', 'jardin': 'jardin', 'parque': 'jardin', 'huerto': 'jardin',
    'trees': 'arboles', 'tree': 'arboles', 'arbol': 'arboles', 'arboles': 'arboles',
    'palmera': 'arboles', 'oasis': 'arboles',
    'lights': 'luces', 'light': 'luces', 'luces': 'luces', 'luz': 'luces',
    'torch': 'luces', 'torches': 'luces', 'antorcha': 'luces', 'faroles': 'luces',
    'dome': 'cupula', 'cupula': 'cupula', 'domo': 'cupula',
    'spire': 'aguja', 'aguja': 'aguja', 'chapitel': 'aguja', 'pinaculo': 'aguja',
    'columns': 'columnas', 'column': 'columnas', 'columnas': 'columnas',
    'columnata': 'columnas', 'portico': 'columnas', 'peristilo': 'columnas',
    'chimney': 'chimenea', 'chimenea': 'chimenea',
    'balcony': 'balcon', 'balcon': 'balcon', 'terraza': 'balcon', 'terrace': 'balcon',
    'sails': 'velas', 'sail': 'velas', 'velas': 'velas',
    'bridge': 'puente', 'puente': 'puente',
    'water': 'agua', 'agua': 'agua', 'rio': 'agua', 'river': 'agua',
    'pool': 'piscina', 'piscina': 'piscina', 'estanque': 'agua',
    'fence': 'valla', 'valla': 'valla', 'cerca': 'valla',
    'stepped': 'escalonada', 'escalonada': 'escalonada', 'ziggurat': 'escalonada', 'zigurat': 'escalonada',
    'obelisk': 'obelisco', 'obelisco': 'obelisco',
    'sword': 'espada', 'espada': 'espada', 'spear': 'espada', 'lanza': 'espada',
    'staff': 'baston', 'baston': 'baston', 'scepter': 'baston', 'cetro': 'baston',
    'crown': 'corona', 'corona': 'corona', 'laurel': 'corona',
    'gantry': 'andamio', 'andamio': 'andamio', 'scaffold': 'andamio',
    'treehouse': 'casa_arbol', 'casa_arbol': 'casa_arbol', 'casa_en_el_arbol': 'casa_arbol',
    'flat_roof': 'techo_plano', 'techo_plano': 'techo_plano', 'azotea': 'techo_plano',
    'hay': 'heno', 'heno': 'heno', 'paja': 'heno',
    'sin_bandera': 'sin_bandera', 'sin_banderas': 'sin_bandera', 'no_flags': 'sin_bandera',
    'sin_cupula': 'sin_cupula', 'no_dome': 'sin_cupula', 'sin_domo': 'sin_cupula',
    'sin_chimenea': 'sin_chimenea', 'no_chimney': 'sin_chimenea',
    'sin_heno': 'sin_heno', 'no_hay': 'sin_heno',
    'sin_arma': 'sin_arma', 'sin_atributo': 'sin_arma', 'no_weapon': 'sin_arma',
    'sin_luz': 'sin_luz', 'no_light': 'sin_luz',
}


def normalize_features(raw) -> list[str]:
    items = []
    if isinstance(raw, str):
        items = re.split(r'[,;]', raw)
    elif isinstance(raw, list):
        for x in raw:
            if isinstance(x, str):
                items.append(x)
            elif isinstance(x, (int, float)):
                items.append(str(x))
    out = []
    for it in items:
        f = re.sub(r'[^a-z0-9_]+', '_', fold_text(it).strip()).strip('_')
        if not f:
            continue
        f = FEATURE_SYNONYMS.get(f, f)
        if len(f) > 32:
            f = f[:32]
        if f not in out:
            out.append(f)
        if len(out) >= 28:
            break
    return out


def normalize_plan(raw: dict, args, seed: int, prompt_text: str, sb=None) -> dict:
    if not isinstance(raw, dict):
        raise DesignError("el plan de la IA no es un objeto JSON")
    kind_raw = _dict_get_any(raw, ('kind', 'tipo', 'type', 'archetype', 'estilo_edificio'), '')
    kind = canonical_kind(str(kind_raw)) if kind_raw else None
    if kind is None:
        kind = kind_from_text(prompt_text, []) or 'house'
        print(f"[IA] tipo desconocido '{kind_raw}', usando '{kind}'", file=sys.stderr)
    style_raw = _dict_get_any(raw, ('style', 'estilo'), '')
    style = fold_text(str(style_raw)).strip()
    style = re.sub(r'[^a-z0-9 _-]+', ' ', style)
    style = ' '.join(style.split())[:60]
    dw, dd, dh = DEFAULT_DIMS[kind]
    w = to_int(_dict_get_any(raw, ('width', 'ancho', 'w', 'sx')), dw)
    d = to_int(_dict_get_any(raw, ('depth', 'fondo', 'profundidad', 'd', 'length', 'largo', 'sz')), dd)
    h = to_int(_dict_get_any(raw, ('height', 'alto', 'altura', 'h', 'sy')), dh)
    w, d, h = fit_dims(w, d, h, args)

    pal = default_palette(kind, style)
    raw_pal = _dict_get_any(raw, ('palette', 'paleta', 'colors', 'colores'))
    key_map = {
        'wall': 'wall', 'pared': 'wall', 'muro': 'wall', 'principal': 'wall', 'primary': 'wall', 'main': 'wall',
        'wall2': 'wall2', 'secondary': 'wall2', 'pared2': 'wall2', 'alternativa': 'wall2', 'accent_wall': 'wall2',
        'roof': 'roof', 'tejado': 'roof', 'techo': 'roof', 'cubierta': 'roof',
        'accent': 'accent', 'acento': 'accent', 'detalle': 'accent', 'highlight': 'accent',
        'trim': 'trim', 'moldura': 'trim', 'marco': 'trim', 'frame': 'trim',
        'floor': 'floor', 'suelo': 'floor', 'piso': 'floor',
        'glass': 'glass', 'vidrio': 'glass', 'cristal': 'glass', 'window': 'glass',
        'light': 'light', 'luz': 'light', 'luces': 'light', 'lampara': 'light', 'lamp': 'light',
        'wood': 'wood', 'madera': 'wood', 'maderas': 'wood',
        'base': 'base', 'cimiento': 'base', 'cimiento_base': 'base',
    }
    if isinstance(raw_pal, dict):
        for k, v in raw_pal.items():
            kk = key_map.get(fold_text(str(k)).replace(' ', '_').replace('-', '_'))
            if not kk:
                continue
            bid = resolve_block(v)
            if bid is not None and bid in ALLOWED_PALETTE:
                pal[kk] = bid
            elif isinstance(v, str) and v.strip():
                print(f"[IA] bloque de paleta desconocido '{v}' en {k}; se conserva el de por defecto", file=sys.stderr)
    for k in ('wall', 'wall2', 'roof', 'accent', 'trim', 'floor', 'glass', 'light', 'wood', 'base'):
        if pal.get(k) not in ALLOWED_PALETTE:
            pal[k] = BASE_PALETTES[kind][k]
    if pal['glass'] != 10:
        pal['glass'] = 10
    if pal['light'] not in ALLOWED_PALETTE:
        pal['light'] = 104

    features = normalize_features(_dict_get_any(raw, ('features', 'rasgos', 'caracteristicas', 'details', 'detalles')))
    name_raw = args.name or _dict_get_any(raw, ('name', 'nombre', 'title', 'titulo'), '')
    name = re.sub(r'[\x00-\x1f\x7f]+', ' ', str(name_raw)).strip()
    name = ' '.join(name.split())[:48] or KIND_TITLES.get(kind, 'Diseño IA')
    return {
        'name': name,
        'kind': kind,
        'style': style,
        'width': w,
        'depth': d,
        'height': h,
        'seed': int(seed) & 0xFFFFFFFF,
        'palette': {k: int(pal[k]) for k in ('wall', 'wall2', 'roof', 'accent', 'trim', 'floor', 'glass', 'light', 'wood', 'base')},
        'features': features,
    }


KIND_KEYWORDS = [
    ('castle', ['castillo', 'fortaleza', 'alcazar', 'ciudadela', 'citadel', 'fortress', 'castle', 'fort']),
    ('tower', ['torre', 'atalaya', 'campanario', 'watchtower', 'tower', 'torre magica', 'torre de mago']),
    ('lighthouse', ['faro', 'lighthouse']),
    ('house', ['casa', 'cabana', 'chalet', 'casa rural', 'cottage', 'cabin', 'villa', 'house', 'hogar']),
    ('church', ['iglesia', 'catedral', 'capilla', 'basilica', 'abadia', 'church', 'cathedral', 'chapel']),
    ('palace', ['palacio', 'mansion', 'palace']),
    ('temple', ['templo', 'santuario', 'temple', 'shrine']),
    ('pyramid', ['piramide', 'zigurat', 'ziggurat', 'pyramid']),
    ('windmill', ['molino', 'windmill']),
    ('bridge', ['puente', 'viaducto', 'bridge', 'viaduct']),
    ('ship', ['barco', 'galeon', 'velero', 'embarcacion', 'barco pirata', 'pirata', 'ship', 'galleon', 'boat']),
    ('tree', ['casa del arbol', 'casa_arbol', 'treehouse', 'arbol gigante', 'arbol', 'roble', 'tree']),
    ('statue', ['estatua', 'monumento', 'obelisco', 'escultura', 'statue', 'monument', 'obelisk']),
    ('robot', ['robot', 'mecha', 'androide', 'golem', 'automa']),
    ('arena', ['coliseo', 'anfiteatro', 'estadio', 'arena', 'colosseum', 'amphitheater', 'stadium']),
    ('skyscraper', ['rascacielos', 'torre moderna', 'oficina', 'skyscraper', 'office', 'hotel']),
    ('spaceship', ['nave espacial', 'cohete', 'astronave', 'lanzadera', 'spaceship', 'spacecraft', 'rocket', 'satelite']),
    ('fountain', ['fuente', 'fountain']),
    ('wall', ['muralla', 'muro defensivo', 'city wall', 'defensive wall', 'wall']),
    ('greenhouse', ['invernadero', 'jardin botanico', 'greenhouse', 'conservatory']),
    ('observatory', ['observatorio', 'planetario', 'observatory']),
    ('factory', ['fabrica', 'planta industrial', 'factory', 'industrial']),
    ('barn', ['granero', 'establo', 'granja', 'silo', 'barn']),
    ('civic', ['escuela', 'museo', 'biblioteca', 'ayuntamiento', 'universidad', 'teatro', 'school', 'museum', 'library', 'city hall', 'university', 'theater', 'capitol']),
]


def kind_from_text(text: str, image_paths: list[str]) -> str | None:
    hay = fold_text(text or '')
    for p in image_paths or []:
        hay += ' ' + fold_text(Path(p).stem)
    best = None
    best_score = 0
    for kind, kws in KIND_KEYWORDS:
        score = 0
        for kw in kws:
            if kw in hay:
                # Frases largas y palabras específicas pesan más.
                score += len(kw) + (8 if ' ' in kw else 0)
        # Sinónimo exacto del tipo canónico
        if re.search(r'\b' + re.escape(kind) + r'\b', hay):
            score += len(kind) + 2
        if score > best_score:
            best_score = score
            best = kind
    return best


def detect_style_offline(text: str) -> str:
    t = fold_text(text)
    parts = []
    def add(keys, val):
        if any(k in t for k in keys):
            parts.append(val)
    add(['moderno', 'moderna', 'modern', 'contemporane', 'minimal', 'futurista', 'futur'], 'moderno modern')
    add(['japones', 'japonesa', 'japon', 'japanese', 'oriental', 'pagoda', 'templo japones'], 'japones oriental')
    add(['egipcio', 'egipcia', 'egipto', 'egypt', 'faraon', 'faraonica', 'pharaoh'], 'egipcio faraon')
    add(['gotico', 'gotica', 'gothic', 'neogotico'], 'gotico gothic')
    add(['ruina', 'ruinas', 'abandonad', 'antiguo', 'antigua', 'ancient', 'old', 'desgastad'], 'ruinas antiguo')
    add(['hielo', 'helado', 'invernal', 'nevad', 'nieve', 'ice', 'winter', 'frozen', 'glaciar'], 'invernal hielo')
    add(['clasico', 'clasica', 'griego', 'griega', 'romano', 'romana', 'classical', 'roman', 'greek'], 'clasico')
    add(['medieval', 'medievales', 'edad media'], 'medieval')
    add(['industrial', 'fabril'], 'industrial')
    add(['pirata', 'pirate', 'corsario'], 'pirata')
    add(['espacial', 'sci-fi', 'scifi', 'futurista espacial'], 'espacial')
    return ' '.join(parts)


def parse_dimensions_offline(text: str, kind: str, args) -> tuple[int, int, int, bool]:
    t = fold_text(text or '')
    dw, dd, dh = DEFAULT_DIMS[kind]
    w, d, h = dw, dd, dh
    explicit = False

    # "40x30x20" (ancho x fondo x alto) o "40x30" (ancho x fondo).
    m = re.search(r'(\d{1,3})\s*[x×*]\s*(\d{1,3})(?:\s*[x×*]\s*(\d{1,3}))?', t)
    if m:
        w = int(m.group(1))
        d = int(m.group(2))
        if m.group(3):
            h = int(m.group(3))
        explicit = True
    for pat, key in [
        (r'(?:ancho|anchura|width)\s*(?:de\s+)?(\d{1,3})', 'w'),
        (r'(?:fondo|profundidad|profundo|largo|longitud|depth|length)\s*(?:de\s+)?(\d{1,3})', 'd'),
        (r'(?:alto|altura|height)\s*(?:de\s+)?(\d{1,3})', 'h'),
        (r'(\d{1,3})\s*(?:bloques?\s+)?de\s+alto', 'h'),
        (r'(\d{1,3})\s*(?:bloques?\s+)?de\s+ancho', 'w'),
        (r'(\d{1,3})\s*(?:bloques?\s+)?de\s+fondo', 'd'),
    ]:
        mm = re.search(pat, t)
        if mm:
            val = int(mm.group(1))
            if key == 'w':
                w = val
            elif key == 'd':
                d = val
            else:
                h = val
            explicit = True
    if not explicit:
        # "torre de 40 bloques" / "faro de 50" -> altura aproximada.
        if kind in ('tower', 'lighthouse', 'skyscraper', 'statue', 'pyramid', 'fountain', 'windmill'):
            mm = re.search(r'(?:torre|faro|rascacielos|estatua|piramide|obelisco|molino|de)\s+de\s+(\d{1,3})\s*(?:bloques?)?', t)
            if mm:
                h = max(h, int(mm.group(1)))
                explicit = True
    if not explicit:
        sc = 1.0
        if any(k in t for k in ('gigante', 'enorme', 'colosal', 'inmenso', 'grandioso', 'grande', 'monumental')):
            sc = 1.22
        if any(k in t for k in ('pequen', 'mini', 'diminuto', 'enano', 'pequeno')):
            sc = 0.75
        if sc != 1.0:
            w = int(round(w * sc))
            d = int(round(d * sc))
            h = int(round(h * sc))
    w, d, h = fit_dims(w, d, h, args)
    return w, d, h, explicit


COLOR_IDS = {
    'rojo': 180, 'red': 180, 'carmesi': 180, 'crimson': 180,
    'azul': 177, 'blue': 177, 'marino': 177, 'navy': 177,
    'verde': 179, 'green': 179, 'esmeralda': 179,
    'amarillo': 170, 'yellow': 170, 'dorado': 170, 'dorada': 170, 'gold': 170, 'golden': 170, 'oro': 170,
    'blanco': 20, 'blanca': 20, 'white': 20, 'marfil': 20,
    'negro': 33, 'negra': 33, 'black': 33, 'obsidiana': 33, 'obsidian': 33, 'oscuro': 33, 'oscura': 33, 'dark': 33,
    'gris': 174, 'grises': 174, 'gray': 174, 'grey': 174, 'plata': 174, 'plateado': 174, 'silver': 174,
    'naranja': 167, 'orange': 167, 'cobre': 167, 'copper': 167, 'bronce': 167, 'bronze': 167,
    'morado': 176, 'morada': 176, 'purple': 176, 'violeta': 176, 'violet': 176,
    'rosa': 172, 'rosado': 172, 'pink': 172,
    'cian': 175, 'cyan': 175, 'turquesa': 175, 'aqua': 175,
    'marron': 178, 'brown': 178, 'cafe': 178,
}


def accent_color_id(word: str) -> int | None:
    w = fold_text(word)
    if w in COLOR_IDS:
        v = COLOR_IDS[w]
        if v == 33 or w in ('negro', 'negra', 'black', 'obsidiana', 'obsidian', 'oscuro', 'oscura', 'dark'):
            return 181  # lana negra como acento/tejado oscuro
        return v
    return None


def apply_text_palette(pal: dict, kind: str, text: str) -> bool:
    """Aplica colores/materiales mencionados en el texto. Devuelve si hubo override explícito."""
    t = fold_text(text or '')
    touched = False
    if kind == 'greenhouse':
        # El invernadero ya usa estructura de madera/metal y cristal por defecto.
        return False
    def has(*keys):
        return any(k in t for k in keys)

    # Materiales base.
    if has('obsidiana', 'obsidian') or (has('negro', 'negra', 'black') and has('pared', 'muro', 'wall')):
        pal.update(wall=33, wall2=181, roof=176, trim=181, accent=170, base=33)
        touched = True
    elif has('madera', 'wood', 'spruce', 'roble') and kind != 'tree':
        pal.update(wall=5, wall2=6, trim=6, wood=5)
        if kind in ('house', 'ship', 'barn'):
            pal['floor'] = 5
        touched = True
    elif has('ladrillo', 'ladrillos', 'brick', 'bricks'):
        pal.update(wall=186, wall2=194, trim=109)
        if kind in ('castle', 'wall', 'tower', 'church', 'factory', 'civic'):
            pal['roof'] = 186
        touched = True
    elif has('arena', 'arenisca', 'sandstone', 'desierto', 'desert', 'sand'):
        pal.update(wall=182, wall2=8, roof=182, trim=182, floor=182, base=8, accent=170)
        touched = True
    elif has('hielo', 'ice', 'nieve', 'snow'):
        pal.update(wall=141, wall2=190, roof=177, trim=141, floor=190, base=141, accent=180)
        touched = True
    elif has('piedra', 'stone', 'roca', 'rock'):
        pal.update(wall=109, wall2=194, trim=1, floor=4, base=4)
        touched = True

    # Color específico de tejado/cubierta: "tejado rojo", "roof blue"...
    m = re.search(r'(?:tejado|techo|cubierta|roof)\s+(?:de\s+)?(?:color\s+)?([a-z]+)', t)
    if not m:
        m = re.search(r'([a-z]+)\s+(?:tejado|techo|roof)', t)
    if m:
        cid = accent_color_id(m.group(1))
        if cid is not None:
            pal['roof'] = 186 if cid == 33 else cid
            touched = True
    # Color de pared/fachada: "pared roja", "muro azul", "wall white"...
    m = re.search(r'(?:pared|muro|fachada|wall)\w*\s+(?:de\s+)?(?:color\s+)?([a-z]+)', t)
    if m:
        cid = accent_color_id(m.group(1))
        if cid is not None:
            pal['wall'] = cid
            pal['wall2'] = 194 if cid in (109, 193, 194) else (181 if cid == 33 else pal['wall2'])
            touched = True

    # Cualquier otro color mencionado actúa como acento (banderas, detalles, puertas).
    color_hits = []
    for w in re.findall(r'\b([a-z]+)\b', t):
        if w in COLOR_IDS:
            color_hits.append(COLOR_IDS[w])
    if color_hits:
        # El último color mencionado suele ser el acento deseado.
        cid = color_hits[-1]
        if cid == 33:
            cid = 181
        if kind in ('robot', 'spaceship', 'statue') and has('robot', 'mecha', 'nave', 'cohete', 'estatua'):
            if not has('pared', 'muro', 'tejado', 'techo'):
                pal['wall'] = color_hits[-1]
                touched = True
        pal['accent'] = cid
        touched = True

    if has('musgo', 'moss', 'ruina', 'ruinas', 'abandonad'):
        pal['wall2'] = 193
        touched = True
    return touched


def extract_features_offline(text: str, kind: str) -> list[str]:
    t = fold_text(text or '')
    out = []
    pairs = [
        ('torres', ('torre', 'torres', 'tower', 'towers')),
        ('almenas', ('almena', 'almenas', 'crenela', 'batalla', 'battlement', 'crenellation')),
        ('banderas', ('bandera', 'banderas', 'estandarte', 'flag', 'flags', 'banner')),
        ('foso', ('foso', 'moat')),
        ('jardin', ('jardin', 'garden', 'parque', 'huerto')),
        ('arboles', ('arbol', 'arboles', 'tree', 'trees', 'palmera', 'palmeras')),
        ('luces', ('luz', 'luces', 'light', 'lights', 'farol', 'faroles', 'antorcha', 'antorchas', 'iluminad')),
        ('cupula', ('cupula', 'domo', 'dome')),
        ('aguja', ('aguja', 'agujas', 'spire', 'spires', 'chapitel', 'pinaculo')),
        ('columnas', ('columna', 'columnas', 'columnata', 'portico', 'peristilo', 'column', 'columns')),
        ('chimenea', ('chimenea', 'chimeneas', 'chimney')),
        ('balcon', ('balcon', 'balcones', 'balcony', 'terraza')),
        ('velas', ('vela', 'velas', 'sail', 'sails')),
        ('puente', ('puente', 'bridge')),
        ('agua', ('agua', 'water', 'rio', 'river', 'canal')),
        ('piscina', ('piscina', 'pool')),
        ('valla', ('valla', 'vallas', 'cerca', 'fence')),
        ('escalonada', ('escalonad', 'stepped', 'zigurat', 'ziggurat')),
        ('obelisco', ('obelisco', 'obelisk', 'faraon', 'pharaoh')),
        ('espada', ('espada', 'sword', 'lanza', 'spear')),
        ('baston', ('baston', 'staff', 'cetro', 'scepter')),
        ('corona', ('corona', 'crown', 'laurel')),
        ('andamio', ('andamio', 'gantry', 'scaffold')),
        ('casa_arbol', ('casa del arbol', 'casa_arbol', 'treehouse')),
        ('techo_plano', ('techo plano', 'flat roof', 'azotea')),
        ('heno', ('heno', 'hay', 'paja')),
    ]
    t_pos = re.sub(r'\b(?:sin|no)\s+(?:banderas?|flags?|cupula|domo|dome|chimenea|light|luz|luces|arma|atributo|weapon|heno|hay)\b', ' ', t)
    for fname, keys in pairs:
        if any(k in t_pos for k in keys):
            out.append(fname)
    if 'sin bandera' in t or 'sin banderas' in t or 'no flags' in t:
        out.append('sin_bandera')
    if 'sin cupula' in t or 'no dome' in t:
        out.append('sin_cupula')
    if 'sin chimenea' in t or 'no chimney' in t:
        out.append('sin_chimenea')
    if 'sin arma' in t or 'sin atributo' in t or 'no weapon' in t:
        out.append('sin_arma')
    if 'sin luz' in t or 'sin luces' in t or 'no light' in t:
        out.append('sin_luz')
    if 'sin heno' in t or 'no hay' in t:
        out.append('sin_heno')
    if kind == 'tree' and ('casa' in t and 'arbol' in t):
        if 'casa_arbol' not in out:
            out.append('casa_arbol')
    if kind == 'ship' and any(k in t for k in ('pirata', 'pirate', 'corsario')):
        if 'banderas' not in out:
            out.append('banderas')
    return out


def blend_image_palette(pal: dict, kind: str, img_info: dict | None, text: str, had_override: bool) -> None:
    if not img_info or not isinstance(img_info.get('palette'), list):
        return
    cands = []
    for ent in img_info['palette']:
        if not isinstance(ent, dict):
            continue
        try:
            bid = int(ent.get('id'))
            share = float(ent.get('share', 0.0))
        except Exception:
            continue
        if bid not in SAFE_IMAGE_BLOCKS or bid in (10, 104, 16, 140, 142, 158, 159, 160, 161, 162, 163, 164, 165, 166, 191, 195, 196):
            continue
        if kind not in ('ship', 'lighthouse', 'greenhouse') and bid in (119, 169, 175, 177):
            # Evitar que el cielo azul domine la paleta de una construcción.
            continue
        # No repetir y descartar bloques demasiado cercanos en color al ya elegido
        if any(bid == c[1] for c in cands):
            continue
        cands.append((share, bid))
    if not cands:
        return
    c1 = cands[0][1]
    c2 = cands[1][1] if len(cands) > 1 else None
    c3 = cands[2][1] if len(cands) > 2 else None
    if not had_override and kind not in ('greenhouse',):
        if cands[0][0] >= 0.15 and c1 != pal['wall']:
            pal['wall'] = c1
        if c2 is not None and c2 != pal['wall']:
            pal['wall2'] = c2
        if c3 is not None and c3 != pal['wall'] and c3 != pal['wall2']:
            pal['accent'] = c3
        elif c2 is not None and pal['accent'] == pal['wall']:
            pal['accent'] = c2
    else:
        if c1 != pal['wall']:
            pal['wall2'] = c1
        if c2 is not None and c2 != pal['wall'] and c2 != pal['wall2']:
            pal['accent'] = c2


def offline_plan(text: str, image_paths: list[str], args, seed: int, binp: str | None) -> dict:
    kind = kind_from_text(text, image_paths)
    if kind is None:
        kind = 'house'
    style = detect_style_offline(text)
    w, d, h, _explicit = parse_dimensions_offline(text, kind, args)
    pal = default_palette(kind, style)
    had_override = apply_text_palette(pal, kind, text)
    img_info = mapforge_image_info(binp, image_paths[0]) if image_paths else None
    if img_info:
        blend_image_palette(pal, kind, img_info, text, had_override)
    features = extract_features_offline(text, kind)
    name = args.name
    if not name:
        t = fold_text(text or '')
        # Título breve y legible a partir de la petición.
        base = KIND_TITLES.get(kind, 'Diseño IA')
        if style:
            st_word = style.split()[0]
            if st_word in ('medieval', 'moderno', 'gotico', 'japones', 'egipcio', 'clasico', 'industrial', 'pirata', 'invernal', 'ruinas', 'espacial'):
                base = f"{base.capitalize()} {st_word}"
        if image_paths and not text.strip():
            base = f"Relieve {Path(image_paths[0]).stem}"
        name = base[:48]
    plan = {
        'name': name,
        'kind': kind,
        'style': style,
        'width': w,
        'depth': d,
        'height': h,
        'seed': int(seed) & 0xFFFFFFFF,
        'palette': {k: int(pal[k]) for k in ('wall', 'wall2', 'roof', 'accent', 'trim', 'floor', 'glass', 'light', 'wood', 'base')},
        'features': normalize_features(features),
    }
    return plan


# ---------------------------------------------------------------------------
# Pipeline de relieve fotográfico (imagen sin texto y sin IA de visión)
# ---------------------------------------------------------------------------
def image_only_plan_meta(path: str, args, seed: int) -> dict:
    name = args.name or f"Relieve {Path(path).stem}"
    return {
        'name': name[:48], 'pipeline': 'photo-relief', 'style': args.image_style,
        'width': int(args.image_width), 'height': int(args.image_height),
        'depth': int(args.image_depth), 'source_image': str(path),
        'seed': int(seed) & 0xFFFFFFFF,
    }


def run_photo_pipeline(args, image_paths: list[str], seed: int, binp: str, tmpdir: Path,
                       default_outputs: bool) -> int:
    if len(image_paths) > 1:
        print(f"[IA] Modo relieve fotográfico: se usa la primera imagen '{image_paths[0]}'", file=sys.stderr)
    img = image_paths[0]
    meta = image_only_plan_meta(img, args, seed)
    if default_outputs:
        slug = slugify(meta['name'])
        args.out = slug + '.mcworld'
        args.preview = slug + '.png'
    if args.out and args.out.lower().endswith('.mcstruct'):
        if args.structure and args.structure != args.out:
            raise DesignError("--out .mcstruct y --structure apuntan a archivos distintos")
        args.structure = args.out
        args.out = None
    out_world = args.out
    map_path = args.map
    struct_path = args.structure
    if out_world and map_path:
        raise DesignError("--out y --map son excluyentes")
    need_struct = bool(args.server_dir or args.obj or args.preview)
    if need_struct and not struct_path:
        struct_path = str(tmpdir / (slugify(meta['name']) + '.mcstruct'))
    if not any([out_world, map_path, struct_path]):
        raise DesignError("el relieve necesita --out .mcworld, --map o --structure")
    cmd = [
        'photo', img,
        '--width', str(args.image_width),
        '--max-height', str(args.image_height),
        '--style', args.image_style,
        '--depth', str(args.image_depth),
        '--name', meta['name'],
    ]
    if out_world:
        cmd += ['--out', out_world]
    elif map_path:
        cmd += ['--into', map_path]
    if struct_path:
        cmd += ['--structure', struct_path]
    if args.at and (out_world or map_path):
        cmd += ['--at', args.at]
    if args.seed is not None:
        cmd += ['--seed', str(args.seed)]
    print(f"[MapForge] Relieve 3D desde '{img}' (estilo {args.image_style}, profundidad {args.image_depth})", file=sys.stderr)
    run_mapforge(binp, cmd)
    if struct_path:
        meta['dimensions'] = list(read_mcstruct_dims(struct_path))
    if args.obj:
        run_mapforge(binp, ['obj', struct_path, args.obj, '--name', meta['name']])
    if args.preview:
        run_mapforge(binp, [
            'render', struct_path, args.preview,
            '--width', str(args.render_width), '--height', str(args.render_height),
            '--yaw', str(args.yaw), '--pitch', str(args.pitch),
        ])
    if args.plan:
        write_text_atomic(args.plan, json.dumps(meta, ensure_ascii=False, indent=2) + '\n')
        print(f"Plan/metadatos guardado en {args.plan}")
    if args.server_dir:
        dims = read_mcstruct_dims(struct_path)
        copy_to_server_dir(struct_path, args.server_dir, meta['name'], dims, args)
    print(f"Diseño (relieve fotográfico): '{meta['name']}'")
    return 0


def copy_to_server_dir(struct_path: str, server_dir: str, name: str, dims: tuple[int, int, int], args) -> None:
    sx, _sy, sz = dims
    slug = slugify(name, 'estructura_ia')
    dest_dir = Path(server_dir)
    dest_dir.mkdir(parents=True, exist_ok=True)
    dest = dest_dir / (slug + '.mcstruct')
    src = Path(struct_path)
    try:
        same = src.resolve() == dest.resolve()
    except Exception:
        same = False
    if not same:
        data = src.read_bytes()
        tmp = dest.with_name(dest.name + '.tmp')
        tmp.write_bytes(data)
        os.replace(tmp, dest)
    cx, cz = args.server_center
    x = int(cx - sx // 2)
    z = int(cz - sz // 2)
    print(f"Estructura para servidor: {dest}")
    print("  En la consola del servidor:      place " + dest.name + f" {x} {z}")
    print("  En el chat (admin/propietario): /place " + dest.name + f" {x} {z}")
    print("  (el servidor la adapta al terreno con cimientos; opciones: --raw, --no-foundation, --no-clear, --depth N, --foundation-block bloque)")


# ---------------------------------------------------------------------------
# CLI principal
# ---------------------------------------------------------------------------
def parse_at(s: str) -> str:
    parts = [p.strip() for p in s.split(',')]
    if len(parts) != 3:
        raise argparse.ArgumentTypeError("usa x,y,z")
    try:
        vals = [int(p) for p in parts]
    except ValueError as e:
        raise argparse.ArgumentTypeError("coordenadas enteras x,y,z") from e
    return f"{vals[0]},{vals[1]},{vals[2]}"


def parse_center(s: str) -> tuple[int, int]:
    parts = [p.strip() for p in s.split(',')]
    if len(parts) != 2:
        raise argparse.ArgumentTypeError("usa X,Z")
    try:
        return int(parts[0]), int(parts[1])
    except ValueError as e:
        raise argparse.ArgumentTypeError("coordenadas enteras X,Z") from e


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        prog='ai_design.py',
        description='Convierte texto e imágenes en diseños 3D reales con IA (o planificador offline) '
                    'y construcciones MineRust (.mcworld/.mcstruct/.obj/.png) mediante MapForge.',
        epilog='Ejemplos: --text "castillo medieval" --out castillo.mcworld --preview castillo.png; '
               '--image foto.png --text "faro" --structure faro.mcstruct --server-dir estructuras',
    )
    ap.add_argument('-t', '--text', default='', help='descripción textual de la construcción/diseño')
    ap.add_argument('-i', '--image', action='append', default=[], metavar='IMG',
                    help='imagen de referencia (PNG/JPG/etc.; repetible para el proveedor de visión)')
    ap.add_argument('--out', metavar='ARCHIVO', help='salida .mcworld (mapa nuevo) o .mcstruct')
    ap.add_argument('--map', metavar='MAPA.mcworld', help='insertar en un mapa .mcworld existente (luego ábrelo en el juego)')
    ap.add_argument('--structure', metavar='ARCHIVO.mcstruct', help='guardar .mcstruct reutilizable')
    ap.add_argument('--obj', metavar='ARCHIVO.obj', help='exportar malla 3D OBJ+MTL (Blender/visores 3D)')
    ap.add_argument('--preview', metavar='VISTA.png', help='render isométrico sombreado PNG')
    ap.add_argument('--plan', metavar='PLAN.json', help='guardar el plano JSON normalizado (o metadatos en modo foto)')
    ap.add_argument('--name', default=None, help='nombre del diseño/mundo/estructura')
    ap.add_argument('--seed', type=int, default=None, help='semilla (defecto: determinista del texto+imagen)')
    ap.add_argument('--at', type=parse_at, default=None, metavar='X,Y,Z', help='esquina mínima al insertar en mapa')
    ap.add_argument('--size', type=int, default=112, choices=range(16, 177), metavar='N',
                    help='ancho/fondo máximo en bloques (defecto 112, 16..176)')
    ap.add_argument('--max-height', type=int, default=104, choices=range(14, 252), metavar='H',
                    help='altura máxima en bloques (defecto 104, 14..251)')
    ap.add_argument('--provider', choices=['auto', 'offline', 'ollama', 'openai'], default=None,
                    help='proveedor de IA (defecto: MINERUST_AI_PROVIDER o auto)')
    ap.add_argument('--model', default=None, help='modelo de IA (Ollama o compatible OpenAI)')
    ap.add_argument('--ollama-url', default=None, metavar='URL', help='URL de Ollama (defecto http://127.0.0.1:11434)')
    ap.add_argument('--base-url', default=None, metavar='URL', help='URL base de API compatible OpenAI (/v1)')
    ap.add_argument('--api-key', default=None, help='clave API (preferible usar MINERUST_AI_API_KEY)')
    ap.add_argument('--timeout', type=float, default=180.0, help='tiempo máximo de la llamada IA en segundos (defecto 180)')
    ap.add_argument('--strict-ai', action='store_true', help='fallar si la IA falla en lugar de usar el respaldo offline')
    ap.add_argument('--image-width', type=int, default=80, choices=range(16, 185), metavar='N',
                    help='ancho del relieve fotográfico en bloques (defecto 80)')
    ap.add_argument('--image-height', type=int, default=64, choices=range(8, 252), metavar='H',
                    help='altura máxima del relieve fotográfico (defecto 64, 8..251)')
    ap.add_argument('--image-style', choices=['relief', 'facade', 'mosaic'], default='relief',
                    help='estilo del relieve fotográfico (defecto relief)')
    ap.add_argument('--image-depth', type=int, default=4, choices=range(0, 21), metavar='N',
                    help='profundidad del relieve fotográfico (defecto 4)')
    ap.add_argument('--yaw', type=float, default=35.0, help='ángulo horizontal del render isométrico (defecto 35)')
    ap.add_argument('--pitch', type=float, default=27.0, help='ángulo vertical del render isométrico (defecto 27)')
    ap.add_argument('--render-width', type=int, default=960, help='ancho del render PNG (defecto 960)')
    ap.add_argument('--render-height', type=int, default=720, help='alto del render PNG (defecto 720)')
    ap.add_argument('--server-dir', metavar='DIR', help='copiar el .mcstruct al directorio de estructuras del servidor (p. ej. estructuras)')
    ap.add_argument('--server-center', type=parse_center, default=(96, 96), metavar='X,Z',
                    help='centro donde se imprimirá el comando place (defecto 96,96)')
    ap.add_argument('--quiet', action='store_true', help='menos salida por pantalla')
    return ap


def stable_seed(text: str, images: list[str]) -> int:
    h = hashlib.sha256()
    h.update((text or '').strip().encode('utf-8'))
    h.update(b'\x00')
    for p in images or []:
        h.update(Path(p).name.encode('utf-8'))
        h.update(b'\x00')
        try:
            h.update(Path(p).read_bytes())
        except OSError:
            pass
        h.update(b'\x00')
    return int.from_bytes(h.digest()[:4], 'little')


def find_provider_auto(args, binp) -> str | None:
    try:
        if ollama_models(args):
            return 'ollama'
    except Exception:
        pass
    if openai_configured(args):
        return 'openai'
    return None


def main(argv: list[str] | None = None) -> int:
    ap = build_parser()
    args = ap.parse_args(argv)
    try:
        text = (args.text or '').strip()
        images = [str(p) for p in (args.image or [])]
        if not text and not images:
            raise DesignError("indica --text y/o --image (consulta --help)")
        for p in images:
            if not Path(p).is_file():
                raise DesignError(f"no existe la imagen '{p}'")
        args.out = args.out or None
        args.structure = args.structure or None
        args.map = args.map or None
        if args.out and args.out.lower().endswith('.mcstruct'):
            if args.structure and Path(args.structure).resolve() != Path(args.out).resolve():
                raise DesignError("--out .mcstruct y --structure apuntan a archivos distintos")
            args.structure = args.out
            args.out = None
        elif args.out and not args.out.lower().endswith('.mcworld'):
            raise DesignError("--out debe terminar en .mcworld o .mcstruct")
        if args.out and args.map:
            raise DesignError("--out y --map son excluyentes")
        if args.map and not Path(args.map).is_file():
            raise DesignError(f"no existe el mapa '{args.map}'")
        if args.seed is not None and not (0 <= args.seed <= 0xFFFFFFFF):
            raise DesignError("--seed debe estar entre 0 y 4294967295")

        provider = (args.provider or os.environ.get('MINERUST_AI_PROVIDER') or 'auto').lower()
        if provider not in ('auto', 'offline', 'ollama', 'openai'):
            raise DesignError(f"proveedor desconocido: {provider}")

        outputs_specified = any([args.out, args.structure, args.map, args.obj,
                                 args.preview, args.server_dir])
        default_outputs = (not outputs_specified) and (not args.plan)
        plan_only = (not outputs_specified) and bool(args.plan)
        binp = find_mapforge_binary()
        seed = args.seed if args.seed is not None else stable_seed(text, images)

        raw_plan = None
        used_provider = 'offline'
        ai_note = None
        tmp_ctx = tempfile.TemporaryDirectory(prefix='minerust_ai_')
        tmpdir = Path(tmp_ctx.name)
        try:
            if provider != 'offline':
                try:
                    resolved = find_provider_auto(args, binp) if provider == 'auto' else provider
                    if resolved is None:
                        if args.strict_ai:
                            raise DesignError(
                                "no hay proveedor IA disponible (arranca Ollama o configura "
                                "MINERUST_AI_BASE_URL/MINERUST_AI_API_KEY); --strict-ai activo"
                            )
                        ai_note = "sin proveedor IA disponible; usando planificador offline"
                    else:
                        if resolved == 'ollama':
                            content, model = call_ollama(args, text, images, binp, tmpdir)
                        else:
                            content, model = call_openai(args, text, images, binp, tmpdir)
                        raw_plan = extract_json_object(content)
                        used_provider = f"{resolved} ({model})"
                except Exception as e:
                    if args.strict_ai:
                        raise DesignError(f"IA falló: {e}") from e
                    ai_note = f"IA no disponible ({e}); usando planificador offline"
                    raw_plan = None

            if ai_note:
                print(f"Aviso: {ai_note}", file=sys.stderr)

            plan = None
            if raw_plan is not None:
                try:
                    plan = normalize_plan(raw_plan, args, seed, text, binp)
                except Exception as e:
                    if args.strict_ai:
                        raise DesignError(f"plan de IA inválido: {e}") from e
                    print(f"Aviso: plan de IA inválido ({e}); se usará respaldo offline", file=sys.stderr)
                    plan = None
                    used_provider = 'offline'

            if plan is None:
                if not text and images:
                    if plan_only:
                        meta = image_only_plan_meta(images[0], args, seed)
                        write_text_atomic(args.plan, json.dumps(meta, ensure_ascii=False, indent=2) + '\n')
                        print(f"Plan de relieve guardado en {args.plan}")
                        return 0
                    return run_photo_pipeline(args, images, seed, binp, tmpdir, default_outputs)
                if binp is None and not plan_only:
                    raise DesignError(
                        "no se encontró el binario MapForge. Compílalo con "
                        "`cargo build --release --manifest-path mapforge/Cargo.toml` o indica MAPFORGE_BIN"
                    )
                plan = offline_plan(text, images, args, seed, binp)
                used_provider = 'offline'

            if plan_only:
                write_text_atomic(args.plan, json.dumps(plan, ensure_ascii=False, indent=2) + '\n')
                print(f"Plan IA guardado en {args.plan} — {plan['name']} ({plan['kind']} "
                      f"{plan['width']}×{plan['depth']}×{plan['height']}, proveedor: {used_provider})")
                return 0

            if default_outputs:
                slug = slugify(plan['name'])
                args.out = slug + '.mcworld'
                args.preview = slug + '.png'

            if binp is None:
                raise DesignError(
                    "no se encontró el binario MapForge. Compílalo con "
                    "`cargo build --release --manifest-path mapforge/Cargo.toml` o indica MAPFORGE_BIN"
                )
            struct_path = args.structure
            temp_struct = None
            if args.server_dir and not struct_path:
                temp_struct = tmpdir / (slugify(plan['name']) + '.mcstruct')
                struct_path = str(temp_struct)

            plan_path = tmpdir / 'plan.json'
            plan_path.write_text(json.dumps(plan, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
            if args.plan:
                write_text_atomic(args.plan, json.dumps(plan, ensure_ascii=False, indent=2) + '\n')

            cmd = ['design', str(plan_path), '--name', plan['name'], '--seed', str(plan['seed'])]
            if args.out:
                cmd += ['--out', args.out]
            elif args.map:
                cmd += ['--into', args.map]
            if struct_path:
                cmd += ['--structure', str(struct_path)]
            if args.obj:
                cmd += ['--obj', args.obj]
            if args.preview:
                cmd += ['--preview', args.preview,
                        '--preview-width', str(args.render_width),
                        '--preview-height', str(args.render_height),
                        '--yaw', str(args.yaw), '--pitch', str(args.pitch)]
            if args.at and (args.out or args.map):
                cmd += ['--at', args.at]
            if not args.quiet:
                print(f"[IA] proveedor: {used_provider} · plan: {plan['name']} "
                      f"({plan['kind']} {plan['width']}×{plan['depth']}×{plan['height']})", file=sys.stderr)
            run_mapforge(binp, cmd)

            if args.plan:
                print(f"Plan guardado en {args.plan}")
            if args.server_dir:
                copy_to_server_dir(struct_path, args.server_dir, plan['name'],
                                   (plan['width'], plan['height'], plan['depth']), args)
            if not args.quiet:
                used = ', '.join(filter(None, [
                    f"mapa {args.out}" if args.out else None,
                    f"insertado en {args.map}" if args.map else None,
                    f"estructura {args.structure}" if args.structure else None,
                    f"malla {args.obj} (+ .mtl)" if args.obj else None,
                    f"preview {args.preview}" if args.preview else None,
                    f"plan {args.plan}" if args.plan else None,
                ]))
                print(f"Listo: '{plan['name']}' — {used}")
            return 0
        finally:
            tmp_ctx.cleanup()
    except DesignError as e:
        print(f"Error: {e}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("Interrumpido.", file=sys.stderr)
        return 130


if __name__ == '__main__':
    sys.exit(main())
