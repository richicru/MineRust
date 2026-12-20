#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Tests de MapForge AI Design (solo biblioteca estándar de Python).

Incluye pruebas puras del planificador/paletas, pruebas de proveedores de IA
contra servidores HTTP simulados (Ollama y OpenAI-compatible) y pruebas de
integración con el binario MapForge si está compilado.
"""

from __future__ import annotations

import base64
import contextlib
import io
import json
import os
import struct
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ai_design as ai

PNG_1X1 = base64.b64decode(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='
)


def run_ai(argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = ai.main(argv)
    return code, out.getvalue(), err.getvalue()


class MockAIServer:
    """Servidor HTTP local mínimo para simular Ollama/OpenAI."""

    def __init__(self, handler):
        self.handler = handler
        self.requests = []
        self.lock = threading.Lock()
        outer = self

        class H(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def _handle(self, method):
                n = int(self.headers.get('Content-Length') or 0)
                raw = self.rfile.read(n) if n else b''
                try:
                    body = json.loads(raw.decode('utf-8')) if raw else None
                except Exception:
                    body = raw
                req = {
                    'method': method,
                    'path': self.path,
                    'headers': {k.lower(): v for k, v in self.headers.items()},
                    'body': body,
                }
                with outer.lock:
                    outer.requests.append(req)
                status, payload = outer.handler(req)
                data = json.dumps(payload).encode('utf-8')
                self.send_response(status)
                self.send_header('Content-Type', 'application/json')
                self.send_header('Content-Length', str(len(data)))
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                self._handle('GET')

            def do_POST(self):
                self._handle('POST')

        self.httpd = ThreadingHTTPServer(('127.0.0.1', 0), H)
        self.url = f'http://127.0.0.1:{self.httpd.server_address[1]}'
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()

    def close(self):
        self.httpd.shutdown()
        self.httpd.server_close()
        self.thread.join(timeout=3)


class PlanificadorTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='ai_design_test_')
        self.dir = Path(self.tmp.name)
        self.args = ai.build_parser().parse_args([])

    def tearDown(self):
        self.tmp.cleanup()

    def test_bloques_alias_y_plan_offline_castillo(self):
        self.assertEqual(ai.resolve_block('Stone Brick'), 109)
        self.assertEqual(ai.resolve_block('mossystonebrick'), 193)
        self.assertIsNone(ai.resolve_block('bloque_inventado_xyz'))
        self.assertEqual(ai.resolve_block('170'), 170)
        self.assertEqual(ai.fold_text('ÁRBOL GÓTICO'), 'arbol gotico')
        self.assertEqual(ai.canonical_kind('¡Castillo!'), 'castle')
        self.assertEqual(ai.canonical_kind('nave espacial'), 'spaceship')

        text = ('Castillo medieval GIGANTE con torres, almenas y banderas rojas '
                'de 32x30x40 y foso')
        args = ai.build_parser().parse_args(['--size', '96', '--max-height', '100'])
        plan = ai.offline_plan(text, [], args, 123, None)
        self.assertEqual(plan['kind'], 'castle')
        self.assertEqual((plan['width'], plan['depth'], plan['height']), (32, 30, 40))
        self.assertEqual(plan['seed'], 123)
        self.assertIn('medieval', plan['style'])
        self.assertIn('torres', plan['features'])
        self.assertIn('almenas', plan['features'])
        self.assertIn('foso', plan['features'])
        self.assertEqual(plan['palette']['accent'], 180)
        self.assertEqual(plan['palette']['wall'], 109)
        # Determinismo del nombre y del plan.
        plan2 = ai.offline_plan(text, [], args, 123, None)
        self.assertEqual(plan, plan2)

    def test_rasgos_negativos_y_dimensiones(self):
        args = ai.build_parser().parse_args(['--size', '80', '--max-height', '90'])
        text = 'casa de madera con jardín, chimenea y sin banderas de 120x100x130'
        plan = ai.offline_plan(text, [], args, 7, None)
        self.assertEqual(plan['kind'], 'house')
        self.assertEqual(plan['palette']['wall'], 5)
        self.assertEqual(plan['palette']['wall2'], 6)
        # Las dimensiones se recortan proporcionalmente a --size y --max-height.
        self.assertLessEqual(max(plan['width'], plan['depth']), 80)
        self.assertLessEqual(plan['height'], 90)
        self.assertIn('jardin', plan['features'])
        self.assertIn('chimenea', plan['features'])
        self.assertIn('sin_bandera', plan['features'])
        self.assertNotIn('banderas', plan['features'])

    def test_tipos_por_palabras_clave_y_colores(self):
        cases = {
            'un faro rojo y blanco en el acantilado': 'lighthouse',
            'iglesia gótica con aguja': 'church',
            'casa del árbol para niños': 'tree',
            'rascacielos moderno de cristal': 'skyscraper',
            'nave espacial con cohetes': 'spaceship',
            'barco pirata con velas': 'ship',
            'puente de piedra sobre un río': 'bridge',
            'fuente de la plaza': 'fountain',
            'robot gigante azul': 'robot',
            'arena romana / coliseo': 'arena',
            'invernadero con flores': 'greenhouse',
            'observatorio con cúpula': 'observatory',
            'muralla defensiva de piedra': 'wall',
        }
        for text, expected in cases.items():
            plan = ai.offline_plan(text, [], self.args, 1, None)
            self.assertEqual(plan['kind'], expected, text)
        # Tejado rojo explícito.
        p = ai.offline_plan('casa con tejado rojo y pared blanca', [], self.args, 1, None)
        self.assertEqual(p['palette']['roof'], 180)
        self.assertEqual(p['palette']['wall'], 20)
        # Estilo moderno cambia paleta por defecto.
        p2 = ai.offline_plan('casa moderna minimalista', [], self.args, 1, None)
        self.assertEqual(p2['palette']['wall'], 174)
        # Estilo egipcio.
        p3 = ai.offline_plan('templo egipcio con obeliscos', [], self.args, 1, None)
        self.assertEqual(p3['palette']['wall'], 182)
        self.assertIn('obelisco', p3['features'])

    def test_normalizar_plan_ia_y_json_con_markdown(self):
        raw = ai.extract_json_object('```json\n{"tipo":"castillo","ancho":120,"profundidad":80,'
                                     '"altura":60,"paleta":{"pared":"Stone Brick","acento":"red_wool",'
                                     '"tejado":"Bricks"},"rasgos":["torres","banderas"]}\n```')
        args = ai.build_parser().parse_args(['--size', '96', '--name', 'Mi Castillo IA'])
        plan = ai.normalize_plan(raw, args, 55, 'castillo', None)
        self.assertEqual(plan['name'], 'Mi Castillo IA')
        self.assertEqual(plan['kind'], 'castle')
        self.assertLessEqual(plan['width'], 96)
        self.assertLessEqual(plan['depth'], 96)
        self.assertEqual(plan['height'], 60)
        self.assertEqual(plan['palette']['wall'], 109)
        self.assertEqual(plan['palette']['accent'], 180)
        self.assertEqual(plan['palette']['roof'], 186)
        self.assertEqual(plan['seed'], 55)
        self.assertIn('torres', plan['features'])
        with self.assertRaises(ai.DesignError):
            ai.extract_json_object('sin ningun json')

    def test_plan_solo_no_necesita_binario(self):
        out = self.dir / 'plan.json'
        code, so, se = run_ai([
            '--provider', 'offline', '--text', 'torre medieval roja',
            '--plan', str(out), '--quiet',
        ])
        self.assertEqual(code, 0, se)
        self.assertTrue(out.is_file())
        plan = json.loads(out.read_text(encoding='utf-8'))
        self.assertEqual(plan['kind'], 'tower')
        self.assertEqual(plan['palette']['accent'], 180)

    def test_fallback_offline_y_strict_ai(self):
        out = self.dir / 'fallback.json'
        code, so, se = run_ai([
            '--provider', 'ollama', '--ollama-url', 'http://127.0.0.1:9',
            '--timeout', '0.4', '--text', 'faro', '--plan', str(out), '--quiet',
        ])
        self.assertEqual(code, 0, se)
        self.assertIn('Aviso', se)
        plan = json.loads(out.read_text(encoding='utf-8'))
        self.assertEqual(plan['kind'], 'lighthouse')
        out2 = self.dir / 'strict.json'
        code, so, se = run_ai([
            '--provider', 'ollama', '--ollama-url', 'http://127.0.0.1:9',
            '--timeout', '0.4', '--text', 'faro', '--plan', str(out2), '--strict-ai',
        ])
        self.assertNotEqual(code, 0)
        self.assertFalse(out2.exists())


class ProveedoresMockTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='ai_design_http_')
        self.dir = Path(self.tmp.name)
        self.png = self.dir / 'ref.png'
        self.png.write_bytes(PNG_1X1)
        self.ai_plan = {
            'name': 'Palacio de las Nubes',
            'kind': 'palace',
            'style': 'clásico',
            'width': 140, 'depth': 30, 'height': 40,
            'palette': {
                'wall': 'Sandstone', 'wall2': 109, 'roof': 'Bricks',
                'accent': 'Yellow Wool', 'trim': 1, 'floor': 'Sandstone',
                'glass': 'Glass', 'light': 'Glowstone', 'wood': 'Oak Planks',
                'base': 'Cobblestone',
            },
            'features': ['torres', 'columnas', 'cúpula', 'jardín'],
        }
        self.models = [
            {'name': 'texto-mini:1b', 'size': 10, 'capabilities': ['completion']},
            {'name': 'vision-grande:12b', 'size': 900, 'capabilities': ['completion', 'vision']},
            {'name': 'vision-pequena:7b', 'size': 500, 'capabilities': ['completion', 'vision', 'thinking']},
        ]

    def tearDown(self):
        self.tmp.cleanup()

    def test_ollama_selecciona_modelo_vision_envia_imagen_y_normaliza(self):
        def handler(req):
            if req['method'] == 'GET' and req['path'] == '/api/tags':
                return 200, {'models': self.models}
            if req['method'] == 'POST' and req['path'] == '/api/chat':
                return 200, {'message': {'role': 'assistant', 'content': json.dumps(self.ai_plan)}}
            return 404, {'error': 'no'}

        srv = MockAIServer(handler)
        try:
            out = self.dir / 'ollama.plan.json'
            code, so, se = run_ai([
                '--provider', 'ollama', '--ollama-url', srv.url,
                '--text', 'un palacio con cúpula dorada', '--image', str(self.png),
                '--plan', str(out), '--size', '96', '--max-height', '100', '--quiet',
            ])
            self.assertEqual(code, 0, se)
            self.assertTrue(out.is_file(), se)
            plan = json.loads(out.read_text(encoding='utf-8'))
            self.assertEqual(plan['kind'], 'palace')
            self.assertEqual(plan['name'], 'Palacio de las Nubes')
            self.assertLessEqual(plan['width'], 96)
            self.assertGreaterEqual(plan['depth'], 10)
            self.assertLessEqual(plan['depth'], 30)
            self.assertEqual(plan['height'], 40)
            self.assertEqual(plan['palette']['accent'], 170)
            self.assertEqual(plan['palette']['floor'], 182)
            self.assertIn('torres', plan['features'])
            self.assertIn('columnas', plan['features'])
            chats = [r for r in srv.requests if r['path'] == '/api/chat']
            self.assertEqual(len(chats), 1)
            body = chats[0]['body']
            self.assertEqual(body['model'], 'vision-pequena:7b')
            self.assertEqual(body['format'], 'json')
            self.assertIs(body.get('think'), False)
            user = body['messages'][1]
            self.assertEqual(len(user['images']), 1)
            self.assertEqual(base64.b64decode(user['images'][0]), PNG_1X1)
            self.assertIn('imagen', user['content'].lower())
            self.assertIn('vision-pequena:7b', se)
        finally:
            srv.close()

    def test_ollama_respuesta_invalida_cae_a_offline_salvo_strict(self):
        def handler(req):
            if req['method'] == 'GET' and req['path'] == '/api/tags':
                return 200, {'models': self.models[:1]}
            if req['method'] == 'POST' and req['path'] == '/api/chat':
                return 200, {'message': {'role': 'assistant', 'content': 'esto no es json'}}
            return 404, {}

        srv = MockAIServer(handler)
        try:
            out = self.dir / 'malo.json'
            code, so, se = run_ai([
                '--provider', 'ollama', '--ollama-url', srv.url, '--model', 'texto-mini:1b',
                '--text', 'una torre', '--plan', str(out), '--quiet',
            ])
            self.assertEqual(code, 0, se)
            self.assertIn('Aviso', se)
            plan = json.loads(out.read_text(encoding='utf-8'))
            self.assertEqual(plan['kind'], 'tower')
            out2 = self.dir / 'malo2.json'
            code, so, se = run_ai([
                '--provider', 'ollama', '--ollama-url', srv.url, '--model', 'texto-mini:1b',
                '--text', 'una torre', '--plan', str(out2), '--strict-ai',
            ])
            self.assertNotEqual(code, 0)
            self.assertFalse(out2.exists())
        finally:
            srv.close()

    def test_openai_compatible_imagen_reintento_sin_response_format(self):
        state = {'chat_calls': 0}

        def handler(req):
            if req['method'] == 'POST' and req['path'] == '/v1/chat/completions':
                state['chat_calls'] += 1
                if state['chat_calls'] == 1:
                    return 400, {'error': 'response_format unsupported'}
                content = '```json\n' + json.dumps(self.ai_plan) + '\n```'
                return 200, {'choices': [{'message': {'role': 'assistant', 'content': content}}]}
            return 404, {}

        srv = MockAIServer(handler)
        try:
            out = self.dir / 'openai.plan.json'
            code, so, se = run_ai([
                '--provider', 'openai', '--base-url', srv.url + '/v1',
                '--api-key', 'clave-de-prueba', '--model', 'modelo-prueba',
                '--text', 'un palacio', '--image', str(self.png),
                '--plan', str(out), '--quiet',
            ])
            self.assertEqual(code, 0, se)
            self.assertEqual(state['chat_calls'], 2)
            plan = json.loads(out.read_text(encoding='utf-8'))
            self.assertEqual(plan['kind'], 'palace')
            posts = [r for r in srv.requests if r['path'] == '/v1/chat/completions']
            self.assertEqual(len(posts), 2)
            self.assertEqual(posts[0]['headers'].get('authorization'), 'Bearer clave-de-prueba')
            self.assertIn('response_format', posts[0]['body'])
            self.assertNotIn('response_format', posts[1]['body'])
            content = posts[1]['body']['messages'][1]['content']
            self.assertIsInstance(content, list)
            self.assertEqual(content[0]['type'], 'text')
            self.assertEqual(content[1]['type'], 'image_url')
            self.assertTrue(content[1]['image_url']['url'].startswith('data:image/png;base64,'))
            self.assertEqual(posts[1]['body']['model'], 'modelo-prueba')
        finally:
            srv.close()


class BinarioIntegracionTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binp = ai.find_mapforge_binary()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='ai_design_bin_')
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def _require_bin(self):
        if not self.binp:
            self.skipTest('MapForge no compilado (cargo build --manifest-path mapforge/Cargo.toml)')

    def test_offline_castillo_genera_mapa_estructura_obj_render_y_servidor(self):
        self._require_bin()
        out_world = self.dir / 'castillo.mcworld'
        out_struct = self.dir / 'castillo.mcstruct'
        out_obj = self.dir / 'castillo.obj'
        out_png = self.dir / 'castillo.png'
        out_plan = self.dir / 'castillo.plan.json'
        srv_dir = self.dir / 'estructuras'
        code, so, se = run_ai([
            '--provider', 'offline', '--quiet',
            '--text', 'castillo medieval con torres y banderas de 32x32x40',
            '--out', str(out_world), '--structure', str(out_struct),
            '--obj', str(out_obj), '--preview', str(out_png),
            '--plan', str(out_plan), '--server-dir', str(srv_dir),
            '--server-center', '96,96', '--render-width', '160', '--render-height', '120',
        ])
        self.assertEqual(code, 0, se)
        for p in (out_world, out_struct, out_obj, out_obj.with_suffix('.mtl'), out_png, out_plan):
            self.assertTrue(p.is_file() and p.stat().st_size > 0, f'falta {p}')
        plan = json.loads(out_plan.read_text(encoding='utf-8'))
        self.assertEqual(plan['kind'], 'castle')
        self.assertEqual((plan['width'], plan['depth'], plan['height']), (32, 32, 40))
        raw_world = out_world.read_bytes()
        self.assertEqual(raw_world[:4], b'MCBS')
        self.assertEqual(struct.unpack_from('<I', raw_world, 4)[0], 26)
        self.assertEqual(ai.read_mcstruct_dims(out_struct), (32, 40, 32))
        obj = out_obj.read_text(encoding='utf-8')
        self.assertIn('mtllib castillo.mtl', obj)
        self.assertIn('\nv ', obj)
        self.assertIn('\nf ', obj)
        self.assertIn('newmtl block_', out_obj.with_suffix('.mtl').read_text(encoding='utf-8'))
        self.assertEqual(out_png.read_bytes()[:8], b'\x89PNG\r\n\x1a\n')
        # Estructura copiada al directorio de servidor + comandos de colocación viva.
        dest = srv_dir / 'castillo_medieval.mcstruct'
        self.assertTrue(dest.is_file())
        self.assertEqual(ai.read_mcstruct_dims(dest), (32, 40, 32))
        self.assertIn('place castillo_medieval.mcstruct 80 80', so)
        self.assertIn('/place castillo_medieval.mcstruct 80 80', so)
        # El mapa generado es válido para MapForge.
        proc = subprocess.run([self.binp, 'info', str(out_world)], text=True, capture_output=True)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn('Formato MCBS v26', proc.stdout)

    def test_imagen_sin_texto_usa_relieve_3d(self):
        self._require_bin()
        ppm = self.dir / 'foto.ppm'
        w, h = 18, 12
        buf = bytearray()
        for y in range(h):
            for x in range(w):
                if y < 4:
                    buf += bytes((80, 140, 220))
                elif y < 8:
                    buf += bytes((150, 150, 140))
                else:
                    buf += bytes((180, 50, 40))
        ppm.write_bytes(f'P6\n{w} {h}\n255\n'.encode() + buf)
        st = self.dir / 'relieve.mcstruct'
        png = self.dir / 'relieve.png'
        obj = self.dir / 'relieve.obj'
        plan = self.dir / 'relieve.plan.json'
        code, so, se = run_ai([
            '--provider', 'offline', '--quiet', '--image', str(ppm),
            '--structure', str(st), '--preview', str(png), '--obj', str(obj),
            '--plan', str(plan), '--image-width', '28', '--image-height', '24',
            '--image-depth', '3', '--render-width', '160', '--render-height', '120',
        ])
        self.assertEqual(code, 0, se)
        for p in (st, png, obj, obj.with_suffix('.mtl'), plan):
            self.assertTrue(p.is_file() and p.stat().st_size > 0, f'falta {p}')
        meta = json.loads(plan.read_text(encoding='utf-8'))
        self.assertEqual(meta['pipeline'], 'photo-relief')
        sx, sy, sz = ai.read_mcstruct_dims(st)
        self.assertGreater(sx, 5)
        self.assertGreater(sy, 4)
        self.assertGreater(sz, 1)
        self.assertEqual(png.read_bytes()[:8], b'\x89PNG\r\n\x1a\n')

    def test_texto_mas_imagen_offline_combina_plan_y_paleta(self):
        self._require_bin()
        ppm = self.dir / 'casa.ppm'
        w, h = 16, 12
        buf = bytearray()
        for y in range(h):
            for x in range(w):
                buf += bytes((90, 160, 90)) if y < 4 else bytes((160, 60, 50))
        ppm.write_bytes(f'P6\n{w} {h}\n255\n'.encode() + buf)
        out_plan = self.dir / 'casa.plan.json'
        st = self.dir / 'casa.mcstruct'
        code, so, se = run_ai([
            '--provider', 'offline', '--quiet', '--image', str(ppm),
            '--text', 'casa de campo con jardín y chimenea',
            '--plan', str(out_plan), '--structure', str(st),
        ])
        self.assertEqual(code, 0, se)
        plan = json.loads(out_plan.read_text(encoding='utf-8'))
        self.assertEqual(plan['kind'], 'house')
        self.assertIn('jardin', plan['features'])
        self.assertIn('chimenea', plan['features'])
        self.assertTrue(st.is_file())
        self.assertEqual(plan['palette']['glass'], 10)

    def test_plan_ia_simulado_llega_a_construccion(self):
        self._require_bin()
        plan = {
            'name': 'Faro de Prueba', 'kind': 'lighthouse', 'style': 'marítimo',
            'width': 20, 'depth': 20, 'height': 38,
            'palette': {'wall': 'White Wool', 'wall2': 174, 'roof': 186,
                        'accent': 'Red Wool', 'trim': 181, 'floor': 4,
                        'glass': 10, 'light': 104, 'wood': 5, 'base': 4},
            'features': ['luz', 'galería'],
        }

        def handler(req):
            if req['method'] == 'GET' and req['path'] == '/api/tags':
                return 200, {'models': [{'name': 'modelo-mock:3b', 'size': 100,
                                          'capabilities': ['completion']}]}
            if req['method'] == 'POST' and req['path'] == '/api/chat':
                return 200, {'message': {'role': 'assistant', 'content': json.dumps(plan)}}
            return 404, {}

        srv = MockAIServer(handler)
        try:
            out_st = self.dir / 'faro.mcstruct'
            out_png = self.dir / 'faro.png'
            out_plan = self.dir / 'faro.plan.json'
            code, so, se = run_ai([
                '--provider', 'ollama', '--ollama-url', srv.url,
                '--text', 'un faro con galería', '--structure', str(out_st),
                '--preview', str(out_png), '--plan', str(out_plan),
                '--render-width', '160', '--render-height', '120', '--quiet',
            ])
            self.assertEqual(code, 0, se)
            self.assertTrue(out_st.is_file() and out_png.is_file() and out_plan.is_file())
            self.assertEqual(ai.read_mcstruct_dims(out_st), (20, 38, 20))
            saved = json.loads(out_plan.read_text(encoding='utf-8'))
            self.assertEqual(saved['name'], 'Faro de Prueba')
            self.assertEqual(saved['palette']['wall'], 20)
            self.assertIn('modelo-mock', se)
        finally:
            srv.close()


if __name__ == '__main__':
    unittest.main(verbosity=2)
