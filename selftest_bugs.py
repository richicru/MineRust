#!/usr/bin/env python3
"""Auto-test de los bugs #1 (brazo en primera persona + golpeo) y #2 (los
drops NO persiguen: yacen donde caen y se recogen por contacto).

Lanza el juego en modo IA bajo Xvfb :95 (MC_NO_GRAB=1), lo pilota con
comandos de stdin + eventos reales de ratón (xdotool) y verifica:

  1. El brazo se dibuja en la esquina inferior-DERECHA en reposo (y no
     aparece en el cuadrante superior-izquierdo).
  2. Mantener el clic para minar produce el golpeo CONTINUO (el brazo se
     mueve respecto a la pose de reposo — píxeles) y rompe el bloque.
  3. Alcance de recogida (17-dic-2026): el drop que cae en la celda
     adyacente (hueco del bloque roto) se recoge automáticamente sin
     tener que pisarlo; el drop no se mueve (sin imán).
  4. La espada en la mano se dibuja (modelo 3D en el puño; misma vista
     horizontal antes/después para que el diff valga).
  5. El clic REAL activa el golpeo de forma determinista (STATE.swing > 0
     con el botón mantenido; decae a 0 al soltar).
  6. `mob hurt` mata el cerdo: suelta su drop.
  7. Color REAL del drop de cerdo (el usuario creía ver "bloques
     naranjas"): se mide el sprite ROSADO con PIL barrido de pitch.
  8. El bloque de piedra en la mano se dibuja (cubo 3D gris en el puño).
  9. Bug #4 (flores/bloques con textura transparente): delante de una
     pared de piedra se colocan flores y hierba alta (quads en cruz con
     texels transparentes). Los texels con alfa 0 NO deben escribir
     profundidad ni ocultar la pared dibujada después (antes el cielo
     asomaba en la silueta del quad; el fallo dependía de la dirección de
     la cámara). Se comprueba por píxeles: 0 px de cielo dentro de la
     pared con las flores puestas, las flores se dibujan (rojo/verde) y
     el diff con/sin flores se limita a los píxeles de las plantas.

El cursor (#3) se verifica por código: `show_mouse(!Playing)` en el bucle.
"""
import json
import math
import os
import re
import subprocess
import threading
import time

from PIL import Image

DISPLAY = ":95"
os.environ["DISPLAY"] = DISPLAY
HERE = os.path.dirname(os.path.abspath(__file__))
os.chdir(HERE)

results = []


def check(name, ok, detail=""):
    results.append((name, bool(ok), detail))
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + (f" — {detail}" if detail else ""),
          flush=True)


# Tonos de piel del brazo: (247,181,140) × sombreado {1.0 .88 .76 .66 .60 .48}
SKINS = [(247, 181, 140), (218, 159, 123), (188, 138, 106),
         (163, 119, 92), (148, 109, 84), (119, 87, 67)]
# Caja del puño (vista horizontal): el brazo/puño cae en NDC ~(0.35,-0.5)
# -> pantalla ~(865,540); el quad del ítem (~0.36 bloques a ~1.1) mide
# ~160 px. Verificado con dbg: la caja contiene píxeles de piel.
FIST_BOX = (770, 440, 1010, 680)


def near(px, palette, tol=10):
    return any(abs(px[0] - s[0]) < tol and abs(px[1] - s[1]) < tol
               and abs(px[2] - s[2]) < tol for s in palette)


def quadrant_points(path, palette, quad="rb", step=2, tol=10):
    """Puntos del cuadrante (1º char l/r = izq/der, 2º t/b = arriba/abajo)
    cuyo píxel matchea la paleta."""
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()
    x0, x1 = (w // 2, w) if quad[0] == "r" else (0, w // 2)
    y0, y1 = (h // 2, h) if quad[1] == "b" else (0, h // 2)
    pts = []
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            if near(px[x, y], palette, tol):
                pts.append((x, y))
    return pts


def centroid(pts):
    if not pts:
        return None
    n = len(pts)
    return (sum(p[0] for p in pts) / n, sum(p[1] for p in pts) / n)


def diff_count(a, b, region=None, step=2, thresh=24):
    ia = Image.open(a).convert("RGB")
    ib = Image.open(b).convert("RGB")
    w, h = ia.size
    pa, pb = ia.load(), ib.load()
    x0, y0, x1, y1 = region or (0, 0, w, h)
    n = 0
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            q, r = pa[x, y], pb[x, y]
            if abs(q[0] - r[0]) + abs(q[1] - r[1]) + abs(q[2] - r[2]) > thresh:
                n += 1
    return n


def diff_centroid(a, b, region=None, step=2, thresh=24):
    ia = Image.open(a).convert("RGB")
    ib = Image.open(b).convert("RGB")
    w, h = ia.size
    pa, pb = ia.load(), ib.load()
    x0, y0, x1, y1 = region or (0, 0, w, h)
    pts = []
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            q, r = pa[x, y], pb[x, y]
            if abs(q[0] - r[0]) + abs(q[1] - r[1]) + abs(q[2] - r[2]) > thresh:
                pts.append((x, y))
    return centroid(pts), len(pts)


def grayish_count(path, region=None, step=1):
    """Píxeles 'gris piedra': r≈g≈b con 50 <= r <= 150 (ruido del tile)."""
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()
    x0, y0, x1, y1 = region or (0, 0, w, h)
    n = 0
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            r, g, b = px[x, y]
            if max(r, g, b) - min(r, g, b) < 14 and 50 <= r <= 150:
                n += 1
    return n


def region_color_count(path, target, tol=22, region=None, step=2):
    """Píxeles de una región cuyo RGB cae a menos de `tol` de `target`."""
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()
    x0, y0, x1, y1 = region or (0, 0, w, h)
    n = 0
    for y in range(y0, y1, step):
        for x in range(x0, x1, step):
            p = px[x, y]
            if all(abs(p[k] - target[k]) < tol for k in range(3)):
                n += 1
    return n


def find_color(path, target, tol=22, step=2):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()
    pts = []
    for y in range(0, h, step):
        for x in range(0, w, step):
            p = px[x, y]
            if abs(p[0] - target[0]) < tol and abs(p[1] - target[1]) < tol \
                    and abs(p[2] - target[2]) < tol:
                pts.append((x, y, p))
    return pts


# ---------------------------------------------------------------- Xvfb+juego
xvfb = subprocess.Popen(["Xvfb", DISPLAY, "-screen", "0", "1280x720x24"],
                        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(1.5)

env = dict(os.environ, MC_AI="1", MC_NO_GRAB="1")
game = subprocess.Popen(["./target/debug/minecraft-basico"],
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=subprocess.STDOUT, text=True, env=env, cwd=HERE)

lines = []


def reader():
    for l in game.stdout:
        lines.append(l.rstrip("\n"))


threading.Thread(target=reader, daemon=True).start()


def wait_line(prefix, timeout=20.0):
    t0 = time.time()
    while time.time() - t0 < timeout:
        for i, l in enumerate(lines):
            if l.startswith(prefix):
                del lines[:i + 1]
                return l
        time.sleep(0.05)
    return None


def send(*args):
    game.stdin.write(" ".join(str(a) for a in args) + "\n")
    game.stdin.flush()


def xdo(*args):
    subprocess.run(["xdotool"] + list(args), check=False,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def shot(path, timeout=10.0):
    if os.path.exists(path):
        os.remove(path)
    send("screenshot", path)
    wait_line("AI> SHOT")
    t0 = time.time()
    while not os.path.exists(path) and time.time() - t0 < timeout:
        time.sleep(0.05)
    time.sleep(0.25)  # dejar terminar la escritura del PNG
    return os.path.exists(path)


def state():
    send("state")
    l = wait_line("AI> STATE")
    if l is None:
        return None
    return json.loads(l[len("AI> STATE "):])


def look_at(yaw_deg, pitch_deg):
    send("yaw", round(yaw_deg, 2))
    wait_line("AI> OK yaw")
    send("pitch", round(pitch_deg, 2))
    wait_line("AI> OK pitch")


def aim_at(ex, ey, ez, tx, ty, tz):
    dx, dy, dz = tx - ex, ty - ey, tz - ez
    look_at(math.degrees(math.atan2(dx, -dz)),
             math.degrees(math.atan2(dy, math.hypot(dx, dz))))


try:
    # --- Arranque y entrada al mundo ---
    ready = wait_line("[spawn]", timeout=120)
    check("el juego arranca bajo Xvfb en modo IA", ready is not None)
    if ready is None:
        raise SystemExit(1)
    send("menu", "play")
    wait_line("AI> OK menu play")
    send("frames", "40")
    wait_line("AI> FRAMES OK", timeout=15)
    st = state()
    check("entrado al mundo en supervivencia", st is not None
          and st.get("screen") == "playing" and st.get("mode") == "survival",
          f"pos=({st['x']:.1f},{st['y']:.1f},{st['z']:.1f})" if st else "")
    px, py, pz = st["x"], st["y"], st["z"]

    # --- 1) Brazo en reposo (esquina inferior-DERECHA) ---
    look_at(0.0, 0.0)
    time.sleep(0.3)
    shot("st_01_spawn.png")
    idle = quadrant_points("st_01_spawn.png", SKINS, "rb")
    c_idle = centroid(idle)
    check("el brazo se dibuja en la esquina inferior-derecha (reposo)",
          len(idle) > 250, f"{len(idle)} px de piel, centroide={c_idle}")
    tl = quadrant_points("st_01_spawn.png", SKINS, "lt", step=4)
    check("no hay brazo en el cuadrante superior-izquierdo", len(tl) < 40,
          f"{len(tl)} px")

    # --- 2) Minado REAL con golpeo continuo ---
    # Apuntar a la celda de suelo diagonal-adelante (~1.8 al jugador): con
    # el viejo imán (ATTRACT_DIST 2.2) el drop habría sido recogido.
    ex, ey, ez = px, py + 1.62, pz
    aim_at(ex, ey, ez,
           math.floor(px) + 0.5, py - 0.5, math.floor(pz) - 1 + 0.5)
    st = state()
    check("la vista apunta a un bloque romible (looking != null)",
          st is not None and st.get("looking") is not None,
          str(st.get("looking")) if st else "")

    xdo("mousedown", "1")          # clic izquierdo REAL mantenido
    time.sleep(0.15)
    shot("st_02_swing.png")        # el brazo debe estar en pleno golpeo
    time.sleep(0.25)
    shot("st_02b_swing.png")       # fase distinta del golpeo continuo
    xdo("mouseup", "1")
    # El golpeo continuo cicla cada 0.26 s: basta con que UNA de las dos
    # capturas (fases ~opuestas) se aleje de la pose de reposo.
    cs = [centroid(quadrant_points(p, SKINS, "rb"))
          for p in ("st_02_swing.png", "st_02b_swing.png")]
    moved = (c_idle is not None
             and any(c is not None and math.dist(c_idle, c) > 12.0 for c in cs))
    check("mantener el clic minado produce el golpeo del brazo (se mueve)",
          moved, f"reposo={c_idle} golpeos={cs}")
    # Esperar a que el bloque se rompa (hierba/tierra a mano limpia ~1-2 s).
    time.sleep(2.5)
    # 17-dic-2026: el drop cae en la celda adyacente (el hueco del bloque
    # roto) y se recoge automáticamente desde ella; se comprueba que el
    # bloque soltó Dirt (recogida en inventario).
    send("assert_item_count", "dirt", "1")
    r_drop = wait_line("AI> PASS assert_item_count", timeout=10)
    check("el bloque minado se rompe y suelta un drop (recogido de la celda de al lado)",
          r_drop is not None, str(r_drop))

    # --- 3) Alcance de recogida (17-dic-2026, pedido del usuario) ---
    # El drop del bloque roto yace en la celda ADYACENTE (y en su hueco, un
    # bloque más abajo): ahora se recoge automáticamente desde ahí sin
    # tener que meterse en el hueco. El drop no es atraído (sigue sin
    # moverse); lo que cambió es el alcance de recogida (3×3 celdas).
    time.sleep(0.5)
    st = state()
    send("assert_item_count", "dirt", "1")
    r_dirt = wait_line("AI> PASS assert_item_count", timeout=10)
    check("el drop de la celda de al lado se recoge automáticamente (sin pisarlo)",
          r_dirt is not None
          and st is not None and st.get("drops", -1) == 0,
          f"{r_dirt} drops={st.get('drops') if st else '?'}")
    send("clear_inv")
    wait_line("AI> OK clear_inv")
    time.sleep(0.2)

    # --- 4) Espada en la mano (misma vista horizontal antes/después) ---
    look_at(0.0, 0.0)
    time.sleep(0.3)
    shot("st_04a_emptyhand.png")
    # OJO: el ítem se pasa como UN token normalizado (los nombres con
    # espacio se parten en palabras: "wooden_sword", no "Wooden Sword").
    send("give", "wooden_sword", 1)
    r_give = wait_line("AI> OK give", timeout=5) or wait_line("AI> ERR", timeout=2)
    check("give wooden_sword OK", r_give is not None and "OK" in r_give, str(r_give))
    xdo("keydown", "1")
    xdo("keyup", "1")
    time.sleep(0.3)
    st = state()
    check("la espada queda en la ranura seleccionada",
          st is not None and st.get("slot_item") == "Wooden Sword",
          f"slot_item={st.get('slot_item') if st else '?'}")
    shot("st_04b_sword.png")
    d_sword = diff_count("st_04a_emptyhand.png", "st_04b_sword.png",
                         region=FIST_BOX)
    # El arma en la mano es un sprite grande por delante del brazo
    # (corrección «armas enanas»): ~1590 px cambiados en la caja del puño
    # (con el quad antiguo de 0.36 oculto tras el brazo eran ~220 px).
    # Listón 800: si vuelve a encogerse/ocultarse, falla.
    check("la espada en la mano se dibuja GRANDE (sprite por delante del puño)",
          d_sword > 800, f"{d_sword} px cambiados en la caja del puño")

    # --- 5) Golpe REAL: STATE.swing determinista ---
    send("mob", "spawn", "Pig", round(px, 1), round(py, 1), round(pz - 2, 1))
    lp = wait_line("AI> OK mob spawn", timeout=10)
    pig_id = int(re.search(r"id=(\d+)", lp).group(1)) if lp else None
    check("cerdo spawned delante del jugador", pig_id is not None, str(lp))
    time.sleep(0.5)
    aim_at(px, py + 1.62, pz, px, py + 0.6, pz - 2.0)
    xdo("mousedown", "1")
    time.sleep(0.1)
    st = state()
    swing_hold = st.get("swing", 0.0) if st else -1.0
    xdo("mouseup", "1")
    time.sleep(0.7)
    st = state()
    swing_rest = st.get("swing", -1.0) if st else -1.0
    check("el clic REAL activa el golpeo (STATE.swing > 0) y decae a 0",
          swing_hold > 0.0 and swing_rest == 0.0,
          f"mantenido={swing_hold}, en reposo={swing_rest}")

    # --- 6) Matar el cerdo (determinista) y comprobar su drop ---
    if pig_id is not None:
        send("mob", "hurt", pig_id, 20)
        r = wait_line("AI> OK mob hurt", timeout=8)
        if r is None:
            r = wait_line("AI> ERR", timeout=2)
        check("mob hurt mata el cerdo", r is not None and "MURIÓ" in r, str(r))
    time.sleep(1.2)
    # El cerdo suelta 0-2 chuletas crudas (wiki Pig 2011): la tirada es
    # ALEATORIA, así que si salió 0 se matan más cerdos hasta que aparezca
    # una chuleta (máx. 8; P(todas 0) = (1/3)^8 ≈ 0.015%) — chequeo
    # determinista sin depender de la suerte.
    pork = 0
    for _ in range(8):
        send("drops")
        r_dr = wait_line("AI> DROPS", timeout=8)
        pork = (r_dr or "").count("Raw Porkchop")
        if pork > 0:
            break
        send("mob", "spawn", "Pig", round(px, 1), round(py, 1),
             round(pz - 2, 1))
        lp2 = wait_line("AI> OK mob spawn", timeout=10)
        m2 = re.search(r"id=(\d+)", lp2 or "")
        if m2 is None:
            break
        send("mob", "hurt", m2.group(1), "20")
        wait_line("AI> OK mob hurt", timeout=8)
        time.sleep(0.8)
    check("el cerdo muerto suelta su drop (Raw Porkchop, wiki Pig 2011)",
          pork > 0, f"{pork} entradas de Raw Porkchop en el suelo")
    st = state()
    n_after = st.get("drops", 0) if st else -1
    time.sleep(2.0)
    st = state()
    check("los drops del cerdo permanecen en el suelo (sin imán)",
          st is not None and st.get("drops", 0) == n_after,
          f"drops={st.get('drops') if st else '?'} tras 2 s")

    # --- 7) Color REAL del drop de cerdo (evidencia del bug 'naranja') ---
    # El cerdo DEAMBULA a su velocidad de wiki (Pig 2011: 0.25 b/t →
    # 5.0 m/s en el clon) y el clic REAL de la sección 5 lo golpea con
    # knockback (wiki: el golpe empuja al mob): MUERE LEJOS del spawn y
    # el drop cae DONDE MURIÓ (wiki Item (entity): los drops yacen donde
    # caen). El barrido fijo de pitch con yaw=0 era FRÁGIL (dependía de
    # la suerte del deambular): ahora se PARSEAA la posición del drop
    # del volcado DROPS y se APUNTA A ELLA (3 pitches alrededor para
    # cubrir el balanceo flotante, wiki Item (entity)).
    send("drops")
    r_dr2 = wait_line("AI> DROPS", timeout=8)
    mp7 = re.search(
        r"\((-?[\d.]+),(-?[\d.]+),(-?[\d.]+)\)\s*Raw Porkchop", r_dr2 or "")
    st7 = state()
    ex7 = st7["x"] if st7 else px
    ey7 = (st7["y"] if st7 else py) + 1.62
    ez7 = st7["z"] if st7 else pz
    best = (0, None)
    if mp7:
        dx7 = float(mp7.group(1)) - ex7
        dy7 = float(mp7.group(2)) - ey7
        dz7 = float(mp7.group(3)) - ez7
        base_yaw = math.degrees(math.atan2(dx7, -dz7))
        base_pitch = math.degrees(
            math.atan2(dy7, math.hypot(dx7, dz7)))
        for i, off in enumerate((-6.0, 0.0, 6.0)):
            look_at(base_yaw, base_pitch + off)
            time.sleep(0.15)
            p = f"st_07_pigdrop{i}.png"
            shot(p)
            pink = find_color(p, (226, 140, 140), tol=24, step=1)
            if len(pink) > best[0]:
                best = (len(pink), (p, base_pitch + off))
    pink = find_color(best[1][0], (226, 140, 140), tol=24, step=1) if best[1] else []
    orange = find_color(best[1][0], (255, 165, 0), tol=30, step=1) if best[1] else []
    check("el sprite del cerdo es ROSADO (226,140,140), no naranja",
          best[0] > 15 and best[0] > len(orange),
          f"rosado={best[0]} px (pitch {best[1][1] if best[1] else '?'}), "
          f"naranja={len(orange)} px")

    # --- 8) Bloque de piedra en la mano (cubo 3D gris) ---
    # Limpiar inventario antes: con el nuevo alcance de recogida, drops de
    # pruebas anteriores pueden haberse recogido en la hotbar.
    send("clear_inv")
    wait_line("AI> OK clear_inv")
    send("give", "Stone", 10)
    wait_line("AI> OK give")
    xdo("keydown", "1")
    xdo("keyup", "1")
    time.sleep(0.3)
    st = state()
    check("la piedra queda en la ranura seleccionada",
          st is not None and st.get("slot_item") == "Stone",
          f"slot_item={st.get('slot_item') if st else '?'}")
    shot("st_08_block.png")
    gray = grayish_count("st_08_block.png", region=FIST_BOX)
    d_block = diff_count("st_04b_sword.png", "st_08_block.png", region=FIST_BOX)
    check("el bloque en la mano se dibuja (cubo gris 3D en el puño)",
          gray > 400 and d_block > 300,
          f"{gray} px grises en la caja del puño, {d_block} px cambiados vs espada")

    # --- 9) Bug #4: flores / bloques con textura transparente ---
    # Arena flotante lejos del spawn: suelo de piedra en y=58, pared de
    # piedra en x=41 (y 59..63, z 33..48) y flores/hierba delante en
    # x=39..40. El jugador mira hacia +X (yaw 90): en el orden de mallado
    # del chunk (ly, lz, lx) la pared (x=41) se dibuja DESPUÉS de los
    # quads de las plantas (x=39..40). Sin alpha-test, los texels
    # transparentes de esos quads escribían profundidad y tapaban la
    # pared → huecos de cielo (color de fondo) con su silueta.
    # (y < 128 = WORLD_HEIGHT: fuera del mundo `set` devuelve SET ERR.)
    flores = [(39, 59, 40, "tall_grass"), (39, 59, 41, "rose"),
              (39, 59, 39, "dandelion"), (40, 59, 40, "tall_grass"),
              (40, 59, 41, "dandelion"), (40, 59, 39, "rose")]
    # Fase 24: flores y hierba alta se rompen si pierden el sustrato de
    # hierba/tierra (soporte 1.0) — el suelo bajo ellas es grass_block.
    suelo_flores = {(x, 58, z) for (x, _, z, _) in flores}
    arena = []
    for x in range(34, 44):
        for z in range(35, 47):
            arena.append((x, 58, z,
                          "grass_block" if (x, 58, z) in suelo_flores
                          else "stone"))
    for y in range(59, 64):
        for z in range(33, 49):
            arena.append((41, y, z, "stone"))
    arena += flores
    for (x, y, z, blk) in arena:
        send("set", x, y, z, blk)
    n_set = 0
    for _ in arena:
        if wait_line("AI> SET OK", timeout=30) is not None:
            n_set += 1
    check("bug #4: arena (suelo + pared + flores) construida con set",
          n_set == len(arena), f"{n_set}/{len(arena)}")
    send("tp", "38.5", "59.0", "40.5")
    wait_line("AI> OK tp")
    send("frames", "10")
    wait_line("AI> FRAMES OK", timeout=15)
    look_at(90.0, -25.0)
    send("frames", "6")
    wait_line("AI> FRAMES OK", timeout=15)
    shot("st_09_flores_pared.png")
    REG = (160, 100, 1120, 600)  # dentro de la pared (evita HUD/mano)
    SKY = (140, 199, 242)        # color de cielo/clear de fondo
    sky_con = region_color_count("st_09_flores_pared.png", SKY, tol=28,
                                 region=REG, step=2)
    red = region_color_count("st_09_flores_pared.png", (188, 40, 40), tol=70,
                             region=REG, step=2)
    green = region_color_count("st_09_flores_pared.png", (80, 190, 60), tol=95,
                               region=REG, step=2)
    check("bug #4: con flores delante de la pared NO hay huecos de cielo "
          "(los texels transparentes no escriben profundidad)",
          sky_con == 0, f"{sky_con} px de cielo en la pared")
    # Quitar las plantas: la pared queda limpia. El diff con/sin flores
    # debe ser SOLO los píxeles de las plantas (si los quads transparentes
    # ocultaran la pared, el diff incluiría toda su silueta).
    for (x, y, z, _) in flores:
        send("set", x, y, z, "air")
    for _ in flores:
        wait_line("AI> SET OK", timeout=10)
    send("frames", "6")
    wait_line("AI> FRAMES OK", timeout=15)
    shot("st_09_flores_sin.png")
    sky_sin = region_color_count("st_09_flores_sin.png", SKY, tol=28,
                                 region=REG, step=2)
    d_flores = diff_count("st_09_flores_pared.png", "st_09_flores_sin.png",
                          region=None, step=2)
    # El diff se mide sobre REG restando HUD/mano (constantes): usar la
    # región exacta.
    im_a = Image.open("st_09_flores_pared.png").convert("RGB")
    im_b = Image.open("st_09_flores_sin.png").convert("RGB")
    pa, pb = im_a.load(), im_b.load()
    d_reg = 0
    for yy in range(REG[1], REG[3], 2):
        for xx in range(REG[0], REG[2], 2):
            q, r = pa[xx, yy], pb[xx, yy]
            if abs(q[0] - r[0]) + abs(q[1] - r[1]) + abs(q[2] - r[2]) > 24:
                d_reg += 1
    check("bug #4: las flores y la hierba se dibujan delante de la pared",
          red > 500 and green > 500,
          f"rojo={red} px, verde={green} px")
    check("bug #4: el diff con/sin flores es solo el de las plantas "
          "(sin la silueta de los quads transparentes)",
          sky_sin == 0 and 1000 < d_reg < 60000,
          f"cielo_sin={sky_sin} px, diff_región={d_reg} px "
          f"(diff_pantalla={d_flores})")

    # --- 10) El juego sigue estable ---
    st = state()
    check("el juego sigue estable tras todas las pruebas",
          st is not None and st.get("screen") == "playing"
          and st.get("health", 0) > 0)
finally:
    try:
        game.stdin.close()
    except Exception:
        pass
    game.terminate()
    try:
        game.wait(timeout=8)
    except Exception:
        game.kill()
    xvfb.terminate()
    try:
        xvfb.wait(timeout=5)
    except Exception:
        xvfb.kill()
    print("--- últimas líneas del juego ---")
    for l in lines[-15:]:
        print(l)

n_ok = sum(1 for _, ok, _ in results if ok)
print(f"\nRESULTADO: {n_ok}/{len(results)} PASS")
raise SystemExit(0 if n_ok == len(results) else 1)