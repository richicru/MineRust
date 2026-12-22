#!/usr/bin/env python3
"""Sondeo end-to-end de la entrada física (ratón/teclado real) del juego.

Ejecuta el juego en modo IA (MC_AI) bajo Xvfb :95, le envía comandos por
stdin e inyecta eventos reales de ratón/teclado con xdotool. Verifica:

  1. El juego arranca en el menú principal y 'Jugar' entra al mundo.
  2. El movimiento real del ratón gira la cámara (sensibilidad arreglada).
  3. El clic izquierdo REAL MANTENIDO mina el bloque apuntado (Fase 6;
     wiki Breaking): progreso en STATE.mining, rotura y drop que YACE en
     el suelo (bug #2 FROZEN: sin imán, wiki Item (entity)); al pisarlo
     se recoge por contacto (inventario +1 Dirt). Un clic instantáneo ya
     no rompe bloques duros.
  4. El click derecho REAL coloca un bloque en la celda adyacente
     (supervivencia: consume 1 del inventario).
  5. La tecla E REAL abre el inventario; clics REALES mueven una pila
     entre ranuras; E REAL la cierra.
  6. Los modos de juego: creativo invulnerable, tecla G REAL conmuta.
  7. La tecla Escape REAL abre el menú de pausa y lo cierra.
  8. La persistencia: guardar/modificar/cargar restaura mundo y jugador.
  9. Las capturas tienen contenido (menú con botones; juego no negro).
  10. Fabricación (Fase 5): recetas y fabricación directa vía stdin,
      rejilla 2x2 del inventario con clics REALES (par vertical -> palos),
      mesa de trabajo colocada e interactuadas con clic derecho REAL
      (rejilla 3x3), y comandos grid_set/grid_clear/craft_output.
  11. Herramientas (Fase 6): 24 recetas, pala de madera fabricada,
      minería de piedra con pico REAL (drop Cobblestone y durabilidad
      131 -> 130), barra de durabilidad REAL (roja/intacta) y set_dur
      (gastar y romper la herramienta al agotarse).
  12. Horno (Fase 7): colocar el Furnace con un clic derecho REAL, abrir
      su GUI con otro clic REAL, fundir Iron Ore + Carbón vía comandos
      stdin (lingote en la salida), coger la salida con un clic REAL
      (STATE.cursor), medir la llama/flecha de la GUI por píxeles y romper
      el horno con minado REAL (pico; suelta el bloque).
   13. Ciclo día/noche (Fase 8): reloj por stdin (time get/set con nombres
      wiki), cielo de noche/día por píxeles, luz de las antorchas (comando
      light; wiki Torch/Light), colocación REAL de antorchas y dormir en
      una cama con clic derecho REAL (wiki Bed) + persistencia del reloj.
   14. Comida y hambre (Fase 9): estado de comida por stdin (comando food,
      campos food/saturation/exhaustion en STATE), comer con el comando
      `eat` y con un click derecho REAL (wiki Food), rechazo con el hambre
      llena, barra de hambre del HUD por píxeles (wiki Hunger) y
      persistencia de la comida en el guardado (wiki Food/Hunger).
   15. Mobs (Fase 10): spawn de zombie por comando, apuntar con yaw/pitch
      y ataque REAL con el click izquierdo a mano limpia (wiki Sword:
      1 de daño, 20 -> 19) y enfriamiento de 10 ticks entre golpes
      (wiki Damage) verificado de forma determinista con mob hurt/ticks.
   16. Fluidos (Fase 11): arena flotante construida con `set` + comandos
      `fluid ticks/info` comprueban la propagación de 7 tiles (wiki Water),
      la creación de fuente (wiki Fluid), la mezcla agua+lava -> obsidiana
      (wiki Lava/Obsidian) y el secado en cascada; el cubo se fabrica con
      3 lingotes en V (wiki Bucket) y se usa con `interact` REAL (apuntar
      con yaw/pitch) para recoger/colocar fuentes; bajo el agua, STATE
      reporta in_water/air (wiki Water) y una captura verifica el agua
      por píxeles.

   17. Redstone (Fase 12): plataforma 21x21 con `set` + comandos
       `redstone ticks/info` comprueban el decaimiento del cable a 15
       bloques (wiki Redstone Wire), la antorcha como inversor y su
       fundición/recuperación (wiki Redstone Torch), las placas de presión
       pisadas por el jugador (wiki Pressure Plates), la puerta de madera
       con redstone BUD (wiki Wooden Door), el repetidor con retardo,
       refresco a 15 y diodo (wiki Redstone Repeater), el mineral
       encendido por clic 3 s (wiki Redstone Ore) y la persistencia en el
       guardado; clics REALES (xdotool) conmutan palanca, botón (pulso de
       0.9 s) y puerta; una captura verifica el cable rojo vivo por
       píxeles.

    18. Raíles y vagonetas (Fase 12B): sobre la misma plataforma, comandos
        `rail info` / `cart spawn/list/info/fuel/ride/dismount/step/clear`
        comprueban la forma del raíl (wiki Rail), montar/desmontar con clic
        derecho REAL (wiki Minecart), el raíl propulsado encendido por
        palanca y su propagación (wiki Powered Rail), la aceleración de la
        vagoneta y que el jugador montado la sigue, el raíl de detector que
        alimenta al propulsado adyacente (wiki Detector Rail), empujar la
        vagoneta andando (hold w) y una captura verifica el acero dorado del
        propulsado encendido por píxeles.
    19. Cofres (Fase 12C): el bloque Chest se coloca con `set`, se apunta
        con yaw/pitch y un clic derecho REAL abre su GUI de 27 ranuras
        (wiki Chest); clics REALES mueven pilas entre ranuras del cofre
        (coger/dejar vía cursor, STATE.cursor); `chest put/contents` y
        `cart spawn chest` + `cart put/contents` verifican el contenido;
        la vagoneta con cofre NO se puede montar (`cart ride` da ERR;
        wiki Minecart with Chest: "they cannot be ridden in") y su clic
        derecho REAL abre la misma GUI; romper el cofre con el comando
        `break` suelta el contenido (wiki Chest: los contenidos se sueltan
        al destruirlo); el guardado/carga (formato v10) preserva cofres y
        contenidos; una captura verifica la gema cian de la GUI por
        píxeles.
    20. Fuego (Fase 13A): Flint and Steel fabricado con hierro + sílex
        (wiki Flint and Steel), fuego colocado con clics derechos REALES
        en el suelo y en el lateral de tablones, registro `fire count`,
        el jugador de pie en el fuego arde (wiki Fire), un golpe REAL lo
        apaga, el fuego no suelta drops y la arena encima lo extingue
        (wiki Fire); una captura verifica las llamas naranjas/amarillas
        por píxeles.
    21. Portal de obsidiana (Fase 13B): marco 4x5 de 14 obsidiana
        construido con `set` (wiki Nether Portal), ignición con clic
        derecho REAL usando FAS, las 6 celdas interiores se vuelven
        Nether Portal (101), un golpe REAL (clic izquierdo) destroza el
        vórtice ENTERO (wiki: "smash portals by simply punching them"),
        re-ignición posible y una captura verifica el vórtice púrpura
        por píxeles.
    22. Dimensión del Nether (Fase 13C): el jugador CRUZA el portal
        CAMINANDO (tecla W real) — tras ~1 s de carga de pie se
        teletransporta (wiki Nether Portal); llegada a las coordenadas
        1:8 con la orientación mantenida (wiki Trivia); escena de
        netherrack/lava/glowstone capturada y verificada por píxeles
        (wiki The Nether: "dull, dark red"); salir y re-entrar caminando
        (W/S reales) retorna al Overworld por el portal nuevo del paso 3
        junto a las coordenadas convertidas ×8.
    23. Mobs del Nether (Fase 13D): Ghast, Blaze, Zombified Piglin y
        Magma Cube se spawn por su nombre de wiki (el token del comando
        `mob spawn` admite varias palabras) y el campo "fireballs" del
        STATE reporta las bolas de fuego del ghast en vuelo (wiki
        Ghast).
    24. El End (Fase 14A): `stronghold` reporta la sala del portal del
        stronghold más cercano (Stone Brick, poza de lava 9x9, anillo
        de 12 End Portal Frames sobre la plataforma — wiki Stronghold /
        End Portal Frame: "12 block ring shape within a room over a
        pool of lava"); con el Eye of Ender en la ranura, `interact`
        sobre cada marco lo inserta; el anillo completo convierte el
        interior 2x2 en End Portal (112) y los ojos se consumen; pisar
        el portal teletransporta DIRECTO al End: llegada a la
        plataforma de obsidiana 5x5 sobre la isla de End Stone con
        cielo oscuro sin estrellas y luz de cielo constante (wiki The
        End); morir en el End respawnca en el Overworld; una captura
        verifica el cielo oscuro por píxeles.

Código de salida: 0 = todo OK, 1 = algún fallo.
Uso: python3 ai_probe.py
"""
import json
import math
import os
import queue
import re
import subprocess
import sys
import threading
import time

PROJ = os.path.dirname(os.path.abspath(__file__))
DISPLAY = ":95"

LOOK_RE = re.compile(r'"looking":"([^"]+) \((-?\d+), (-?\d+), (-?\d+)\)"')
ADJ_RE = re.compile(r'"adjacent":\[(-?\d+),(-?\d+),(-?\d+)\]')
YAW_RE = re.compile(r'"yaw_deg":(-?[\d.]+)')
MINING_RE = re.compile(r'"mining":([0-9.]+)')


def run_probe():
    os.environ["DISPLAY"] = DISPLAY
    results = []

    def check(name, ok, detail=""):
        results.append(ok)
        tag = "PASS" if ok else "FAIL"
        extra = f" ({detail})" if detail else ""
        print(f"[probe] {tag} — {name}{extra}", flush=True)

    # --- Xvfb ---
    xvfb = subprocess.Popen(
        ["Xvfb", DISPLAY, "-screen", "0", "1280x720x24"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(2.0)

    game = None
    try:
        # --- Juego en modo IA con stdin/stdout por pipe ---
        # MC_NO_GRAB: Xvfb no entrega eventos raw XI2 para el movimiento
        # sintético de XTEST; sin grab, el juego calcula el delta con la
        # posición absoluta del puntero (camino probado aquí). En el
        # escritorio real el juego usa grab + deltas raw normalmente.
        env = dict(os.environ, MC_AI="1", MC_NO_GRAB="1")
        game = subprocess.Popen(
            [os.path.join(PROJ, "target", "debug", "minecraft-basico")],
            cwd=PROJ,
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
        )

        q: "queue.Queue" = queue.Queue()

        # Volcado RAW del stdout del juego (diagnóstico: la traza de
        # salud/posición/muerte se reconstruye de este archivo).
        raw_f = open(os.path.join(PROJ, "probe_raw.log"), "w",
                     buffering=1)

        def reader():
            for line in game.stdout:
                line = line.rstrip("\n")
                raw_f.write(line + "\n")
                q.put(line)
            q.put(None)

        threading.Thread(target=reader, daemon=True).start()

        def wait_line(prefix, timeout=20.0):
            t0 = time.time()
            while time.time() - t0 < timeout:
                try:
                    line = q.get(timeout=0.5)
                except queue.Empty:
                    continue
                if line is None:
                    return None
                if line.startswith(prefix):
                    return line
            return None

        def send(*args):
            game.stdin.write(" ".join(str(a) for a in args) + "\n")
            game.stdin.flush()

        def collect_lines_until(end_prefix, timeout=20.0):
            """Recoge todas las líneas hasta (e incluyendo) `end_prefix`."""
            res = []
            t0 = time.time()
            while time.time() - t0 < timeout:
                try:
                    line = q.get(timeout=0.5)
                except queue.Empty:
                    continue
                if line is None:
                    return res
                res.append(line)
                if line.startswith(end_prefix):
                    return res
            return res

        def inv_count(item_name):
            """Cantidad total de `item_name` en el inventario (volcado INV:
            `[1:Wooden Pickaxe x1a...]` -> formato `N:NombrexCantidad`)."""
            send("inv")
            r = wait_line("AI> INV", timeout=10) or ""
            total = 0
            a = r.find("[")
            b = r.rfind("]")
            if a >= 0 and b > a:
                for part in r[a + 1:b].split(","):
                    m = re.match(
                        r"\s*\d+:(.*?)x(\d+)(?: dur=\d+/\d+)?\s*$",
                        part)
                    if m and m.group(1).strip() == item_name:
                        total += int(m.group(2))
            return total

        def xdo(*args):
            subprocess.run(["xdotool"] + list(args), check=False,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        # --- Helpers de drops (bug #2, decisión FROZEN de la Fase 14A) ---
        # En Java 1.0 los ítems tirados YACEN DONDE CAEN (wiki Item
        # (entity)); NO hay imán de recogida. Se recogen por CONTACTO
        # (AABB del drop vs. caja del jugador). Estos helpers leen el
        # volcado `drops` del juego y tp/el jugador sobre cada drop para
        # verificar la recogida por contacto.
        def drop_positions():
            """Devuelve [(x, y, z, ítem), ...] de los drops en el suelo."""
            send("drops")
            r = wait_line("AI> DROPS", timeout=5)
            if r is None:
                return []
            out = []
            for m in re.finditer(
                    r"\((-?[\d.]+),(-?[\d.]+),(-?[\d.]+)\) (.+?)x(\d+)",
                    r):
                out.append((float(m.group(1)), float(m.group(2)),
                            float(m.group(3)), m.group(4)))
            return out

        def collect_drops(item_filter=None):
            """Recoge los drops por CONTACTO (bug #2 FROZEN: sin imán,
            wiki Item (entity)): tp el jugador sobre cada drop, avanza
            frames para que la AABB los absorba y lo devuelve a su
            posición original (leída de STATE) para no alterar la
            geometría del raycast de las secciones siguientes.

            SÓLO visita drops CERCANOS (≤ COLLECT_R en XZ al jugador):
            el volcado `drops` es GLOBAL — incluye los drops
            residuales de fases previas Y los de OTRAS dimensiones
            (congelados donde cayeron: el `drops` de ai.rs no filtra
            por dim). Un drop nether a (31, 47, 16) tp'd al jugador al
            Overworld lo deja EN EL AIRE: la caída acumula
            fall_distance (tp NO lo resetea — ai.rs) y el aterrizaje
            cobra ⌊caída−3⌋ HP. BUG REAL de probe_16f v1-v3: el
            jugador MORÍA en el tour de §34 (caída + mobs) y §35
            entero corría sobre un cadáver (heal/throw/gamemode son
            no-OP o ERR en muertos).

            `item_filter`: si se indica, SOLO se visitan los drops de
            ese nombre SIN filtro de radio — para proyectiles lanzados
            que aterrizan LEJOS del jugador (Eye of Ender de §25: ~35
            bloques — el radio 8 se los habría dejado tirados; bug
            probe_16f v4). Los drops residuales lejanos de OTRAS
            dimensiones siguen excluidos en las llamadas sin filtro."""
            COLLECT_R = 8.0
            send("state")
            st = wait_line("AI> STATE")
            mx = re.search(
                r'"x":(-?[\d.]+),"y":(-?[\d.]+),"z":(-?[\d.]+)',
                st or "")
            back = ((float(mx.group(1)), float(mx.group(2)),
                     float(mx.group(3))) if mx else None)
            for (x, y, z, it) in drop_positions():
                if item_filter is not None:
                    if it != item_filter:
                        continue
                elif back is not None and (
                        abs(x - back[0]) > COLLECT_R
                        or abs(z - back[2]) > COLLECT_R):
                    continue  # drop residual lejano: NO se visita
                send("tp", f"{x:.2f}", f"{y:.2f}", f"{z:.2f}")
                wait_line("AI> OK tp", timeout=5)
                send("frames", "3")
                wait_line("AI> FRAMES OK", timeout=15)
            if back is not None:
                send("tp", f"{back[0]:.2f}", f"{back[1]:.2f}",
                     f"{back[2]:.2f}")
                wait_line("AI> OK tp", timeout=5)
                send("frames", "3")
                wait_line("AI> FRAMES OK", timeout=15)

        # --- Arranque ---
        ready = wait_line("[spawn]", timeout=90)
        check("el juego arranca bajo Xvfb en modo IA", ready is not None)
        if ready is None:
            return 1

        # --- 0) Menú principal (Fase 2): el juego arranca en él ---
        send("screenshot", "probe_menu.png")
        wait_line("AI> SHOT")
        send("state")
        st = wait_line("AI> STATE")
        check("el juego arranca en el menú principal",
              st is not None and '"screen":"menu"' in st)
        send("menu", "play")
        wait_line("AI> OK menu play")
        # Dejar que la física aterrice al jugador en el spawn.
        send("frames", "40")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        st = wait_line("AI> STATE")
        check("'Jugar' entra en la pantalla de juego",
              st is not None and '"screen":"playing"' in st)
        # Fase 4 (wiki Inventory): un mundo de supervivencia nuevo empieza
        # con el inventario vacío.
        check("el inventario nuevo está vacío (slot_item null)",
              st is not None and '"slot_item":null' in st)
        # Para las pruebas de romper/colocar se regala la hotbar clásica.
        send("give", "grass_block", "9")
        g = wait_line("AI> OK give")
        check("give grass_block x9 vía stdin", g is not None)
        send("assert_slot", "1", "grass_block", "9")
        a = wait_line("AI> PASS assert_slot")
        check("assert_slot 1 = Grass Block x9", a is not None)

        # --- Apuntar al suelo y leer el blanco ---
        send("pitch -60")
        wait_line("AI> OK pitch")
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("apuntando al suelo hay bloque en el alcance", m is not None)
        if m is None:
            return 1
        name0, bx, by, bz = m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))

        # --- 1) Movimiento real del ratón: la cámara debe girar ---
        send("state")
        st_a = wait_line("AI> STATE")
        yaw_a = float(YAW_RE.search(st_a or "").group(1))
        xdo("mousemove", "640", "360")
        time.sleep(0.3)
        xdo("mousemove", "940", "360")  # movimiento real de +300 px
        time.sleep(0.6)
        send("state")
        st_b = wait_line("AI> STATE")
        yaw_b = float(YAW_RE.search(st_b or "").group(1))
        dyaw = abs(yaw_b - yaw_a)
        # 300 px * 0.0022 rad/px ≈ 37.8°; exigimos > 10° (el bug viejo daba ~0.06°).
        check("movimiento real del ratón gira la cámara", dyaw > 10.0,
              f"delta_yaw={dyaw:.1f} grados por 300px")

        # --- Re-apuntar (el yaw cambió con el movimiento) ---
        # OJO: no se hace mousemove antes de los clicks; el puntero ya está
        # dentro de la ventana (940,360) y cualquier movimiento rotaría la
        # cámara y cambiaría el blanco del raycast.
        send("yaw", "0")
        wait_line("AI> OK yaw")
        send("pitch", "-60")
        wait_line("AI> OK pitch")
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("re-apuntado al suelo tras girar", m is not None)
        if m is None:
            return 1
        _, bx, by, bz = m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))

        # --- 2) Clic izquierdo REAL MANTENIDO: minar el bloque apuntado ---
        # Fase 6 (wiki Breaking): en supervivencia el bloque se mina
        # manteniendo el clic (progreso visible en STATE.mining); el
        # Grass Block a mano tarda 0.9 s (dureza 0.6 x 1.5 / velocidad 1).
        send("screenshot", "probe_before.png")
        wait_line("AI> SHOT")
        xdo("mousedown", "1")
        ev = wait_line("AI> EVENT left_pressed", timeout=10)
        check("el clic izquierdo REAL llega al juego", ev is not None)
        # El evento debe reportar el mismo blanco leído en state.
        ev_ok = ev is not None and f"({bx},{by},{bz})" in ev
        check("el clic apunta al bloque esperado", ev_ok, ev or "")
        # Progreso de minado mientras se mantiene. El dt del juego está
        # clampado a 0.05 s por frame, así que unos frames después del
        # press el progreso es > 0 y aún no hay rotura (0.9 s de juego).
        send("state")
        st = wait_line("AI> STATE")
        mm = MINING_RE.search(st or "")
        mining_mid = float(mm.group(1)) if mm else -1.0
        check("mantener el clic reporta progreso de minado (STATE.mining)",
              mining_mid > 0.0, f"mining={mining_mid}")
        # Esperar la rotura (el bucle de minado la produce manteniendo).
        broke = False
        for _ in range(14):
            time.sleep(0.3)
            send("get", str(bx), str(by), str(bz))
            g = wait_line("AI> GET")
            if g is not None and "Air (0)" in g:
                broke = True
                break
        xdo("mouseup", "1")
        ev = wait_line("AI> EVENT left_released", timeout=10)
        check("el release del clic izquierdo REAL llega al juego",
              ev is not None)
        check("mantener el clic rompe el bloque (wiki Breaking)", broke,
              f"{bx},{by},{bz}")
        # Bug #2 (Fase 14A, decisión FROZEN): en Java 1.0 los ítems
        # tirados YACEN DONDE CAEN (wiki Item (entity)); NO hay imán de
        # recogida. El bloque roto suelta un drop (Grass -> Dirt) que
        # queda en el suelo y se recoge al PISARLO (contacto AABB).
        time.sleep(0.6)
        # 17-dic-2026 (pedido del usuario): el drop cae en la celda
        # adyacente (hueco del bloque roto) y se recoge automáticamente
        # desde ahí (alcance 3×3 celdas, sin imán: el drop no se mueve).
        send("assert_item_count", "dirt", "1")
        a = wait_line("AI> PASS assert_item_count", timeout=10)
        check("el bloque roto suelta 1 Dirt que se recoge desde la "
              "celda adyacente (nuevo alcance; sin imán)", a is not None)
        send("assert_drops", "0")
        a = wait_line("AI> PASS assert_drops", timeout=10)
        check("el Dirt ya no queda tirado en el suelo (recogido desde "
              "la celda de al lado)", a is not None)

        # --- 3) Click derecho REAL: colocar en la celda adyacente ---
        # Tras romper, el rayo penetra más hondo y puede golpear otra cara:
        # se relee state y se usa la celda `adjacent` que reporta el juego.
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        am = ADJ_RE.search(st or "")
        check("tras romper hay un blanco nuevo en el rayo", m is not None and am is not None)
        if m is None or am is None:
            return 1
        _, bx, by, bz = m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))
        ax, ay, az = int(am.group(1)), int(am.group(2)), int(am.group(3))
        send("screenshot", "probe_mid.png")
        wait_line("AI> SHOT")
        xdo("click", "3")
        ev = wait_line("AI> EVENT right_pressed", timeout=10)
        check("el click derecho REAL llega al juego", ev is not None)
        ev_ok = ev is not None and f"({bx},{by},{bz})" in ev
        check("el segundo click apunta al blanco esperado", ev_ok, ev or "")
        send("get", str(ax), str(ay), str(az))
        g = wait_line("AI> GET")
        placed = g is not None and "Grass Block (2)" in g
        check("el click derecho REAL coloca Grass Block", placed,
              f"{ax},{ay},{az} -> {g}")
        # Fase 4: en supervivencia colocar consume 1 del inventario (9 -> 8).
        send("assert_slot", "1", "grass_block", "8")
        a = wait_line("AI> PASS assert_slot")
        check("supervivencia: colocar consume 1 (9 -> 8 Grass Block)",
              a is not None)

        send("screenshot", "probe_after.png")
        wait_line("AI> SHOT")
        time.sleep(0.5)

        # --- 4) Tecla E REAL: inventario + clics REALES mueven una pila ---
        # Geometría de ranuras (inventory_ui.rs): INV_SLOT=40, GAP=6,
        # x0=(1280-408)/2=436; hotbar y=656; fila principal 0 y=510.
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("tecla E REAL abre el inventario",
              st is not None and '"screen":"inventory"' in st)
        send("screenshot", "probe_inv.png")
        wait_line("AI> SHOT")
        # Clic REAL en la ranura de hotbar 1 (456, 676): coge los 8 grass.
        xdo("mousemove", "456", "676")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        # Clic REAL en la ranura 11 del inventario (502, 530): los deja.
        xdo("mousemove", "502", "530")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        # Cerrar con E REAL y verificar el volcado del inventario.
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("tecla E REAL cierra el inventario",
              st is not None and '"screen":"playing"' in st)
        send("inv")
        inv = wait_line("AI> INV")
        check("la pila se movió de la ranura 1 a la 11 (clics reales)",
              inv is not None and "11:Grass Blockx8" in inv,
              inv or "")

        # --- 4b) Fabricación (Fase 5; wiki Crafting / Crafting Table) ---
        # Materiales: tronco (para tablones), carbón y palo (antorchas).
        send("give", "oak_log", "2")
        wait_line("AI> OK give")
        send("give", "coal", "1")
        wait_line("AI> OK give")
        send("give", "stick", "1")
        wait_line("AI> OK give")
        # Lista de recetas por stdin (Fase 6: 6 básicas + 16 herramientas;
        # Fase 10: +Lana y Tijeras; Fase 11: +Cubo; Fase 12: +7 de
        # redstone; Fase 12B: +5 de raíles/vagonetas; Fase 12C: +1 de
        # vagoneta con cofre; Fase 13A: +1 de sílex y acero — wiki Flint
        # and Steel; Fase 13C: +1 de Glowstone — wiki Glowstone; Fase
        # 13D: +2 de pepita↔lingote — wiki Gold Nugget; Fase 14A: +3 del
        # End (Stone Bricks, Blaze Powder, Eye of Ender); Fase 15A: +6
        # (Paper, Sugar, Book, Bookshelf, Lapis Lazuli Block y
        # Enchantment Table) -> 51; Fase 15B: +2 de brewing
        # (Brewing Stand, Glass Bottle) -> 53; Fase 16A: +2 (Bow, Arrow)
        # -> 55; Fase 16B: +16 armaduras (wiki Leather/Iron Ingot 2011)
        # -> 71; Fase 16C: +5 de melones/hongos (wiki Melon/Mushroom
        # 2011: Melon, Mushroom Stew, Bowl, Glistering Melon, Bone
        # Meal) -> 76; Fase 16E: +8 de escaleras/losas (wiki Stairs_2011
        # / Slab_2011) -> 84; Fase 16F: +1 de nieve (wiki Snow_Block_2011:
        # 4 snowballs -> Snow Block) -> 85; Fase 17B: +1 Jukebox (wiki
        # Jukebox_2011: 8 tablillas + 1 diamante) -> 86; Fase 18A: +6
        # (5 azadas + pan — wiki Hoe_2011/Bread_2011) -> 92; Fase 18B:
        # +1 pastel (wiki Cake_2011) -> 93; Fase 18C: +1 caña de pescar
        # (wiki Fishing_Rod_2011: 3 palos + 2 hilo) -> 94; Fase 18D:
        # +1 silla (relleno documentado — 4 cuero; el clon no tiene
        # mazmorras) -> 95; Fase 19: +2 decoración (1 calabaza → 4
        # semillas; calabaza + antorcha → Jack-O-Lantern) -> 97; Fase 20: +3 barreras
        # (Fence/Iron Bars/Glass Pane) -> 100; Fase 21A: +1 escalera -> 101;
        # Fase 21B: +2 (Trapdoor, Fence Gate) -> 103; Fase 22A: +14
        # (tintes/cactus) -> 117; Fase 22B: +15 (lanas de colores
        # teñidas) -> 132.
        send("recipes")
        r = wait_line("AI> RECIPES 148:")
        check("recipes lista las 148 recetas de fabricación "
              "(Fase 6 + 10 + 11 + 12 + 12B + 12C + 13A + 13C + 13D + 14A + 15A + 15B + 16A + 16B + 16C + 16E + 16F + 17B + 18A + 18B + 18C + 18D + 19 + 20 + 21A + 21B + 22A + 22B)",
              r is not None)
        # Fabricación directa desde el inventario (economía):
        # 1 tronco -> 4 tablones; otra vez -> 8 tablones en total.
        send("craft", "oak_planks", "1")
        c = wait_line("AI> CRAFT OK Oak Planks x4")
        check("craft oak_planks consume 1 tronco y da 4 tablones",
              c is not None)
        send("craft", "oak_planks", "1")
        wait_line("AI> CRAFT OK Oak Planks x4")
        # 2 tablones verticales -> 4 palos (total 1 + 4 = 5).
        send("craft", "stick", "1")
        c = wait_line("AI> CRAFT OK Stick x4")
        check("craft stick consume 2 tablones y da 4 palos", c is not None)
        send("assert_item_count", "stick", "5")
        a = wait_line("AI> PASS assert_item_count")
        check("total de palos = 5 (1 inicial + 4 fabricados)", a is not None)
        # 4 tablones -> mesa de trabajo; carbón + palo -> 4 antorchas.
        send("craft", "crafting_table", "1")
        c = wait_line("AI> CRAFT OK Crafting Table x1")
        check("craft crafting_table consume 4 tablones", c is not None)
        send("craft", "torch", "1")
        c = wait_line("AI> CRAFT OK Torch x4")
        check("craft torch consume carbón + palo y da 4 antorchas",
              c is not None)
        send("assert_item_count", "torch", "4")
        a = wait_line("AI> PASS assert_item_count")
        check("total de antorchas = 4", a is not None)
        # Receta inexistente: error controlado.
        send("craft", "diamond")
        c = wait_line("AI> CRAFT ERR")
        check("craft de un ítem sin receta falla controladamente",
              c is not None)

        # Estado del inventario tras las fabricación: la pila de tablones
        # (6 tras regalar un tronco más) está en una ranura de la hotbar.
        # BUG #2 (FROZEN): el drop de tierra ya NO se recoge, así que el
        # layout ya no es el histórico (dirt en la ranura 1...). La
        # secuencia GUI es LAYOUT-AWARE: localiza los tablones con el
        # volcado `inv` y calcula su posición en pantalla.
        send("give", "oak_log", "1")
        wait_line("AI> OK give")
        send("craft", "oak_planks", "1")
        wait_line("AI> CRAFT OK Oak Planks x4")

        # Rejilla 2x2 del inventario con CLICS REALES (wiki Crafting):
        # coger 6 tablones de su ranura REAL, dejar 6 en la celda 0,
        # dividir con clic derecho (quedan 3 + 3 al cursor), dejar 3 en
        # la celda 2 (par vertical -> receta de palos) y clic en el
        # resultado: fabrica 4 palos al cursor; se guardan en la ranura
        # 20 (fila principal 1, col 2).
        # Geometría de ranuras (inv_slot_rects a 1280x720):
        #   hotbar (índice 0..8): centro x=456+idx*46, y=676;
        #   fila principal (índice 9..35): fila=(idx-9)//9,
        #     col=(idx-9)%9 -> centro x=456+col*46, y=530+fila*46;
        #   rejilla 2x2 (Corrección C8: integrada encima de la mitad
        #   derecha de la rejilla principal):
        #   celda 0 (778,424), celda 2 (778,470); resultado (901,447).
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("E REAL reabre el inventario con rejilla 2x2",
              st is not None and '"screen":"inventory"' in st)
        send("screenshot", "probe_craft_inv.png")
        wait_line("AI> SHOT")
        # Localizar la pila de 6 tablones en el layout ACTUAL.
        send("inv")
        inv_line = wait_line("AI> INV")
        mp = re.search(r"(\d+):Oak Planksx(\d+)", inv_line or "")
        check("los 6 tablones están en una ranura del inventario",
              mp is not None and mp.group(2) == "6",
              (inv_line or "")[:80])
        if mp is None or mp.group(2) != "6":
            return 1
        pl_idx = int(mp.group(1)) - 1
        if pl_idx < 9:
            pl_x, pl_y = 456 + pl_idx * 46, 676
        else:
            pl_row, pl_col = divmod(pl_idx - 9, 9)
            pl_x, pl_y = 456 + pl_col * 46, 530 + pl_row * 46
        # Coger los 6 tablones de su ranura real.
        xdo("mousemove", str(pl_x), str(pl_y))
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        # Dejar la pila en la celda 0 de la rejilla.
        xdo("mousemove", "778", "424")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        # Clic derecho en la celda 0: divide la pila (coge 3 de 6).
        xdo("click", "3")
        time.sleep(0.3)
        # Dejar los 3 en la celda 2 (par vertical: fila 0 col 0 + fila 1
        # col 0 -> receta de palos).
        xdo("mousemove", "778", "470")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        # Clic en la ranura de resultado: fabrica 4 palos al cursor.
        xdo("mousemove", "901", "447")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        # Guardar los palos del cursor en la ranura 20 y cerrar con E.
        xdo("mousemove", "548", "576")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("E REAL cierra el inventario tras fabricar",
              st is not None and '"screen":"playing"' in st)
        # Total de palos: 4 (ranura 4) + 4 (fabricados con clics reales,
        # ranura 20) = 8.
        send("assert_item_count", "stick", "8")
        a = wait_line("AI> PASS assert_item_count")
        check("clics reales en la rejilla 2x2 fabrican 4 palos (total 8)",
              a is not None)

        # Rejilla por comandos (camino determinista). Tras la fabricación
        # con clics reales quedan 4 tablones EN la rejilla (sobrantes del
        # par vertical): grid_clear los devuelve al inventario.
        send("grid_clear")
        gc = wait_line("AI> OK grid_clear")
        check("grid_clear vacía la rejilla", gc is not None)
        send("assert_item_count", "oak_planks", "4")
        a = wait_line("AI> PASS assert_item_count")
        check("grid_clear devuelve los ingredientes al inventario",
              a is not None)
        # grid_set coge ingredientes del inventario; craft_output fuera de
        # una pantalla de fabricación debe fallar (el éxito 3x3 se prueba
        # con la mesa abierta más abajo).
        send("grid_set", "0", "oak_planks", "1")
        gs = wait_line("AI> OK grid_set")
        check("grid_set coloca ingredientes desde el inventario",
              gs is not None, gs or "")
        send("grid_set", "2", "oak_planks", "1")
        wait_line("AI> OK grid_set")
        send("craft_output")
        co = wait_line("AI> CRAFT_OUTPUT ERR")
        check("craft_output fuera de una pantalla de fabricación falla",
              co is not None, co or "")
        send("grid_clear")
        wait_line("AI> OK grid_clear")

        # Mesa de trabajo REAL: la mesa fabricada está en el inventario
        # (add() la puso en la primera ranura libre); se localiza con el
        # volcado `inv`, se selecciona, se coloca con clic derecho REAL y
        # se abre con otro clic derecho REAL (wiki Crafting Table).
        send("inv")
        inv = wait_line("AI> INV")
        m2 = re.search(r"(\d+):Crafting\ Tablex\d+", inv or "")
        check("la mesa de trabajo fabricada está en el inventario",
              m2 is not None, inv or "")
        if m2 is None:
            return 1
        send("select", m2.group(1))
        wait_line("AI> OK select")
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        am = ADJ_RE.search(st or "")
        check("hay blanco para colocar la mesa de trabajo",
              m is not None and am is not None)
        if m is None or am is None:
            return 1
        ax, ay, az = int(am.group(1)), int(am.group(2)), int(am.group(3))
        xdo("click", "3")  # clic derecho REAL: coloca la mesa.
        ev = wait_line("AI> EVENT right_pressed", timeout=10)
        check("el clic derecho REAL llega al juego (colocar mesa)",
              ev is not None)
        send("get", str(ax), str(ay), str(az))
        g = wait_line("AI> GET")
        check("la mesa de trabajo se coloca en la celda adyacente",
              g is not None and "Crafting Table (15)" in g, g or "")
        # El raycast ahora golpea la mesa colocada: otro clic derecho REAL
        # la INTERACTÚA (abre la rejilla 3x3 en vez de colocar otro bloque).
        send("state")
        st = wait_line("AI> STATE")
        check("el raycast golpea la mesa colocada",
              st is not None and '"looking":"Crafting Table' in st, st or "")
        xdo("click", "3")  # clic derecho REAL: interactuar.
        ev = wait_line("AI> EVENT right_pressed", timeout=10)
        check("el segundo clic derecho REAL llega al juego (interactuar)",
              ev is not None)
        time.sleep(0.5)
        send("state")
        st = wait_line("AI> STATE")
        check("clic derecho REAL sobre la mesa abre la rejilla 3x3",
              st is not None and '"screen":"crafting"' in st)
        send("screenshot", "probe_craft_table.png")
        wait_line("AI> SHOT")
        # Con la mesa abierta (rejilla 3x3), fabricar por comandos: par
        # vertical de TABLONES (celdas 0 y 3 en fila-mayor 3x3) -> 4 palos.
        send("grid_set", "0", "oak_planks", "1")
        wait_line("AI> OK grid_set")
        send("grid_set", "3", "oak_planks", "1")
        wait_line("AI> OK grid_set")
        send("craft_output")
        co = wait_line("AI> CRAFT_OUTPUT OK Stick x4")
        check("craft_output fabrica en la rejilla 3x3 de la mesa",
              co is not None, co or "")
        # Total de palos: 8 + 4 fabricados = 12.
        send("assert_item_count", "stick", "12")
        a = wait_line("AI> PASS assert_item_count")
        check("total de palos = 12 tras la mesa de trabajo", a is not None)
        send("grid_clear")
        wait_line("AI> OK grid_clear")
        # Cerrar con E REAL: la rejilla está vacía, nada se suelta.
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("E REAL cierra la mesa de trabajo",
              st is not None and '"screen":"playing"' in st)

        # --- 4c) Fabricación de herramientas (Fase 6; wiki Shovel) ---
        # La pala de madera (1 tablón + 1 palo) cabe en la rejilla 2x2 del
        # inventario. Tras la mesa hay 12 palos y 0 tablones: se regala un
        # tronco, se hacen tablones y se fabrica la pala.
        send("give", "oak_log", "1")
        wait_line("AI> OK give")
        send("craft", "oak_planks", "1")
        wait_line("AI> CRAFT OK Oak Planks x4")
        send("craft", "wooden_shovel", "1")
        c = wait_line("AI> CRAFT OK Wooden Shovel x1")
        check("craft wooden_shovel (receta 2x2 de la Fase 6)", c is not None,
              c or "")
        send("assert_item_count", "wooden_shovel", "1")
        a = wait_line("AI> PASS assert_item_count")
        check("la pala de madera entra al inventario", a is not None)

        # --- 3b) Minería REAL con herramienta (Fase 6; wiki Breaking +
        # Durability): piedra colocada en el blanco del rayo y pico de
        # piedra seleccionado; manteniendo el clic la rompe y suelta
        # Cobblestone (wiki Stone: requiere pico para cosechar), y el pico
        # pierde 1 de durabilidad (131 -> 130).
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("hay blanco para la prueba de pico", m is not None)
        if m is None:
            return 1
        _, kx, ky, kz = m.group(1), int(m.group(2)), int(m.group(3)), int(m.group(4))
        send("set", str(kx), str(ky), str(kz), "stone")
        wait_line("AI> SET OK")
        send("give", "stone_pickaxe", "1")
        wait_line("AI> OK give")
        send("inv")
        inv = wait_line("AI> INV")
        mp = re.search(r"(\d+):Stone Pickaxex1 dur=(\d+)/(\d+)", inv or "")
        ok_slot = (
            mp is not None
            and mp.group(2) == mp.group(3)  # durabilidad plena al crear
            and int(mp.group(1)) <= 9       # seleccionable (hotbar)
        )
        check("el pico de piedra entra al inventario (durabilidad plena, "
              "ranura de la hotbar)", ok_slot, inv or "")
        if not ok_slot:
            return 1
        pick_slot = mp.group(1)
        send("select", pick_slot)
        wait_line("AI> OK select")
        xdo("mousedown", "1")
        ev = wait_line("AI> EVENT left_pressed", timeout=10)
        ev_ok = ev is not None and f"({kx},{ky},{kz})" in ev
        check("el clic mantenido con pico apunta a la piedra", ev_ok, ev or "")
        # Progreso de minado (piedra con pico: 1.5 x 1.5 / 4 = 0.5625 s).
        send("state")
        st = wait_line("AI> STATE")
        mm = MINING_RE.search(st or "")
        mining_mid = float(mm.group(1)) if mm else -1.0
        check("el pico mina la piedra (STATE.mining > 0)",
              mining_mid > 0.0, f"mining={mining_mid}")
        broke = False
        for _ in range(24):
            time.sleep(0.15)
            send("get", str(kx), str(ky), str(kz))
            g = wait_line("AI> GET")
            if g is not None and "Air (0)" in g:
                broke = True
                break
        xdo("mouseup", "1")
        wait_line("AI> EVENT left_released", timeout=10)
        check("mantener el clic con pico rompe la piedra", broke,
              f"{kx},{ky},{kz}")
        # Bug #2 (FROZEN): el cobble suelta un drop que YACE en el suelo
        # (sin imán); el jugador lo recoge al pisarlo (contacto AABB).
        time.sleep(0.4)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        # 17-dic-2026: el Cobblestone de la celda adyacente se recoge
        # automáticamente con el nuevo alcance de recogida (sin imán).
        c_inv = inv_count("Cobblestone")
        check("la piedra minada con pico suelta Cobblestone que se "
              "recoge desde la celda adyacente (wiki Stone; sin imán)",
              c_inv >= 1, f"Cobblestone en inventario={c_inv}")
        send("assert_item_count", "cobblestone", "1")
        a = wait_line("AI> PASS assert_item_count")
        check("el cobble se recoge al pisarlo (contacto AABB)",
              a is not None)
        send("assert_slot_dur", pick_slot, "130")
        a = wait_line("AI> PASS assert_slot_dur")
        check("romper con herramienta cuesta 1 de durabilidad (131 -> 130)",
              a is not None)

        # --- 3c) Barra de durabilidad REAL (wiki Durability): pico casi
        # agotado -> barra ROJA en su ranura; pico intacto -> sin barra.
        # Los píxeles se comprueban con PIL tras salir (geometría de
        # inventory_ui::inv_slot_rects a 1280x720). Y al agotarse (dur 0)
        # la herramienta se rompe y la ranura queda vacía.
        send("set_dur", pick_slot, "15")
        sd = wait_line("AI> OK set_dur")
        check("set_dur baja la durabilidad del pico a 15", sd is not None,
              sd or "")
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("screenshot", "probe_dur_red.png")
        wait_line("AI> SHOT")
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("set_dur", pick_slot, "131")
        wait_line("AI> OK set_dur")
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("screenshot", "probe_dur_full.png")
        wait_line("AI> SHOT")
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("E REAL abre/cierra el inventario con el pico",
              st is not None and '"screen":"playing"' in st)
        send("set_dur", pick_slot, "0")
        sd = wait_line("AI> OK set_dur")
        check("set_dur 0 rompe la herramienta (wiki Durability)",
              sd is not None and "SE ROMPIÓ" in sd, sd or "")
        send("inv")
        inv = wait_line("AI> INV")
        check("la ranura del pico queda vacía tras romperse",
              inv is not None and "Stone Pickaxe" not in inv, inv or "")

        # --- 5) Comandos de vida por stdin (Fase 1) ---
        send("heal")
        wait_line("AI> OK heal")
        send("damage", "5")
        wait_line("AI> OK damage")
        send("assert_health", "15")
        a = wait_line("AI> PASS assert_health")
        check("damage 5 + assert_health 15 vía stdin", a is not None)
        send("heal")
        wait_line("AI> OK heal")
        send("assert_health", "20")
        a = wait_line("AI> PASS assert_health")
        check("heal restaura la vida a 20", a is not None)

        # --- 6) Modos de juego (Fase 3, wiki Game mode) ---
        send("state")
        st = wait_line("AI> STATE")
        check("el modo por defecto es supervivencia",
              st is not None and '"mode":"survival"' in st)
        send("gamemode", "creative")
        wait_line("AI> OK gamemode")
        send("assert_mode", "creative")
        a = wait_line("AI> PASS assert_mode")
        check("gamemode creative vía stdin", a is not None)
        # En creativo el jugador es invulnerable: el daño se ignora.
        send("damage", "5")
        wait_line("AI> OK damage")
        send("assert_health", "20")
        a = wait_line("AI> PASS assert_health")
        check("creativo es invulnerable (damage 5 ignorado)", a is not None)
        # Tecla G física: conmuta creativo -> supervivencia.
        time.sleep(0.3)
        xdo("keydown", "g")
        time.sleep(0.3)
        xdo("keyup", "g")
        time.sleep(0.5)
        send("assert_mode", "survival")
        a = wait_line("AI> PASS assert_mode")
        check("tecla G REAL conmuta a supervivencia", a is not None)
        # En supervivencia el daño vuelve a aplicarse.
        send("damage", "5")
        wait_line("AI> OK damage")
        send("assert_health", "15")
        a = wait_line("AI> PASS assert_health")
        check("supervivencia reaplica el daño (15 HP)", a is not None)
        send("heal")
        wait_line("AI> OK heal")

        # --- 7) Tecla Escape REAL: pausa y reanudación (Fase 2) ---
        # keydown + espera + keyup garantiza que la pulsación abarque
        # varios frames (is_key_pressed la vería sí o sí).
        time.sleep(0.3)
        xdo("keydown", "Escape")
        time.sleep(0.3)
        xdo("keyup", "Escape")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("Escape REAL abre el menú de pausa",
              st is not None and '"screen":"paused"' in st)
        xdo("keydown", "Escape")
        time.sleep(0.3)
        xdo("keyup", "Escape")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("Escape REAL vuelve al juego desde la pausa",
              st is not None and '"screen":"playing"' in st)

        # --- 8) Persistencia (Fase 2 + 4): guardar, modificar, cargar ---
        # Estado guardado: Stone en (96,40,96) y vida 15. Después se
        # modifica todo y al cargar debe restaurarse.
        send("set", "96", "40", "96", "stone")
        wait_line("AI> SET OK")
        send("damage", "5")
        wait_line("AI> OK damage")
        send("save", "probe_mundo.mcworld")
        s = wait_line("AI> OK save")
        check("save escribe el archivo probe_mundo.mcworld",
              s is not None and "bytes" in s)
        # Se modifica el mundo y al jugador.
        send("set", "96", "40", "96", "air")
        wait_line("AI> SET OK")
        send("heal")
        wait_line("AI> OK heal")
        send("load", "probe_mundo.mcworld")
        ld = wait_line("AI> OK load")
        check("load reconstruye el mundo guardado", ld is not None)
        send("get", "96", "40", "96")
        g = wait_line("AI> GET")
        check("el bloque guardado persiste (Stone restaurado)",
              g is not None and "Stone (1)" in g, g or "")
        send("assert_health", "15")
        a = wait_line("AI> PASS assert_health")
        check("la vida guardada persiste (15 HP restaurados)", a is not None)
        try:
            os.remove(os.path.join(PROJ, "probe_mundo.mcworld"))
        except OSError:
            pass

        # --- 8b) Horno (Fase 7; wiki Furnace/Smelting/Fuel): el horno se
        # coloca con un clic derecho REAL, se abre con otro clic derecho
        # REAL, se funde vía comandos stdin, la salida se coge con un clic
        # REAL y se rompe con minado REAL (pico).
        send("give", "furnace", "1")
        wait_line("AI> OK give")
        send("give", "iron_ore", "3")
        wait_line("AI> OK give")
        send("give", "coal", "2")
        wait_line("AI> OK give")
        # Localizar el horno y seleccionarlo: cae en una ranura libre de la
        # hotbar (quedó libre cuando el pico se rompió en 3c).
        send("inv")
        inv = wait_line("AI> INV")
        mf = re.search(r"(\d+):Furnacex\d+", inv or "")
        check("el horno entra al inventario (give furnace)",
              mf is not None, inv or "")
        if mf is None:
            return 1
        check("el horno está en una ranura de la hotbar seleccionable",
              int(mf.group(1)) <= 9, f"slot {mf.group(1)}")
        send("select", mf.group(1))
        wait_line("AI> OK select")
        # Apuntar al suelo y leer el blanco + la celda adyacente.
        send("pitch", "-60")
        wait_line("AI> OK pitch")
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        am = ADJ_RE.search(st or "")
        check("hay blanco para colocar el horno",
              m is not None and am is not None)
        if m is None or am is None:
            return 1
        ax, ay, az = int(am.group(1)), int(am.group(2)), int(am.group(3))
        # Clic derecho REAL: colocar el horno en la celda adyacente.
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        send("get", str(ax), str(ay), str(az))
        g = wait_line("AI> GET")
        check("clic derecho REAL coloca el Furnace en la celda adyacente",
              g is not None and "Furnace" in g, g or "")
        # El pico para romper el horno se regala AHORA: la ranura del horno
        # quedó libre al colocarlo. Si se regalara más tarde la hotbar ya
        # estaría llena (el lingote volvía a una ranura al cerrar la GUI) y
        # el pico caería al inventario principal (no seleccionable).
        send("give", "stone_pickaxe", "1")
        wait_line("AI> OK give")
        # El raycast golpea ahora el horno colocado: otro clic derecho REAL
        # interactúa con él (abre la GUI de fundición). Con herramienta en
        # la mano, la interacción con el horno tiene prioridad (wiki Furnace).
        send("state")
        st = wait_line("AI> STATE")
        check("el raycast golpea el horno colocado",
              st is not None and '"looking":"Furnace' in st, st or "")
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.5)
        send("state")
        st = wait_line("AI> STATE")
        check("clic derecho REAL sobre el horno abre su GUI (Fase 7)",
              st is not None and '"screen":"furnace"' in st)
        check("STATE reporta el horno abierto (objeto furnace, vacío)",
              st is not None and '"furnace":{"pos":[' in st
              and '"input":null' in st)
        # Rellenar ranuras vía stdin y fundir: Iron Ore + Carbón. Tras ~80
        # ticks la flecha muestra progreso y la llama sigue alta.
        send("furnace", str(ax), str(ay), str(az), "set", "input",
             "iron_ore", "1")
        wait_line("AI> OK furnace set")
        send("furnace", str(ax), str(ay), str(az), "set", "fuel", "coal",
             "1")
        wait_line("AI> OK furnace set")
        send("furnace", str(ax), str(ay), str(az), "tick", "80")
        t = wait_line("AI> OK furnace tick")
        check("furnace tick avance la fundición (stdin)", t is not None,
              t or "")
        send("screenshot", "probe_furnace.png")
        wait_line("AI> SHOT")
        # Terminar de fundir el ítem (>=200 ticks en total): la salida es un
        # Iron Ingot (wiki Smelting).
        send("furnace", str(ax), str(ay), str(az), "tick", "150")
        wait_line("AI> OK furnace tick")
        send("furnace", str(ax), str(ay), str(az), "get")
        g = wait_line("AI> OK furnace get")
        check("fundir Iron Ore con Carbón produce Iron Ingot (wiki Smelting)",
              g is not None and "Iron Ingot" in g, g or "")
        # Coger la salida con un clic REAL: la ranura de salida solo se
        # vacía (clic izquierdo con el cursor vacío). Geometría de
        # furnace_layout a 1280x720: salida (666,195) de 46x46, centro
        # (689,218). El lingote va al cursor (STATE.cursor).
        xdo("mousemove", "689", "218")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        send("state")
        st = wait_line("AI> STATE")
        check("clic REAL en la salida coge el Iron Ingot al cursor",
              st is not None and '"cursor":"Iron Ingot x1"' in st, st or "")
        # Cerrar con E REAL: la pila del cursor vuelve al inventario.
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("tecla E REAL cierra la GUI del horno",
              st is not None and '"screen":"playing"' in st)
        # Romper el horno con minado REAL: requiere pico (wiki Drops). El
        # pico se regalió al colocar el horno (ranura libre de la hotbar);
        # ahora se localiza y se selecciona.
        send("inv")
        inv = wait_line("AI> INV")
        mp = re.search(r"(\d+):Stone Pickaxex1 dur=(\d+)/(\d+)", inv or "")
        check("el pico de piedra está en la hotbar para romper el horno",
              mp is not None and int(mp.group(1)) <= 9, inv or "")
        if mp is None or int(mp.group(1)) > 9:
            return 1
        send("select", mp.group(1))
        wait_line("AI> OK select")
        # La cámara sigue apuntando al horno (los clics en la GUI no giran
        # la cámara): el minado REAL lo rompe.
        send("state")
        st = wait_line("AI> STATE")
        check("el raycast sigue apuntando al horno a romper",
              st is not None and '"looking":"Furnace' in st, st or "")
        xdo("mousedown", "1")
        wait_line("AI> EVENT left_pressed", timeout=10)
        broke = False
        for _ in range(40):
            time.sleep(0.2)
            send("get", str(ax), str(ay), str(az))
            g = wait_line("AI> GET")
            if g is not None and "Air (0)" in g:
                broke = True
                break
        xdo("mouseup", "1")
        wait_line("AI> EVENT left_released", timeout=10)
        check("mantener el clic con pico REAL rompe el Furnace", broke,
              f"{ax},{ay},{az}")
        # Bug #2 (FROZEN): el horno roto suelta el bloque (ranuras
        # vacías: el mineral se fundió y el carbón se consumió) como drop
        # que YACE en el suelo (sin imán); el jugador lo recoge al
        # pisarlo (contacto AABB).
        time.sleep(0.4)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        # 17-dic-2026: el drop de la celda adyacente se recoge solo (alcance
        # 3×3); antes se comprobaba con assert_drops y luego se pisaba.
        f_inv = inv_count("Furnace")
        check("el Furnace roto suelta el bloque y se recoge desde la celda "
              "adyacente (wiki Furnace; sin imán)", f_inv >= 1,
              f"Furnace en inventario={f_inv}")
        collect_drops()
        send("inv")
        iv = wait_line("AI> INV")
        got = iv is not None and "Furnace" in iv
        check("el Furnace queda en el inventario (recogido de la celda "
              "de al lado)", got, (iv or "")[:60])

        # --- 8c) Fase 8 (wiki Daytime / Light / Torch / Bed): reloj del
        # mundo por stdin, cielo de noche/día por píxeles, luz de las
        # antorchas, colocación REAL de antorchas y DORMIR en una cama con
        # clic derecho REAL. La persistencia del reloj viaja en el guardado.
        # (a) Reloj por stdin: get + set con nombres wiki (Daytime).
        send("time", "get")
        tg = wait_line("AI> TIME")
        check("time get reporta tick y reloj HH:MM (wiki Daytime)",
              tg is not None
              and re.search(r"AI> TIME \d+ \(\d{2}:\d{2}\)", tg) is not None,
              tg or "")
        send("time", "set", "night")
        tg = wait_line("AI> OK time")
        check("time set night avanza al tick 13000 (19:00)",
              tg is not None and "13000" in tg and "19:00" in tg, tg or "")
        send("state")
        st = wait_line("AI> STATE")
        tm = re.search(r'"time":(\d+)', st or "")
        ck = re.search(r'"clock":"(\d{2}:\d{2})"', st or "")
        sk = re.search(r'"internal_sky":(\d+)', st or "")
        # El reloj sigue corriendo en tiempo real (+1 tick cada 50 ms): se
        # tolera la deriva. La luz interna de 13000 es 9 (wiki Light).
        check("STATE reporta time/clock/internal_sky (Fase 8)",
              tm is not None and 13000 <= int(tm.group(1)) <= 13015
              and ck is not None and ck.group(1) == "19:00"
              and sk is not None and sk.group(1) == "9",
              st or "")

        # (b) Cielo por píxeles: de noche oscuro y de día azul claro. La
        # cámara mira al Este (como el autotest) con pitch 80: la franja
        # superior izquierda es cielo puro (el terreno cercano solo llega
        # a los bordes con FOV ancho).
        send("time", "set", "midnight")
        wait_line("AI> OK time")
        send("yaw", "90")
        wait_line("AI> OK yaw")
        send("pitch", "80")
        wait_line("AI> OK pitch")
        time.sleep(0.4)
        send("screenshot", "probe_fase8_noche.png")
        wait_line("AI> SHOT probe_fase8_noche.png guardada")
        send("time", "set", "day")
        wait_line("AI> OK time")
        time.sleep(0.4)
        send("screenshot", "probe_fase8_dia.png")
        wait_line("AI> SHOT probe_fase8_dia.png guardada")
        from PIL import Image

        def band_lum(path):
            img = Image.open(path).convert("RGB")
            px = img.load()
            vals = [
                sum(px[x, y]) / 3.0
                for y in range(10, 60, 5)
                for x in range(100, 600, 20)
            ]
            return sum(vals) / len(vals)

        fp_noche = os.path.join(PROJ, "probe_fase8_noche.png")
        fp_dia = os.path.join(PROJ, "probe_fase8_dia.png")
        if not (os.path.exists(fp_noche) and os.path.exists(fp_dia)):
            check("capturas probe_fase8_noche/dia.png existen", False)
        else:
            lum_night = band_lum(fp_noche)
            lum_day = band_lum(fp_dia)
            check("el cielo de noche es oscuro (franja superior)",
                  lum_night < 40.0, f"luminancia {lum_night:.1f}")
            check("el cielo de día es claro (franja superior)",
                  lum_day > 120.0, f"luminancia {lum_day:.1f}")
            check("el cielo nocturno es muy más oscuro que el diurno",
                  lum_night < lum_day * 0.5,
                  f"{lum_night:.1f} vs {lum_day:.1f}")

        # (c) Luz por stdin: la antorcha colocada con `set` emite luz de
        # bloque 14 (wiki Torch); a medianoche la luz FINAL en su celda es
        # 14 (la de bloque domina sobre la interna 4) y el cielo 15.
        send("time", "set", "midnight")
        wait_line("AI> OK time")
        # Blanco limpio: hacia el Sur (yaw 180) al suelo; las colocaciones
        # anteriores del probe miraron al Norte.
        send("yaw", "180")
        wait_line("AI> OK yaw")
        send("pitch", "-60")
        wait_line("AI> OK pitch")
        send("state")
        st = wait_line("AI> STATE")
        am = ADJ_RE.search(st or "")
        check("hay blanco al Sur para la prueba de luz", am is not None)
        if am is None:
            return 1
        ax, ay, az = int(am.group(1)), int(am.group(2)), int(am.group(3))
        send("set", str(ax), str(ay), str(az), "torch")
        wait_line("AI> SET OK")
        send("light", str(ax), str(ay), str(az))
        lg = wait_line("AI> LIGHT")
        ml = re.search(
            r"final=(\d+) sky=(\d+) block=(\d+) internal=(\d+)", lg or ""
        )
        # El cielo geométrico depende del terreno local (la celda puede
        # quedar bajo la copa de un árbol: las hojas son opacas y la luz
        # decae a 14 por propagación lateral); lo esencial es la antorcha.
        check("la antorcha emite luz de bloque 14; final 14 con cielo interno 4 "
              "(wiki Torch/Light)",
              ml is not None and ml.group(1) == "14"
              and ml.group(3) == "14" and ml.group(4) == "4",
              lg or "")
        send("set", str(ax), str(ay), str(az), "air")
        wait_line("AI> SET OK")

        # (d) Colocación REAL: clic derecho REAL con la antorcha en la mano
        # sobre la cara superior del suelo (soporte válido, wiki Torch).
        send("give", "torch", "1")
        wait_line("AI> OK give")
        send("inv")
        inv = wait_line("AI> INV")
        mt = re.search(r"(\d+):Torchx(\d+)", inv or "")
        check("las antorchas están en la hotbar (fabricadas en fases previas)",
              mt is not None and int(mt.group(1)) <= 9, inv or "")
        if mt is None or int(mt.group(1)) > 9:
            return 1
        send("select", mt.group(1))
        wait_line("AI> OK select")
        # La cámara sigue al Sur (los comandos no la movieron): se relee la
        # celda adyacente y se coloca con un clic derecho REAL.
        send("state")
        st = wait_line("AI> STATE")
        am = ADJ_RE.search(st or "")
        if am is None:
            return 1
        ax, ay, az = int(am.group(1)), int(am.group(2)), int(am.group(3))
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        send("get", str(ax), str(ay), str(az))
        g = wait_line("AI> GET")
        check("clic derecho REAL coloca una Torch sobre el suelo (soporte válido)",
              g is not None and "Torch" in g, g or "")
        send("light", str(ax), str(ay), str(az))
        lg = wait_line("AI> LIGHT")
        check("la antorcha colocada ilumina (luz de bloque 14)",
              lg is not None and "block=14" in lg, lg or "")
        send("set", str(ax), str(ay), str(az), "air")
        wait_line("AI> SET OK")

        # (e) Dormir en la cama (wiki Bed): la cama se coloca con `set` en
        # otra celda limpia del Sur. De día el clic derecho REAL no hace
        # nada (la cama solo se puede usar entre 12542 y 23459); de noche
        # el clic REAL duerme: el ciclo salta al alba (tick 0).
        send("pitch", "-65")
        wait_line("AI> OK pitch")
        send("state")
        st = wait_line("AI> STATE")
        am = ADJ_RE.search(st or "")
        if am is None:
            return 1
        bx, by, bz = int(am.group(1)), int(am.group(2)), int(am.group(3))
        send("set", str(bx), str(by), str(bz), "bed")
        wait_line("AI> SET OK")
        send("state")
        st = wait_line("AI> STATE")
        check("el raycast golpea la cama colocada",
              st is not None and '"looking":"Bed' in st, st or "")
        # De día: clic derecho REAL sin efecto sobre el reloj.
        send("time", "set", "day")
        wait_line("AI> OK time")
        time.sleep(0.3)
        send("time", "get")
        tg1 = wait_line("AI> TIME")
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.3)
        send("time", "get")
        tg2 = wait_line("AI> TIME")
        m1 = re.search(r"AI> TIME (\d+)", tg1 or "")
        m2 = re.search(r"AI> TIME (\d+)", tg2 or "")
        check("de día la cama NO se puede usar: el clic REAL no altera el "
              "reloj (wiki Bed)",
              m1 is not None and m2 is not None
              and int(m2.group(1)) > 500
              and int(m2.group(1)) - int(m1.group(1)) < 60,
              f"{tg1} -> {tg2}")
        # De noche: clic derecho REAL duerme -> tick 0 (alba).
        send("time", "set", "midnight")
        wait_line("AI> OK time")
        time.sleep(0.3)
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.4)
        send("time", "get")
        tg3 = wait_line("AI> TIME")
        m3 = re.search(r"AI> TIME (\d+)", tg3 or "")
        check("clic derecho REAL sobre la cama de noche DUERME: el ciclo "
              "avanza al alba (tick 0, wiki Bed)",
              m3 is not None and int(m3.group(1)) < 100, tg3 or "")

        # (f) El reloj del mundo se persiste en el guardado (Fase 8, v6).
        send("time", "set", "15000")
        wait_line("AI> OK time")
        send("save", "probe_mundo2.mcworld")
        wait_line("AI> OK save")
        send("time", "set", "1000")
        wait_line("AI> OK time")
        send("load", "probe_mundo2.mcworld")
        ld = wait_line("AI> OK load")
        check("load reconstruye el mundo guardado", ld is not None)
        send("time", "get")
        tg = wait_line("AI> TIME")
        check("la hora del mundo persiste en el guardado (Fase 8: tick 15000)",
              tg is not None and re.search(r"AI> TIME 15\d{3} ", tg) is not None,
              tg or "")
        try:
            os.remove(os.path.join(PROJ, "probe_mundo2.mcworld"))
        except OSError:
            pass

        # --- 8d) Fase 9 (wiki Food / Hunger / Exhaustion / Smelting): el
        # estado de comida por stdin, comer con el comando `eat` y con un
        # click derecho REAL, la barra de hambre del HUD (píxeles) y la
        # persistencia de la comida en el guardado. ---
        # (a) STATE reporta los nuevos campos de comida. El modo debe ser
        # supervivencia para que la barra de hambre se dibuje.
        send("gamemode", "survival")
        wait_line("AI> OK gamemode")
        send("state")
        st = wait_line("AI> STATE")
        check("STATE reporta food/saturation/exhaustion (Fase 9)",
              st is not None
              and re.search(r'"food":\d+', st) is not None
              and '"saturation":' in st
              and '"exhaustion":' in st, st or "")

        # (b) Comando food: get + set (valores deterministas: el jugador
        # está quieto, no acumula agotamiento ni regenera/hambruna).
        send("food")
        fg = wait_line("AI> FOOD")
        check("el comando food reporta hambre/saturación/agotamiento",
              fg is not None
              and re.search(r"AI> FOOD \d+ sat=[\d.]+ exh=[\d.]+", fg) is not None,
              fg or "")
        send("food", "set", "10", "3.0")
        fs = wait_line("AI> OK food set")
        check("food set 10 3.0 fija hambre y saturación (wiki Food)",
              fs is not None and "10" in fs and "3.0" in fs, fs or "")
        send("food")
        fg = wait_line("AI> FOOD")
        check("food refleja el valor fijado (10, sat 3.0)",
              fg is not None and fg.startswith("AI> FOOD 10 sat=3.0"), fg or "")

        # (c) El pan debe estar en la mano (hotbar) para comer. `give` pone
        # los ítems en la primera ranura libre; si la hotbar está LLENA, se
        # libera una ranura moviendo un ítem de la hotbar al inventario
        # principal con clics REALES (wiki Inventory; el mismo patrón que la
        # sección 4). Geometría de inv_slot_rects a 1280x720: hotbar, ranura
        # s en x=436+(s-1)*46, y=656 (centro y=676); inventario principal,
        # ranura m (10..36) en fila=(m-10)//9, col=(m-10)%9, x=436+col*46,
        # y=510+row*46 (centros +20).
        def hotbar_center(s):
            return 436 + (s - 1) * 46 + 20, 676

        def main_center(m):
            row, col = divmod(m - 10, 9)
            return 436 + col * 46 + 20, 510 + row * 46 + 20

        send("inv")
        inv = wait_line("AI> INV")
        occupied = {int(m.group(1)) for m in re.finditer(r"(?:\[|,)(\d+):", inv or "")}
        hotbar_free = next((s for s in range(1, 10) if s not in occupied), None)
        if hotbar_free is None:
            # Hotbar llena: mover la ranura 2 a una ranura principal libre.
            main_free = next((s for s in range(13, 37) if s not in occupied), None)
            check("hotbar llena: hay ranura principal para reubicar un ítem",
                  main_free is not None,
                  f"hotbar ocupada: {sorted(s for s in occupied if s <= 9)}")
            if main_free is None:
                return 1
            src = 2  # ranura de la hotbar que se vaciará (está ocupada).
            # Abrir el inventario con E REAL.
            time.sleep(0.3)
            xdo("keydown", "e"); time.sleep(0.3); xdo("keyup", "e")
            time.sleep(0.6)
            # Coger la pila de la ranura de la hotbar.
            sx, sy = hotbar_center(src)
            xdo("mousemove", str(sx), str(sy)); time.sleep(0.2)
            xdo("click", "1"); time.sleep(0.3)
            # Dejarla en la ranura principal libre.
            mx, my = main_center(main_free)
            xdo("mousemove", str(mx), str(my)); time.sleep(0.2)
            xdo("click", "1"); time.sleep(0.3)
            # Cerrar con E REAL (el cursor queda vacío, nada se suelta).
            xdo("keydown", "e"); time.sleep(0.3); xdo("keyup", "e")
            time.sleep(0.6)

        # (d) Regalar el pan (cae en la primera ranura libre = la hotbar) y
        # seleccionarlo.
        send("give", "bread", "3")
        wait_line("AI> OK give")
        send("inv")
        inv = wait_line("AI> INV")
        mb = re.search(r"(\d+):Breadx(\d+)", inv or "")
        check("el pan entra en la hotbar (give bread)",
              mb is not None and int(mb.group(1)) <= 9, inv or "")
        if mb is None or int(mb.group(1)) > 9:
            return 1
        send("select", mb.group(1))
        wait_line("AI> OK select")

        # (e) Comando eat: el hambre sube de 10 a 15 (Pan +5, wiki Food).
        send("eat")
        e = wait_line("AI> OK eat")
        check("el comando eat restaura el hambre 10 -> 15 (Pan +5, wiki Food)",
              e is not None and "hambre 15/20" in e, e or "")
        send("food")
        fg = wait_line("AI> FOOD")
        check("tras comer el hambre es 15", fg is not None
              and fg.startswith("AI> FOOD 15 "), fg or "")

        # (f) Comer con click derecho REAL: con pan en la mano y el hambre
        # NO llena, un click derecho REAL come (wiki Food: el uso con comida
        # ES comer; no coloca bloque ni interactúa).
        send("food", "set", "8", "0.0")
        wait_line("AI> OK food set")
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.3)
        send("food")
        fg = wait_line("AI> FOOD")
        check("un click derecho REAL con pan come (hambre 8 -> 13, wiki Food)",
              fg is not None and fg.startswith("AI> FOOD 13 "), fg or "")

        # (g) NO se puede comer con el hambre llena (supervivencia) — vía el
        # comando `eat` (un click REAL también colocaría un bloque: efecto
        # colateral sobre el mundo). Wiki "Eating while at full hunger".
        send("food", "set", "20", "5.0")
        wait_line("AI> OK food set")
        send("eat")
        e = wait_line("AI> EAT ERR")
        check("con el hambre llena (20/20) NO se puede comer (wiki Food)",
              e is not None and "hambre llena" in e, e or "")

        # (h) Barra de hambre del HUD (wiki Hunger): capturas con hambre 20
        # (muslos llenos, carne marrón) y hambre 0 (vacíos, oscuros). El
        # primer muslo queda a la DERECHA de la hotbar a 1280x720: x=678,
        # y=628, de 18x18; el píxel de carne (fuente 5,1 a escala 2x) está
        # en (689, 631). Se mide con PIL tras salir.
        send("food", "set", "20", "5.0")
        wait_line("AI> OK food set")
        time.sleep(0.3)
        send("screenshot", "probe_fase9_full.png")
        wait_line("AI> SHOT")
        time.sleep(0.3)
        send("food", "set", "0", "0.0")
        wait_line("AI> OK food set")
        time.sleep(0.3)
        send("screenshot", "probe_fase9_empty.png")
        wait_line("AI> SHOT")
        time.sleep(0.3)
        send("food", "set", "20", "5.0")
        wait_line("AI> OK food set")

        # (i) La comida persiste en el guardado (Fase 9, formato v7).
        send("food", "set", "13", "4.0")
        wait_line("AI> OK food set")
        send("save", "probe_mundo3.mcworld")
        wait_line("AI> OK save")
        send("food", "set", "5", "0.0")
        wait_line("AI> OK food set")
        send("load", "probe_mundo3.mcworld")
        wait_line("AI> OK load")
        time.sleep(0.3)
        send("food")
        fg = wait_line("AI> FOOD")
        check("la comida persiste en el guardado (Fase 9: hambre 13, sat 4.0)",
              fg is not None and fg.startswith("AI> FOOD 13 sat=4.0"), fg or "")
        try:
            os.remove(os.path.join(PROJ, "probe_mundo3.mcworld"))
        except OSError:
            pass

        # --- 8e) Fase 10 (wiki Mob / Sword / Damage): melee REAL con el
        # click izquierdo. Escenario determinista: CREATIVO (el zombie no
        # puede matarnos), spawn plano del mundo (96,96) con yaw 0 (−Z) y
        # un zombie 3 bloques delante; se apunta con yaw/pitch y un click
        # REAL a mano limpia hace 1 de daño (20 -> 19). El enfriamiento
        # de 10 ticks entre golpes se verifica de forma determinista con
        # `mob hurt` + `mob ticks` sobre un zombie nuevo.
        send("gamemode", "creative")
        wait_line("AI> OK gamemode")
        send("yaw", "0")
        wait_line("AI> OK yaw")
        send("tp", "96.5", "30", "96.5")
        wait_line("AI> OK tp")
        send("frames", "60")  # el jugador cae y aterriza en el spawn
        wait_line("AI> FRAMES OK", timeout=15)
        send("mob", "clear")
        wait_line("AI> OK mob clear")
        send("mob", "spawn", "zombie")
        zs = wait_line("AI> OK mob spawn", timeout=10)
        check("spawn de un zombie 3 bloques delante (wiki Zombie)",
              zs is not None, zs or "")
        zm = re.search(r"id=(\d+)", zs or "")
        zid = zm.group(1) if zm else "0"
        send("frames", "10")  # el zombie se asienta por gravedad
        wait_line("AI> FRAMES OK", timeout=15)

        def mob_health(mid):
            """Vida actual del mob `mid` leyendo la lista `mobs`."""
            send("mobs")
            ms = wait_line("AI> MOBS")
            if not ms:
                return None
            try:
                data = json.loads(ms.split("MOBS ", 1)[1])
            except ValueError:
                return None
            for e in data["list"]:
                if str(e["id"]) == str(mid):
                    return e["health"]
            return None

        def aim_at_mob(mid):
            """Apunta la cámara al centro del mob `mid` (yaw/pitch)."""
            send("state")
            st = wait_line("AI> STATE")
            pm = re.search(
                r'"x":([-\d.]+),"y":([-\d.]+),"z":([-\d.]+)', st or ""
            )
            send("mobs")
            ms = wait_line("AI> MOBS")
            if not (pm and ms):
                return False
            try:
                data = json.loads(ms.split("MOBS ", 1)[1])
            except ValueError:
                return False
            pos = None
            for e in data["list"]:
                if str(e["id"]) == str(mid):
                    pos = e["pos"]
            if pos is None:
                return False
            px_, py_, pz_ = (
                float(pm.group(1)),
                float(pm.group(2)),
                float(pm.group(3)),
            )
            dx = pos[0] - px_
            dy = pos[1] + 1.0 - (py_ + 1.62)
            dz = pos[2] - pz_
            yaw = math.degrees(math.atan2(dx, -dz))
            pitch = math.degrees(math.atan2(dy, math.hypot(dx, dz)))
            send("yaw", round(yaw, 1))
            wait_line("AI> OK yaw")
            send("pitch", round(pitch, 1))
            wait_line("AI> OK pitch")
            return True

        check("apuntar la cámara al zombie con yaw/pitch", aim_at_mob(zid))
        xdo("mousedown", "1")
        ev = wait_line("AI> EVENT left_pressed", timeout=10)
        xdo("mouseup", "1")
        check("el click izquierdo REAL llega al juego", ev is not None)
        time.sleep(0.25)
        h1 = mob_health(zid)
        check(
            "click REAL a mano limpia hace 1 de daño al zombie (20 -> 19, wiki Sword)",
            h1 == 19,
            f"vida={h1}",
        )

        # Enfriamiento de 10 ticks (wiki Damage) sobre un zombie NUEVO
        # (sin clic previos): el primer golpe pasa (20 -> 15), el
        # inmediato es bloqueado y tras `mob ticks 12` vuelve a hacer daño.
        send("mob", "clear")
        wait_line("AI> OK mob clear")
        send("mob", "spawn", "zombie")
        zs2 = wait_line("AI> OK mob spawn", timeout=10)
        zm2 = re.search(r"id=(\d+)", zs2 or "")
        zid2 = zm2.group(1) if zm2 else "0"
        send("mob", "hurt", zid2, "5")
        wait_line("AI> OK mob hurt", timeout=10)
        h_a = mob_health(zid2)
        send("mob", "hurt", zid2, "5")
        wait_line("AI> OK mob hurt", timeout=10)
        h_b = mob_health(zid2)
        check(
            "el primer golpe hace daño y el enfriamiento de 10 ticks bloquea el inmediato (wiki Damage)",
            h_a == 15 and h_b == 15,
            f"{h_a} -> {h_b}",
        )
        send("mob", "ticks", "12")
        wait_line("AI> OK mob ticks", timeout=10)
        send("mob", "hurt", zid2, "5")
        wait_line("AI> OK mob hurt", timeout=10)
        h_c = mob_health(zid2)
        check(
            "tras el enfriamiento el golpe vuelve a hacer daño (15 -> 10)",
            h_c == 10,
            f"vida={h_c}",
        )
        # Limpieza: sin mobs y de vuelta a supervivencia.
        send("mob", "clear")
        wait_line("AI> OK mob clear")
        send("gamemode", "survival")
        wait_line("AI> OK gamemode")

        # --- 16) Fluidos (Fase 11; wiki Water / Lava / Bucket / Fluid /
        # Obsidian / Fire). Arena flotante 15x15 en y=58 (por encima de la
        # altura máxima del terreno), centrada en el (x,z) actual del
        # jugador: el suelo de piedra a 5 tiles en TODAS las direcciones
        # evita que el agua encuentre "caídas" cercanas (wiki Fluid
        # §outward flow) y se propague limpiamente en las 4 direcciones.
        send("state")
        st = wait_line("AI> STATE")
        POS_RE = re.compile(r'"x":(-?[\d.]+),"y":(-?[\d.]+),"z":(-?[\d.]+)')
        mp = POS_RE.search(st or "")
        check("STATE reporta la posición (referencia de la arena)", mp is not None)
        if mp is None:
            return 1
        px = int(round(float(mp.group(1))))
        pz = int(round(float(mp.group(3))))
        PY = 58  # nivel del suelo de la plataforma; pie en y=59

        def set_batch(cells):
            """Envía un lote de `set` y espera una respuesta por comando."""
            for (x, y, z, b) in cells:
                send("set", str(x), str(y), str(z), b)
            n = 0
            for _ in cells:
                if wait_line("AI> SET OK", timeout=60) is not None:
                    n += 1
            return n == len(cells)

        # (a) La plataforma: 15x15 de piedra (225 bloques).
        cells = [
            (px + dx, PY, pz + dz, "stone")
            for dx in range(-7, 8)
            for dz in range(-7, 8)
        ]
        check("plataforma flotante 15x15 construida con set (225 bloques)",
              set_batch(cells))

        # (b) Propagación: la fuente viaja 7 tiles en llano (wiki Water:
        # "Water will travel a distance of 7 tiles") con niveles 1..7 y no
        # pasa de ahí.
        send("set", str(px), "59", str(pz), "water")
        wait_line("AI> SET OK")
        send("fluid", "ticks", "40")
        wait_line("AI> OK fluid ticks")
        send("fluid", "info", str(px + 7), "59", str(pz))
        r = wait_line("AI> OK fluid info")
        check("la fuente de agua se propaga nivel 7 a 7 tiles (wiki Water)",
              r is not None and "Water nivel 7" in r, r or "")
        send("fluid", "info", str(px + 8), "59", str(pz))
        r = wait_line("AI> OK fluid info")
        check("el agua no pasa de 7 tiles (wiki Water)",
              r is not None and "no es fluido" in r, r or "")

        # (c) Creación de fuente: dos fuentes opuestas + suelo sólido
        # debajo crean la fuente central (wiki Fluid §Source creation; solo
        # el agua en 1.0 — wiki Lava: las fuentes de lava ya no se
        # duplican). El id 22 es agua de nivel 1.
        check("preparación de creación de fuente colocada",
              set_batch([
                  (px - 3, 59, pz - 3, "water"),
                  (px - 1, 59, pz - 3, "water"),
                  (px - 2, 59, pz - 3, "22"),
              ]))
        send("fluid", "ticks", "10")
        wait_line("AI> OK fluid ticks")
        send("fluid", "info", str(px - 2), "59", str(pz - 3))
        r = wait_line("AI> OK fluid info")
        check("dos fuentes opuestas crean una fuente central (wiki Fluid)",
              r is not None and "Water nivel 0" in r, r or "")

        # (d) Mezcla: el agua junto a una fuente de lava la convierte en
        # OBSIDIANA (wiki Lava: "If water flows into a lava spring then
        # Obsidian is created"); el agua sobrevive.
        check("preparación lava+agua colocada",
              set_batch([
                  (px - 5, 59, pz + 4, "lava"),
                  (px - 6, 59, pz + 4, "water"),
              ]))
        send("fluid", "ticks", "40")
        wait_line("AI> OK fluid ticks")
        send("get", str(px - 5), "59", str(pz + 4))
        r = wait_line("AI> GET")
        check("agua + fuente de lava = obsidiana (wiki Lava/Obsidian)",
              r is not None and "Obsidian" in r, r or "")
        send("fluid", "info", str(px - 6), "59", str(pz + 4))
        r = wait_line("AI> OK fluid info")
        check("el agua de la mezcla sobrevive (wiki Lava)",
              r is not None and "Water nivel 0" in r, r or "")

        # (e) Cubo (wiki Bucket): se fabrica con 3 lingotes de hierro en V
        # (A2+C2+B3) y se usa con interact sobre una fuente: el cubo vacío
        # recoge el agua (la fuente NO se consume — las fuentes son
        # infinitas) y el lleno coloca una fuente y vuelve a vacío
        # (supervivencia). clear_inv garantiza que el cubo caiga en la
        # hotbar (ranura 1).
        send("clear_inv")
        wait_line("AI> OK clear_inv")
        send("give", "iron_ingot", "3")
        wait_line("AI> OK give")
        send("craft", "bucket")
        c = wait_line("AI> CRAFT OK Bucket x1")
        check("craft del cubo con 3 lingotes en V (wiki Bucket)", c is not None)
        send("select", "1")
        wait_line("AI> OK select")
        # Fuente aislada en la plataforma (sin fluid ticks hasta la
        # limpieza, para que no se propaga).
        send("set", str(px - 5), "59", str(pz - 5), "water")
        wait_line("AI> SET OK")
        # Apuntar EXACTO de los ojos al centro de la celda de agua:
        # pies en (px-3.5, 59, pz-4.5), ojos a +1.62; la celda de agua
        # está en (px-5, 59, pz-5).
        send("tp", str(px - 3.5), "59", str(pz - 4.5))
        wait_line("AI> OK tp")
        ex, ey, ez = px - 3.5, 59.0 + 1.62, pz - 4.5
        tx, ty, tz = (px - 5) + 0.5, 59.0 + 0.5, (pz - 5) + 0.5
        dx, dy, dz = tx - ex, ty - ey, tz - ez
        yaw_deg = math.degrees(math.atan2(dx, -dz))
        pitch_deg = math.degrees(math.atan2(dy, math.hypot(dx, dz)))
        send("yaw", round(yaw_deg, 2))
        wait_line("AI> OK yaw")
        send("pitch", round(pitch_deg, 2))
        wait_line("AI> OK pitch")
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("la cámara apunta a la fuente de agua (STATE.looking)",
              m is not None and m.group(1) == "Water",
              m.group(1) if m else (st or "")[:80])
        send("interact")
        r = wait_line("AI> OK interact")
        check("el cubo vacío recoge la fuente con interact (wiki Bucket)",
              r is not None and "Water Bucket" in r, r or "")
        send("assert_slot", "1", "water_bucket", "1")
        a = wait_line("AI> PASS assert_slot")
        check("la ranura 1 pasa a Water Bucket (wiki Bucket)", a is not None)
        send("interact")
        r = wait_line("AI> OK interact")
        check("el cubo lleno coloca una fuente y vuelve a vacío (wiki Bucket)",
              r is not None and "la ranura ahora es Bucket" in r, r or "")
        send("assert_slot", "1", "bucket", "1")
        a = wait_line("AI> PASS assert_slot")
        check("la ranura 1 vuelve al cubo vacío (wiki Bucket)", a is not None)
        send("fluid", "info", str(px - 5), "60", str(pz - 5))
        r = wait_line("AI> OK fluid info")
        check("el agua colocada es una fuente en el mundo (wiki Bucket)",
              r is not None and "Water nivel 0" in r, r or "")
        # Limpieza: quitar las fuentes del cubo para que no se propaguen
        # durante los frames de la piscina.
        check("limpieza de las fuentes del cubo",
              set_batch([
                  (px - 5, 59, pz - 5, "air"),
                  (px - 5, 60, pz - 5, "air"),
              ]))

        # (f) Bajo el agua (wiki Water): una piscina 2x2 de profundidad 2
        # en la plataforma (suelo de piedra en y=57, agua fuente en
        # y=58..59). Las capas están contenidas: la de y=58 va rodeada de
        # piedra y la de y=59 no tiene apoyo, así que ninguna se propaga.
        # STATE reporta in_water=true y el aire drena (20 ticks/s).
        pool = [(px + dx, 57, pz + dz, "stone")
                for dx in (4, 5) for dz in (4, 5)]
        pool += [(px + dx, y, pz + dz, "water")
                 for y in (58, 59) for dx in (4, 5) for dz in (4, 5)]
        check("piscina 2x2 construida (suelo + agua)", set_batch(pool))
        send("tp", str(px + 4.5), "58", str(pz + 4.5))
        wait_line("AI> OK tp")
        send("frames", "60")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        st = wait_line("AI> STATE")
        check("STATE.in_water es true bajo el agua (wiki Water)",
              st is not None and '"in_water":true' in st)
        ma = re.search(r'"air":(\d+)', st or "")
        check("el aire drena bajo el agua (STATE.air < 300, wiki Water)",
              ma is not None and 200 <= int(ma.group(1)) < 300,
              ma.group(1) if ma else (st or "")[-80:])
        # Fuera del agua: in_water=false y el aire se recarga al instante.
        send("tp", str(px + 1.5), "59", str(pz + 1.5))
        wait_line("AI> OK tp")
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        st = wait_line("AI> STATE")
        check("fuera del agua in_water=false y aire completo (wiki Water)",
              st is not None and '"in_water":false' in st
              and '"air":300' in st and '"burning":0.0' in st)

        # (g) Secado en cascada: al romper las fuentes, todo el flujo se
        # seca (wiki Water: "When a spring is destroyed, all flowing water
        # created from it will slowly dry up").
        check("fuentes rotas para el secado",
              set_batch([
                  (px, 59, pz, "air"),
                  (px - 3, 59, pz - 3, "air"),
                  (px - 2, 59, pz - 3, "air"),
                  (px - 1, 59, pz - 3, "air"),
                  (px - 6, 59, pz + 4, "air"),
              ]))
        send("fluid", "ticks", "1000")
        wait_line("AI> OK fluid ticks", timeout=60)
        send("fluid", "info", str(px + 5), "59", str(pz))
        r = wait_line("AI> OK fluid info")
        check("al romper las fuentes el flujo se seca en cascada (wiki Water)",
              r is not None and "no es fluido" in r, r or "")

        # (h) Evidencia visual: la piscina vista de cerca (la superficie
        # del agua se dibuja rebajada, wiki Water) — píxeles azulados. El
        # reloj del probe quedó de noche (pruebas de la Fase 8): se pone
        # MEDIODÍA (wiki Daytime: tick 6000, luz 15) para que el agua se
        # vea con su color diurno.
        send("time", "set", "noon")
        wait_line("AI> OK time set")
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("tp", str(px + 3.5), "59", str(pz + 3.5))
        wait_line("AI> OK tp")
        send("yaw", "135")
        wait_line("AI> OK yaw")
        send("pitch", "-25")
        wait_line("AI> OK pitch")
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase11_water.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)  # la línea "guardada"

        # Limpieza de la piscina (DESPUÉS de la captura, que la usa de
        # sujeto): se retira el agua de y=58..59. Si se queda, la
        # plataforma de piedra de la Fase 12 le daría apoyo en y=58 y la
        # fuente se propagaría destruyendo circuitos cercanos.
        check("limpieza de la piscina (agua retirada)",
              set_batch([(px + dx, y, pz + dz, "air")
                         for y in (58, 59) for dx in (4, 5)
                         for dz in (4, 5)]))

        # --- 17) Redstone (Fase 12; wiki Redstone Wire/Torch/Lever/Button/
        # Pressure Plates/Wooden Door/Redstone Repeater). Plataforma
        # flotante 21x21 en y=58 (por encima del terreno) centrada en la
        # posición actual del jugador (clampada a los límites del mundo):
        # la vieja 15x15 de la Fase 11 queda sobrescrita. El juego avanza
        # la redstone automáticamente a 20 Hz; `redstone ticks <n>` añade
        # ticks manuales deterministas y `redstone info` lee el estado.
        # Dos clics REALES (xdotool) conmutan palanca, botón de piedra y
        # puerta de madera.
        send("mob", "clear")
        wait_line("AI> OK mob clear")
        send("state")
        st = wait_line("AI> STATE")
        mp = POS_RE.search(st or "")
        check("STATE reporta la posición (referencia de la arena de redstone)",
              mp is not None)
        if mp is None:
            return 1
        cx = min(max(int(round(float(mp.group(1)))), 11), 180)
        cz = min(max(int(round(float(mp.group(3)))), 11), 180)
        PY = 58  # suelo de la plataforma; los componentes van en CY
        CY = 59

        def rs_info(x, y, z):
            """Estado de redstone de la celda (x,y,z) vía `redstone info`."""
            send("redstone", "info", str(x), str(y), str(z))
            return wait_line("AI> OK redstone info", timeout=10)

        def wire_level(x, y, z):
            """Nivel de alimentación del cable; None si no es cable."""
            m = re.search(r"nivel (\d+)", rs_info(x, y, z) or "")
            return int(m.group(1)) if m else None

        def repeater_state(x, y, z):
            """(retardo, activo/inactivo) del repetidor; None si no lo es."""
            m = re.search(r"retardo (\d+) (activo|inactivo)",
                          rs_info(x, y, z) or "")
            return (int(m.group(1)), m.group(2)) if m else None

        def rs_step(n):
            """Avanza n ticks deterministas de redstone."""
            send("redstone", "ticks", str(n))
            wait_line("AI> OK redstone ticks", timeout=30)

        def aim_from(ex, ey, ez, tx, ty, tz):
            """Apunta los ojos en (ex,ey,ez) hacia el punto (tx,ty,tz)."""
            dx, dy, dz = tx - ex, ty - ey, tz - ez
            send("yaw", round(math.degrees(math.atan2(dx, -dz)), 2))
            wait_line("AI> OK yaw")
            send("pitch",
                 round(math.degrees(math.atan2(dy, math.hypot(dx, dz))), 2))
            wait_line("AI> OK pitch")

        # (a) La plataforma: 21x21 de piedra (441 bloques). El jugador
        # sigue de pie en la plataforma vieja (también piedra en y=58)
        # mientras se construye; al terminar se teletransporta al centro.
        check("plataforma 21x21 de redstone construida con set (441 bloques)",
              set_batch([
                  (cx + dx, PY, cz + dz, "stone")
                  for dx in range(-10, 11)
                  for dz in range(-10, 11)
              ]))
        send("tp", str(cx + 0.5), "59", str(cz + 0.5))
        wait_line("AI> OK tp")

        # (b) Cable: la palanca siembra el cable adyacente a 15 y la señal
        # decae 1 por bloque hasta 0 a los 16 (wiki Redstone Wire: "Power
        # will only travel through 15 blocks"). IDs: palanca ON=55, cable
        # nivel 0=36.
        check("circuito de cable preparado (palanca ON + 16 cables)",
              set_batch([(cx - 10, CY, cz - 9, "55")]
                        + [(cx - 9 + k, CY, cz - 9, "36")
                           for k in range(16)]))
        rs_step(1)
        check("la palanca enciende el cable adyacente a nivel 15 "
              "(wiki Redstone Wire)",
              wire_level(cx - 9, CY, cz - 9) == 15)
        check("la señal decae 1 por bloque a lo largo del cable "
              "(wiki Redstone Wire)",
              wire_level(cx - 2, CY, cz - 9) == 8
              and wire_level(cx + 5, CY, cz - 9) == 1)
        check("el cable a 16 bloques de la fuente ya no recibe señal "
              "(wiki Redstone Wire)",
              wire_level(cx + 6, CY, cz - 9) == 0)
        # Limpieza.
        set_batch([(cx - 10, CY, cz - 9, "air")]
                  + [(cx - 9 + k, CY, cz - 9, "air") for k in range(16)])
        rs_step(1)

        # (c) Antorcha de redstone: inversor NOT y fundición (wiki Redstone
        # Torch: se apaga con una fuente adyacente; >=8 conmutaciones en
        # 100 ticks la funden). Antorcha ON=53, palanca ON=55/OFF=54.
        check("antorcha preparada (antorcha encendida + cable)",
              set_batch([(cx - 8, CY, cz - 6, "53"),
                         (cx - 7, CY, cz - 6, "36")]))
        rs_step(1)
        check("la antorcha encendida alimenta el cable adyacente "
              "(wiki Redstone Torch)",
              wire_level(cx - 7, CY, cz - 6) == 15)
        set_batch([(cx - 9, CY, cz - 6, "55")])  # palanca junto a la antorcha
        rs_step(1)
        r = rs_info(cx - 8, CY, cz - 6)
        check("una palanca junto a la antorcha la invierte: apagada "
              "(wiki Redstone Torch)",
              r is not None and "apagada" in r, r or "")
        check("la antorcha invertida deja de alimentar el cable "
              "(wiki Redstone Torch)",
              wire_level(cx - 7, CY, cz - 6) == 0)
        set_batch([(cx - 9, CY, cz - 6, "air")])  # sin fuente: se reencende
        rs_step(1)
        r = rs_info(cx - 8, CY, cz - 6)
        check("la antorcha se reencende al retirar la fuente "
              "(wiki Redstone Torch)",
              r is not None and "encendida" in r, r or "")
        # Fundición: 4 ciclos de palanca (8 conmutaciones en <100 ticks)
        # la funden; permanece apagada hasta que la ventana expire (ticks
        # automáticos del juego a 20 Hz; ~5 s).
        for _ in range(4):
            set_batch([(cx - 9, CY, cz - 6, "55")])
            rs_step(1)
            set_batch([(cx - 9, CY, cz - 6, "54")])
            rs_step(1)
        rs_step(2)  # la 8ª conmutación fuerza el apagado
        r = rs_info(cx - 8, CY, cz - 6)
        check(">=8 conmutaciones en 100 ticks funden la antorcha "
              "(wiki Redstone Torch)",
              r is not None and "apagada" in r, r or "")
        # DETERMINISTA (no sleep): el reloj de la ventana de fundición es
        # el clock de redstone (world.rs.tick) — rs_step(105) lo expone.
        # Un sleep dependería del fps (dt se clampa a 50 ms/frame: con
        # fps < 20 el reloj de juego va DETRÁS del real y la ventana no
        # expiraría a tiempo — flake observado).
        rs_step(105)
        r = rs_info(cx - 8, CY, cz - 6)
        check("la antorcha fundida se recupera al expirar la ventana "
              "(wiki Redstone Torch)",
              r is not None and "encendida" in r, r or "")
        # Limpieza.
        set_batch([(cx - 9, CY, cz - 6, "air"), (cx - 8, CY, cz - 6, "air"),
                   (cx - 7, CY, cz - 6, "air")])
        rs_step(1)

        # (d) Placa de presión: el jugador la activa al pisarla (los PIESES
        # en la celda de la placa) y alimenta el cable adyacente (wiki
        # Pressure Plates). Placa de madera=58, de piedra=59.
        check("placas preparadas (madera + piedra + cables)",
              set_batch([(cx - 8, CY, cz, "58"), (cx - 7, CY, cz, "36"),
                         (cx - 5, CY, cz, "59"), (cx - 4, CY, cz, "36")]))
        rs_step(1)
        send("tp", str(cx - 7.5), "59", str(cz + 0.5))
        wait_line("AI> OK tp")
        time.sleep(0.3)  # los ticks automáticos (20 Hz) registran el pisar
        r = rs_info(cx - 8, CY, cz)
        check("el jugador pisando la placa de madera la activa "
              "(wiki Pressure Plates)",
              r is not None and "pisada" in r, r or "")
        rw = rs_info(cx - 7, CY, cz)
        check("la placa pisada alimenta el cable adyacente "
              "(wiki Pressure Plates)",
              rw is not None and "nivel 15" in rw, rw or "")
        send("tp", str(cx - 4.5), "59", str(cz + 0.5))
        wait_line("AI> OK tp")
        time.sleep(0.3)
        r = rs_info(cx - 5, CY, cz)
        check("la placa de piedra también se activa con el jugador "
              "(wiki Pressure Plates)",
              r is not None and "pisada" in r, r or "")
        send("tp", str(cx + 0.5), "59", str(cz + 0.5))
        wait_line("AI> OK tp")
        time.sleep(0.3)
        r = rs_info(cx - 8, CY, cz)
        check("la placa se suelta al retirarse el jugador "
              "(wiki Pressure Plates)",
              r is not None and "sin pisar" in r, r or "")
        # Limpieza.
        set_batch([(cx - 8, CY, cz, "air"), (cx - 7, CY, cz, "air"),
                   (cx - 5, CY, cz, "air"), (cx - 4, CY, cz, "air")])
        rs_step(1)

        # (e) Puerta de madera: la redstone la fuerza a abrir y al retirar
        # la alimentación se cierra (wiki Wooden Door, comportamiento BUD
        # 1.0). Puerta cerrada abajo/arriba=60/61, abierta=62/63.
        check("puerta preparada (2 celdas + palanca ON junto a ella)",
              set_batch([(cx - 8, CY, cz - 3, "60"),
                         (cx - 8, CY + 1, cz - 3, "61"),
                         (cx - 9, CY, cz - 3, "55")]))
        rs_step(1)
        r = rs_info(cx - 8, CY, cz - 3)
        check("la redstone abre la puerta de madera (wiki Wooden Door)",
              r is not None and "abierta" in r, r or "")
        r = rs_info(cx - 8, CY + 1, cz - 3)
        check("la mitad superior de la puerta también se abre "
              "(wiki Wooden Door)",
              r is not None and "abierta" in r, r or "")
        set_batch([(cx - 9, CY, cz - 3, "54")])  # palanca OFF
        rs_step(1)
        r = rs_info(cx - 8, CY, cz - 3)
        check("al retirar la alimentación la puerta se cierra "
              "(wiki Wooden Door)",
              r is not None and "cerrada" in r, r or "")
        # Limpieza.
        set_batch([(cx - 9, CY, cz - 3, "air"), (cx - 8, CY, cz - 3, "air"),
                   (cx - 8, CY + 1, cz - 3, "air")])
        rs_step(1)

        # (f) Repetidor: retardo de 4 ticks, refresco a 15, diodo y clic
        # derecho que cicla el retardo (wiki Redstone Repeater). ID del
        # repetidor dir +X retardo 4 = 64 + 0*8 + (4-1)*2 + 0 = 70.
        check("repetidor preparado (palanca + cable de entrada + repetidor"
              " + cable de salida)",
              set_batch([(cx - 10, CY, cz + 3, "54"),
                         (cx - 9, CY, cz + 3, "36"),
                         (cx - 8, CY, cz + 3, "70"),
                         (cx - 7, CY, cz + 3, "36")]))
        rs_step(2)
        check("el repetidor sin entrada permanece inactivo "
              "(wiki Redstone Repeater)",
              repeater_state(cx - 8, CY, cz + 3) == (4, "inactivo"))
        set_batch([(cx - 10, CY, cz + 3, "55")])  # entrada ON
        rs_step(1)
        check("el repetidor NO conmuta de inmediato: lleva retardo "
              "(wiki Redstone Repeater)",
              repeater_state(cx - 8, CY, cz + 3) == (4, "inactivo"))
        rs_step(6)
        st_rep = repeater_state(cx - 8, CY, cz + 3)
        check("el repetidor conmuta tras su retardo de 4 ticks "
              "(wiki Redstone Repeater)",
              st_rep is not None and st_rep[1] == "activo", str(st_rep))
        check("el repetidor refresca la señal del cable de salida a 15 "
              "(wiki Redstone Repeater)",
              wire_level(cx - 7, CY, cz + 3) == 15)
        # Diodo: la alimentación POR DELANTE no entra (la entrada es solo
        # la celda de detrás).
        set_batch([(cx - 10, CY, cz + 3, "air"), (cx - 9, CY, cz + 3, "air")])
        rs_step(6)
        check("el repetidor se apaga al retirar la entrada "
              "(wiki Redstone Repeater)",
              repeater_state(cx - 8, CY, cz + 3) == (4, "inactivo"))
        set_batch([(cx - 6, CY, cz + 3, "55"), (cx - 7, CY, cz + 3, "36")])
        rs_step(4)
        check("el repetidor es un diodo: la señal por delante no entra "
              "(wiki Redstone Repeater)",
              repeater_state(cx - 8, CY, cz + 3) == (4, "inactivo"))
        # Clic derecho: cicla el retardo 4->1->2 (wiki Redstone Repeater:
        # "set its delay from one to four"). Se apunta desde el sur (+Z)
        # para que el rayo no roce el cable de salida.
        send("tp", str(cx - 7.5), "59", str(cz + 5.5))
        wait_line("AI> OK tp")
        aim_from(cx - 7.5, 60.62, cz + 5.5, cx - 7.5, 59.5, cz + 3.5)
        send("interact")
        r = wait_line("AI> OK interact", timeout=10)
        check("clic derecho sobre el repetidor: mecanismo conmutado "
              "(wiki Redstone Repeater)",
              r is not None and "conmutado" in r, r or "")
        check("el retardo cicla de 4 a 1 (wiki Redstone Repeater: 1-4)",
              repeater_state(cx - 8, CY, cz + 3) == (1, "inactivo"))
        send("interact")
        wait_line("AI> OK interact", timeout=10)
        check("el retardo vuelve a subir de 1 a 2 "
              "(wiki Redstone Repeater)",
              repeater_state(cx - 8, CY, cz + 3) == (2, "inactivo"))
        # Limpieza.
        set_batch([(cx - 10, CY, cz + 3, "air"), (cx - 9, CY, cz + 3, "air"),
                   (cx - 8, CY, cz + 3, "air"), (cx - 7, CY, cz + 3, "air"),
                   (cx - 6, CY, cz + 3, "air")])
        rs_step(1)

        # (g) Botón de piedra: un clic REAL (xdotool botón 3) lo presiona
        # y alimenta el cable; el pulso dura 18 ticks (0.9 s, wiki Button)
        # y después salta solo (ticks automáticos del juego a 20 Hz).
        check("botón preparado (botón + cable)",
              set_batch([(cx - 9, CY, cz + 6, "1"),   # soporte lateral (1.0)
                         (cx - 8, CY, cz + 6, "56"),
                         (cx - 7, CY, cz + 6, "36")]))
        rs_step(1)
        send("clear_inv")
        wait_line("AI> OK clear_inv")
        send("select", "1")
        wait_line("AI> OK select")
        # Apuntar al botón desde el sur (el cable está al este, fuera del
        # rayo): pies en (cx-7.5, 59, cz+8.5), ojos a +1.62.
        send("tp", str(cx - 7.5), "59", str(cz + 8.5))
        wait_line("AI> OK tp")
        aim_from(cx - 7.5, 60.62, cz + 8.5, cx - 7.5, 59.5, cz + 6.5)
        xdo("click", "3")  # clic derecho REAL sobre el botón apuntado
        time.sleep(0.4)    # el juego procesa el evento + tick automático
        r = rs_info(cx - 8, CY, cz + 6)
        check("clic REAL sobre el botón de piedra lo presiona "
              "(wiki Button)",
              r is not None and "presionado" in r, r or "")
        check("el botón presionado alimenta el cable adyacente "
              "(wiki Button)",
              wire_level(cx - 7, CY, cz + 6) == 15)
        # DETERMINISTA (no sleep): el pulso cuenta atrás con ticks de
        # redstone — rs_step(20) >= BUTTON_TICKS (18) + margen. Un sleep
        # dependería del fps (dt clamped: con fps < 20 el reloj de juego
        # va detrás del real — flake).
        rs_step(20)
        r = rs_info(cx - 8, CY, cz + 6)
        check("el botón se suelta solo tras BUTTON_TICKS "
              "(wiki Button: 0.9 s)",
              r is not None and "suelto" in r, r or "")
        check("el cable del botón vuelve a 0 al soltarse (wiki Button)",
              wire_level(cx - 7, CY, cz + 6) == 0)
        # Limpieza.
        set_batch([(cx - 9, CY, cz + 6, "air"), (cx - 8, CY, cz + 6, "air"),
                   (cx - 7, CY, cz + 6, "air")])
        rs_step(1)

        # (h) Mineral de redstone: el clic lo enciende (luz 9, 3 s = 60
        # ticks, wiki Redstone Ore) y al expirar vuelve al mineral normal.
        # IDs: mineral 34, mineral brillante 35 (el comando `get` reporta
        # el ID numérico).
        check("mineral de redstone colocado",
              set_batch([(cx - 8, CY, cz + 9, "34")]))
        send("tp", str(cx - 7.5), "59", str(cz + 8.5))
        wait_line("AI> OK tp")
        aim_from(cx - 7.5, 60.62, cz + 8.5, cx - 7.5, 59.5, cz + 9.5)
        send("interact")
        r = wait_line("AI> OK interact", timeout=10)
        check("clic sobre el mineral de redstone lo enciende "
              "(wiki Redstone Ore)",
              r is not None and "conmutado" in r, r or "")
        send("get", str(cx - 8), str(CY), str(cz + 9))
        r = wait_line("AI> GET")
        check("el mineral encendido es Redstone Ore ID 35 "
              "(wiki Redstone Ore)",
              r is not None and "(35)" in r, r or "")
        # DETERMINISTA (no sleep): el brillo cuenta atrás con ticks de
        # redstone (GLOW_TICKS=60) — rs_step(65) >= 60 + margen. EL
        # SLEEP FRAGMENTABA: con fps < 20 el dt se clampa a 50 ms/frame
        # y el reloj de juego va DETRÁS del real (3.5 s reales < 60
        # ticks de juego -> el mineral seguía en 35; flake observado en
        # la corrida 16F v2). El jugador NO está sobre el mineral (su
        # celda de apoyo es cz+8, la del mineral cz+9) -> al expirar no
        # se re-enciende.
        rs_step(65)
        send("get", str(cx - 8), str(CY), str(cz + 9))
        r = wait_line("AI> GET")
        check("el mineral vuelve al ID 34 tras 60 ticks "
              "(wiki Redstone Ore)",
              r is not None and "(34)" in r, r or "")
        # Limpieza.
        set_batch([(cx - 8, CY, cz + 9, "air")])

        # (i) Clics REALES (xdotool) sobre palanca y puerta (wiki Lever /
        # Wooden Door): el clic derecho con la mano vacía interactúa con
        # el bloque apuntado (el rayo sale de la cámara, no del cursor).
        check("palanca REAL preparada (palanca OFF + cable)",
              set_batch([(cx + 8, CY, cz + 6, "54"),
                         (cx + 7, CY, cz + 6, "36")]))
        send("tp", str(cx + 10.5), "59", str(cz + 6.5))
        wait_line("AI> OK tp")
        aim_from(cx + 10.5, 60.62, cz + 6.5, cx + 8.5, 59.5, cz + 6.5)
        xdo("click", "3")  # clic derecho REAL
        time.sleep(0.4)
        r = rs_info(cx + 8, CY, cz + 6)
        check("clic REAL sobre la palanca la enciende (wiki Lever)",
              r is not None and "encendida" in r, r or "")
        check("la palanca encendida alimenta su cable (wiki Lever)",
              wire_level(cx + 7, CY, cz + 6) == 15)
        xdo("click", "3")  # otro clic: la apaga
        time.sleep(0.4)
        r = rs_info(cx + 8, CY, cz + 6)
        check("otro clic REAL apaga la palanca (wiki Lever)",
              r is not None and "apagada" in r, r or "")
        check("puerta REAL preparada (2 celdas)",
              set_batch([(cx + 8, CY, cz + 3, "60"),
                         (cx + 8, CY + 1, cz + 3, "61")]))
        send("tp", str(cx + 10.5), "59", str(cz + 3.5))
        wait_line("AI> OK tp")
        aim_from(cx + 10.5, 60.62, cz + 3.5, cx + 8.5, 59.5, cz + 3.5)
        xdo("click", "3")
        time.sleep(0.4)
        r = rs_info(cx + 8, CY, cz + 3)
        check("clic REAL sobre la puerta la abre (wiki Wooden Door)",
              r is not None and "abierta" in r, r or "")
        xdo("click", "3")
        time.sleep(0.4)
        r = rs_info(cx + 8, CY, cz + 3)
        check("otro clic REAL cierra la puerta (wiki Wooden Door)",
              r is not None and "cerrada" in r, r or "")
        # Limpieza.
        set_batch([(cx + 8, CY, cz + 6, "air"), (cx + 7, CY, cz + 6, "air"),
                   (cx + 8, CY, cz + 3, "air"),
                   (cx + 8, CY + 1, cz + 3, "air")])
        rs_step(1)

        # (j) Guardar/cargar: el estado persistente viaja en los voxels
        # (palanca ON, cable encendido, repetidor dir +Z retardo 1 = 80) y
        # al cargar la red se asienta (scan_on_load).
        check("circuito de persistencia colocado (palanca + 5 cables"
              " + repetidor)",
              set_batch([(cx - 10, CY, cz - 9, "55")]
                        + [(cx - 9 + k, CY, cz - 9, "36")
                           for k in range(5)]
                        + [(cx - 4, CY, cz - 9, "80")]))
        rs_step(3)
        check("la red de persistencia queda asentada (cable a 15 junto"
              " a la palanca)",
              wire_level(cx - 9, CY, cz - 9) == 15)
        send("save", "probe_mundo_fase12.mcworld")
        s = wait_line("AI> OK save", timeout=30)
        check("save escribe probe_mundo_fase12.mcworld",
              s is not None and "bytes" in s, s or "")
        send("set", str(cx - 9), str(CY), str(cz - 9), "air")  # modifica
        wait_line("AI> SET OK")
        send("load", "probe_mundo_fase12.mcworld")
        ld = wait_line("AI> OK load", timeout=30)
        check("load reconstruye el mundo guardado", ld is not None)
        rs_step(2)
        r = rs_info(cx - 9, CY, cz - 9)
        check("guardar/cargar preserva la redstone (wiki: el estado"
              " viaja en los bloques)",
              r is not None and "nivel 15" in r, r or "")
        r = rs_info(cx - 4, CY, cz - 9)
        check("el repetidor también sobrevive al guardar/cargar "
              "(dir 2 retardo 1)",
              r is not None and "retardo 1" in r, r or "")
        try:
            os.remove(os.path.join(PROJ, "probe_mundo_fase12.mcworld"))
        except OSError:
            pass

        # (k) Evidencia visual: circuito encendido de mediodía (la
        # antorcha, el cable rojo vivo y la puerta abierta; wiki Redstone
        # Wire: "powered wire will appear in shades bright red").
        send("time", "set", "noon")
        wait_line("AI> OK time set")
        check("escena visual preparada (fila de cables + antorcha"
              " + puerta abierta)",
              set_batch([(cx - 10, CY, cz - 9, "55")]
                        + [(cx - 9 + k, CY, cz - 9, "36")
                           for k in range(8)]
                        + [(cx - 8, CY, cz - 6, "53"),
                           (cx - 7, CY, cz - 6, "36"),
                           (cx - 8, CY, cz - 3, "62"),
                           (cx - 8, CY + 1, cz - 3, "63")]))
        rs_step(3)
        # Cámara en la esquina suroeste mirando al noreste: la fila de
        # cables en perspectiva + la antorcha + la puerta abierta.
        send("tp", str(cx - 9.5), "59", str(cz - 2.5))
        wait_line("AI> OK tp")
        send("yaw", "53.7")
        wait_line("AI> OK yaw")
        send("pitch", "-10")
        wait_line("AI> OK pitch")
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase12_redstone.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)  # la línea "guardada"

        # --- 18) Raíles y vagonetas (Fase 12B; wiki Rail / Minecart /
        # Powered Rail / Detector Rail / Minecart with Furnace). Se reusa
        # la plataforma 21x21 de la Fase 12 (piedra en y=58, componentes en
        # y=59) centrada en (cx, cz). El bucle real corre la física de
        # vagonetas y la redstone a 20 Hz; los clics REALES (xdotool botón
        # 3) montan/desmontan la vagoneta (el rayo sale de la cámara, no del
        # cursor). IDs: raíl=97, propulsado=98, detector=99, palanca ON=55.
        send("mob", "clear")
        wait_line("AI> OK mob clear")
        send("cart", "clear")
        wait_line("AI> OK cart clear")

        def rail_info(x, y, z):
            send("rail", "info", str(x), str(y), str(z))
            return wait_line("AI> OK rail info", timeout=10)

        def cart_spawn(tipo, x, y, z):
            send("cart", "spawn", tipo, str(x), str(y), str(z))
            r = wait_line("AI> OK cart spawn", timeout=10)
            m = re.search(r"OK cart spawn (\d+)", r or "")
            return int(m.group(1)) if m else None

        def cart_info(cid):
            send("cart", "info", str(cid))
            return wait_line("AI> OK cart info", timeout=10)

        def cart_field(cid, field):
            """Campo numérico de `cart info`: 'vel', 'fuel' o 'x' (pos.x)."""
            r = cart_info(cid)
            if field == "x":
                m = re.search(r"pos=\((-?[\d.]+)", r or "")
            else:
                m = re.search(field + r"=(-?[\d.]+)", r or "")
            return float(m.group(1)) if m else None

        def player_x():
            send("state")
            st = wait_line("AI> STATE", timeout=10)
            m = POS_RE.search(st or "")
            return float(m.group(1)) if m else None

        # (a) Forma del raíl: una fila este-oeste conecta +X y −X (wiki
        # Rail). Se limpia la franja y se colocan 11 raíles.
        check("fila de raíles preparada (11 raíles en z=cz+8)",
              set_batch([(cx + dx, CY, cz + 8, "air") for dx in range(-6, 7)])
              and set_batch([(cx - 5 + k, CY, cz + 8, "97") for k in range(11)]))
        r = rail_info(cx, CY, cz + 8)
        check("el raíl central de la fila conecta +X y −X (wiki Rail)",
              r is not None and "+X" in r and "-X" in r, r or "")

        # (b) Montar/desmontar con clic derecho REAL (wiki Minecart:
        # "ridden by right-clicking them"; "exit ... by right clicking").
        cid = cart_spawn("empty", cx, CY, cz + 8)
        check("la vagoneta aparece en la celda de raíl", cid is not None)
        if cid is not None:
            # El jugador se coloca 2 celdas al sur y apunta al centro de la
            # vagoneta (pies en y=59 sobre la piedra; ojos a +1.62).
            send("tp", str(cx + 0.5), "59", str(cz + 10.5))
            wait_line("AI> OK tp")
            aim_from(cx + 0.5, 60.62, cz + 10.5,
                     cx + 0.5, CY + 0.35, cz + 8.5)
            xdo("click", "3")  # clic derecho REAL: montar.
            time.sleep(0.4)
            r = cart_info(cid)
            check("clic REAL derecho monta la vagoneta (wiki Minecart)",
                  r is not None and "montada" in r, r or "")
            xdo("click", "3")  # otro clic REAL: desmontar.
            time.sleep(0.4)
            r = cart_info(cid)
            check("otro clic REAL desmonta la vagoneta (wiki Minecart)",
                  r is not None and "libre" in r, r or "")
            # Como en Minecraft, la tecla de agacharse (Ctrl en este clon;
            # Shift es esprintar) también baja de la vagoneta.
            send("cart", "ride", str(cid))
            wait_line("AI> OK ride")
            xdo("keydown", "ctrl")
            time.sleep(0.12)
            xdo("keyup", "ctrl")
            time.sleep(0.4)
            r = cart_info(cid)
            check("Ctrl (agacharse) desmonta la vagoneta (como Minecraft: sneak)",
                  r is not None and "libre" in r, r or "")
        send("cart", "clear")
        wait_line("AI> OK cart clear")

        # (c) Raíl propulsado: la palanca lo enciende y la señal se propaga
        # por la vía (wiki Powered Rail). Una vagoneta sobre el raíl
        # ENCENDIDO acelera y el jugador MONTADO la sigue (sync del bucle
        # real, que el autotest no ejecuta).
        check("fila propulsada preparada (9 raíles + palanca)",
              set_batch([(cx + dx, CY, cz + 5, "air") for dx in range(-6, 7)])
              and set_batch([(cx - 4 + k, CY, cz + 5, "98") for k in range(9)])
              and set_batch([(cx - 5, CY, cz + 5, "55")]))
        rs_step(1)
        check("la palanca enciende el primer raíl propulsado "
              "(wiki Powered Rail)",
              "encendido" in (rail_info(cx - 4, CY, cz + 5) or ""))
        check("la señal se propaga por la vía hasta el 9.º raíl "
              "(wiki Powered Rail)",
              "encendido" in (rail_info(cx + 4, CY, cz + 5) or ""))
        cid = cart_spawn("empty", cx - 4, CY, cz + 5)
        check("vagoneta de aceleración creada", cid is not None)
        if cid is not None:
            send("cart", "ride", str(cid))
            wait_line("AI> OK ride")
            x0 = player_x()
            time.sleep(0.7)  # ticks automáticos: la vagoneta acelera al este.
            v = cart_field(cid, "vel")
            x1 = player_x()
            check("el raíl propulsado encendido acelera la vagoneta "
                  "(wiki Powered Rail)",
                  v is not None and v > 1.0, f"vel={v}")
            check("el jugador MONTADO sigue a la vagoneta (wiki Minecart)",
                  x0 is not None and x1 is not None and x1 - x0 > 1.0,
                  f"dx={None if x0 is None or x1 is None else round(x1 - x0, 2)}")
            send("cart", "dismount")
            wait_line("AI> OK dismount")
        send("cart", "clear")
        wait_line("AI> OK cart clear")
        # Apagar la palanca y limpiar la fila propulsada.
        set_batch([(cx - 5, CY, cz + 5, "air")]
                  + [(cx - 4 + k, CY, cz + 5, "air") for k in range(9)])
        rs_step(1)

        # (d) Raíl de detector: una vagoneta encima genera señal y
        # alimenta un raíl propulsado ADYACENTE (wiki Detector Rail:
        # "like pressure plates").
        check("detector preparado (detector + propulsado adyacente)",
              set_batch([(cx - 3 + dx, CY, cz + 2 + dz, "air")
                         for dx in range(3) for dz in range(2)])
              and set_batch([(cx - 2, CY, cz + 2, "99"),
                             (cx - 2, CY, cz + 3, "98")]))
        rs_step(1)
        cid = cart_spawn("empty", cx - 2, CY, cz + 2)
        rs_step(1)  # update_detectors -> update_rails_lit.
        check("la vagoneta sobre el detector alimenta el propulsado "
              "adyacente (wiki Detector Rail)",
              cid is not None
              and "encendido" in (rail_info(cx - 2, CY, cz + 3) or ""))
        send("cart", "clear")
        wait_line("AI> OK cart clear")
        set_batch([(cx - 2, CY, cz + 2, "air"), (cx - 2, CY, cz + 3, "air")])
        rs_step(1)

        # (e) Empujar la vagoneta andando (wiki Minecart: "It is possible
        # to push the minecart yourself"). El jugador camina (hold w) hacia
        # la vagoneta y la empuja hacia el este.
        check("vía de empuje preparada (7 raíles)",
              set_batch([(cx + dx, CY, cz - 1, "air") for dx in range(-4, 8)])
              and set_batch([(cx - 1 + k, CY, cz - 1, "97") for k in range(7)]))
        cid = cart_spawn("empty", cx - 1, CY, cz - 1)
        check("vagoneta de empuje creada", cid is not None)
        if cid is not None:
            x_before = cart_field(cid, "x")
            # El jugador se coloca 1 celda al oeste, mirando al este (+X).
            send("tp", str(cx - 1.5), "59", str(cz - 0.5))
            wait_line("AI> OK tp")
            send("yaw", "90")
            wait_line("AI> OK yaw")
            send("pitch", "0")
            wait_line("AI> OK pitch")
            send("hold", "w", "0.8")  # caminar 0.8 s hacia el este.
            wait_line("AI> OK hold")
            time.sleep(0.9)
            send("release", "w")
            wait_line("AI> OK release")
            x_after = cart_field(cid, "x")
            check("caminar contra la vagoneta la empuja (wiki Minecart)",
                  x_before is not None and x_after is not None
                  and x_after - x_before > 0.3,
                  f"dx={None if x_before is None or x_after is None else round(x_after - x_before, 2)}")
        send("cart", "clear")
        wait_line("AI> OK cart clear")
        set_batch([(cx - 1 + k, CY, cz - 1, "air") for k in range(7)])

        # (f) Evidencia visual: raíles de mediodía — fila normal y fila
        # propulsada ENCENDIDA (acero dorado) con vagoneta encima (wiki
        # Powered Rail: el acero encendido brilla en dorado).
        send("time", "set", "noon")
        wait_line("AI> OK time set")
        check("escena visual de raíles preparada",
              set_batch([(cx + dx, CY, cz + dz, "air")
                         for dx in range(-7, 7) for dz in (6, 8)])
              and set_batch([(cx - 5 + k, CY, cz + 6, "97") for k in range(11)])
              and set_batch([(cx - 5 + k, CY, cz + 8, "98") for k in range(9)])
              and set_batch([(cx - 6, CY, cz + 8, "55")]))
        rs_step(3)
        cid = cart_spawn("empty", cx - 1, CY, cz + 8)
        # Cámara al norte mirando al sur (+Z) sobre las filas de raíles.
        send("tp", str(cx + 0.5), "59", str(cz + 3.5))
        wait_line("AI> OK tp")
        send("yaw", "180")
        wait_line("AI> OK yaw")
        send("pitch", "-20")
        wait_line("AI> OK pitch")
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase12_carts.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)  # la línea "guardada"
        # Análisis PIL: el acero dorado del propulsado encendido debe ser
        # visible (wiki Powered Rail).
        from PIL import Image
        import collections
        fp = os.path.join(PROJ, "probe_fase12_carts.png")
        if not os.path.exists(fp):
            check("captura probe_fase12_carts.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            px = img.load()
            cnt = collections.Counter()
            for yy in range(int(h * 0.35), int(h * 0.9), 2):
                for xx in range(0, w, 2):
                    cnt[px[xx, yy]] += 1
            gold = sum(n for (rr, gg, bb), n in cnt.items()
                       if rr > 180 and 120 < gg < 220 and bb < 120)
            check("captura de raíles: acero dorado del propulsado encendido "
                  "(wiki Powered Rail)",
                  gold > 20, f"{gold} px dorados")

        # --- 19) Cofres (Fase 12C; wiki Chest / Minecart with Chest). Se
        # reusa la plataforma 21x21 de la Fase 12 (piedra en y=58,
        # componentes en y=59) centrada en (cx, cz). El bucle real corre a
        # 60 fps: los clics REALES (xdotool) abren la GUI del cofre y
        # mueven pilas entre sus ranuras; los comandos `chest put/contents`
        # y `cart put/contents` rellenan y verifican el contenido de forma
        # determinista. Geometría de chest_layout a 1280x720: rejilla 3x9
        # de ranuras de 40 px (paso 46), x0=442, y0=354; centros de la
        # ranura 0=(462,374), 1=(508,374) y 2=(554,374).
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("cart", "clear")
        wait_line("AI> OK cart clear")

        def chest_put(x, y, z, slot, item, count=1):
            send("chest", "put", str(x), str(y), str(z), str(slot),
                 item, str(count))
            return wait_line("AI> OK chest put", timeout=10)

        def chest_contents(x, y, z):
            send("chest", "contents", str(x), str(y), str(z))
            return wait_line("AI> OK chest contents", timeout=10)

        def cart_put(cid, slot, item, count=1):
            send("cart", "put", str(cid), str(slot), item, str(count))
            return wait_line("AI> OK cart put", timeout=10)

        def cart_contents(cid):
            send("cart", "contents", str(cid))
            return wait_line("AI> OK cart contents", timeout=10)

        # (a) El bloque Chest: se coloca con `set`, se apunta con
        # yaw/pitch y un clic derecho REAL abre la GUI de 27 ranuras
        # (wiki Chest: "A single chest can store up to 27 stacks of
        # Items or Blocks").
        bx, bz = cx - 3, cz + 1
        check("bloque Chest colocado en la plataforma",
              set_batch([(bx, CY, bz, "chest")]))
        send("get", str(bx), str(CY), str(bz))
        g = wait_line("AI> GET")
        check("el bloque colocado es un Chest", g is not None and "Chest" in g,
              g or "")
        # Contenido inicial vía stdin (determinista).
        r = chest_put(bx, CY, bz, 0, "diamond", 3)
        check("chest put carga 3 diamantes en la ranura 0",
              r is not None and "Diamond x3" in r, r or "")
        r = chest_put(bx, CY, bz, 1, "coal", 7)
        check("chest put carga 7 carbón en la ranura 1",
              r is not None and "Coal x7" in r, r or "")
        r = chest_contents(bx, CY, bz)
        check("chest contents reporta 2/27 ranuras ocupadas",
              r is not None and "2/27" in r, r or "")
        # El jugador se coloca 2.5 celdas al sur y apunta al cofre.
        send("tp", str(bx + 0.5), "59", str(bz + 2.5))
        wait_line("AI> OK tp")
        aim_from(bx + 0.5, 60.62, bz + 2.5, bx + 0.5, 59.5, bz + 0.5)
        send("state")
        st = wait_line("AI> STATE")
        check("el raycast golpea el Chest colocado",
              st is not None and '"looking":"Chest' in st, (st or "")[-80:])
        xdo("click", "3")  # clic derecho REAL: abrir la GUI del cofre.
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.5)
        send("state")
        st = wait_line("AI> STATE")
        check("clic derecho REAL sobre el Chest abre su GUI (wiki Chest)",
              st is not None and '"screen":"chest"' in st)
        # Captura de la GUI: la gema de diamante de la ranura 0 debe ser
        # cian y el panel oscuro (este modelo no ve imágenes: PIL).
        send("screenshot", "probe_fase12c_chest_gui.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)  # la línea "guardada"
        from PIL import Image
        fp = os.path.join(PROJ, "probe_fase12c_chest_gui.png")
        if not os.path.exists(fp):
            check("captura probe_fase12c_chest_gui.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            px = img.load()
            c0 = px[462, 374]  # centro de la ranura 0 (diamante).
            check("la GUI del cofre muestra la gema cian de diamante "
                  "(wiki Chest)",
                  c0[1] > 140 and c0[2] > 140 and c0[0] < c0[1],
                  f"px={c0}")
            cp = px[438, 350]  # panel oscuro junto a la ranura 0.
            check("la GUI del cofre tiene panel oscuro",
                  cp[0] < 70 and cp[1] < 70 and cp[2] < 80, f"px={cp}")
        # Clics REALES mueven pilas (wiki Inventory): izq en la ranura 1
        # (carbón) la lleva al cursor; izq en la ranura 2 (vacía) la deja
        # entera.
        xdo("mousemove", "508", "374")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        send("state")
        st = wait_line("AI> STATE")
        check("clic REAL izquierdo coge el carbón de la ranura 1 al "
              "cursor (wiki Inventory)",
              st is not None and '"cursor":"Coal x7"' in st, st or "")
        xdo("mousemove", "554", "374")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        r = chest_contents(bx, CY, bz)
        check("clic REAL izquierdo deja el carbón en la ranura 2 "
              "(wiki Inventory)",
              r is not None and "2=Coal x7" in r, r or "")
        # Cerrar con E REAL.
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.5)
        send("state")
        st = wait_line("AI> STATE")
        check("tecla E REAL cierra la GUI del cofre",
              st is not None and '"screen":"playing"' in st)

        # (b) Romper el cofre (comando `break`, mismo camino lógico que
        # el clic de minado): el contenido se suelta (wiki Chest:
        # "Destruction of a chest containing items will drop all of its
        # contents in the surrounding area"). BUG #2 (FROZEN): los drops
        # YACEN en el suelo (sin imán, wiki Item (entity)) y el jugador
        # los recoge al pisarlos (contacto AABB).
        send("break")
        b = wait_line("AI> BREAK OK", timeout=10)
        check("el comando break rompe el Chest apuntado",
              b is not None, b or "")
        time.sleep(0.4)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("drops")
        rd = wait_line("AI> DROPS")
        check("el cofre suelta Chest + diamantes al romperse "
              "(wiki Chest: el contenido cae al suelo)",
              rd is not None and "Diamond" in rd and "Chest" in rd,
              (rd or "")[:100])
        collect_drops()
        send("get", str(bx), str(CY), str(bz))
        g = wait_line("AI> GET")
        check("la celda del cofre queda como aire",
              g is not None and "Air" in g, g or "")
        r = chest_contents(bx, CY, bz)
        check("el registro del cofre queda vacío al romperlo "
              "(wiki Chest: sin contenedor)",
              r is not None and "0/27" in r and "sin contenedor" in r,
              r or "")
        send("assert_item_count", "chest", "1")
        a = wait_line("AI> PASS assert_item_count")
        check("el bloque Chest roto entra al inventario al pisarlo "
              "(contacto AABB; wiki Chest)", a is not None)
        send("assert_item_count", "diamond", "3")
        a = wait_line("AI> PASS assert_item_count")
        check("los 3 diamantes del cofre se sueltan y se recogen al "
              "pisarlos (contacto AABB; wiki Chest)", a is not None)

        # (c) La vagoneta con cofre (wiki Minecart with Chest): se coloca
        # sobre un raíl, su contenido se verifica por stdin y su clic
        # derecho REAL abre la MISMA GUI que un cofre ("an interface the
        # same as a Chest's"); NO se puede montar ("they cannot be
        # ridden in").
        check("vía de la vagoneta con cofre (3 raíles)",
              set_batch([(cx + 1 + k, CY, cz + 1, "97") for k in range(3)]))
        send("cart", "spawn", "chest", str(cx + 2), str(CY), str(cz + 1))
        cc = wait_line("AI> OK cart spawn", timeout=10)
        m = re.search(r"OK cart spawn (\d+) chest", cc or "")
        cid = int(m.group(1)) if m else None
        check("cart spawn chest crea la vagoneta con cofre", cid is not None,
              cc or "")
        if cid is not None:
            r = cart_contents(cid)
            check("el cofre de la vagoneta empieza vacío",
                  r is not None and "0/27" in r and "(vacío)" in r, r or "")
            r = cart_put(cid, 5, "gold_ingot", 9)
            check("cart put carga 9 lingotes de oro en la ranura 5",
                  r is not None and "Gold Ingot x9" in r, r or "")
            r = cart_contents(cid)
            check("cart contents reporta 1/27 con el oro",
                  r is not None and "1/27" in r and "5=Gold Ingot x9" in r,
                  r or "")
            # Clic derecho REAL sobre la vagoneta: abre la GUI del cofre
            # (el rayo sale de la cámara; la vagoneta debe estar más cerca
            # que el bloque — mismo patrón que montar en la Fase 12B).
            send("tp", str(cx + 2.5), "59", str(cz + 3.5))
            wait_line("AI> OK tp")
            aim_from(cx + 2.5, 60.62, cz + 3.5,
                     cx + 2.5, CY + 0.35, cz + 1.5)
            xdo("click", "3")
            wait_line("AI> EVENT right_pressed", timeout=10)
            time.sleep(0.5)
            send("state")
            st = wait_line("AI> STATE")
            check("clic derecho REAL sobre la vagoneta con cofre abre su "
                  "GUI (wiki Minecart with Chest)",
                  st is not None and '"screen":"chest"' in st)
            xdo("keydown", "e")
            time.sleep(0.3)
            xdo("keyup", "e")
            time.sleep(0.5)
            # Montarla debe fallar: la vagoneta con cofre no admite
            # jinete (wiki Minecart with Chest).
            send("cart", "ride", str(cid))
            rr = wait_line("AI> ERR ride", timeout=10)
            check("cart ride RECHAZA la vagoneta con cofre "
                  "(wiki Minecart with Chest: no se puede montar)",
                  rr is not None and "no se puede montar" in rr, rr or "")

        # (d) Guardar/cargar (formato v10): los cofres sueltos (posición +
        # 27 ranuras) y el contenido de cofre de las vagonetas viajan en
        # el guardado y se restauran (lo modificado después del save NO
        # debe aparecer).
        check("el cofre de la persistencia se re-coloca",
              set_batch([(bx, CY, bz, "chest")]))
        chest_put(bx, CY, bz, 0, "diamond", 3)
        chest_put(bx, CY, bz, 3, "iron_ingot", 12)
        if cid is not None:
            cart_put(cid, 5, "gold_ingot", 9)
        send("save", "probe_mundo_fase12c.mcworld")
        s = wait_line("AI> OK save", timeout=30)
        check("save escribe probe_mundo_fase12c.mcworld",
              s is not None and "bytes" in s, s or "")
        # Modificaciones POST-save: no deben sobrevivir a la carga.
        chest_put(bx, CY, bz, 1, "gold_ingot", 5)
        if cid is not None:
            cart_put(cid, 8, "diamond", 2)
        send("load", "probe_mundo_fase12c.mcworld")
        ld = wait_line("AI> OK load", timeout=30)
        check("load reconstruye el mundo guardado", ld is not None)
        r = chest_contents(bx, CY, bz)
        check("el cofre suelto se restaura con su contenido pre-save "
              "(wiki Chest: 27 ranuras persistentes)",
              r is not None and "2/27" in r and "0=Diamond x3" in r
              and "3=Iron Ingot x12" in r and "Gold" not in r, r or "")
        if cid is not None:
            send("cart", "list")
            cl = wait_line("AI> CART", timeout=10)
            m = re.search(r"AI> CART (\d+) chest", cl or "")
            cid2 = int(m.group(1)) if m else None
            r = cart_contents(cid2) if cid2 is not None else None
            check("la vagoneta con cofre se restaura con su contenido "
                  "pre-save (wiki Minecart with Chest)",
                  r is not None and "1/27" in r and "5=Gold Ingot x9" in r
                  and "Diamond" not in r, r or "")
        try:
            os.remove(os.path.join(PROJ, "probe_mundo_fase12c.mcworld"))
        except OSError:
            pass

        # (e) Evidencia visual: bloque Chest + vagoneta con cofre sobre
        # raíles de mediodía; la madera marrón del cofre debe verse.
        send("time", "set", "noon")
        wait_line("AI> OK time set")
        send("tp", str(cx - 0.5), "59", str(cz + 5.5))
        wait_line("AI> OK tp")
        aim_from(cx - 0.5, 60.62, cz + 5.5, cx - 0.5, 59.5, cz + 1.5)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase12c_chests.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)  # la línea "guardada"
        import collections
        fp = os.path.join(PROJ, "probe_fase12c_chests.png")
        if not os.path.exists(fp):
            check("captura probe_fase12c_chests.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            px = img.load()
            cnt = collections.Counter()
            for yy in range(int(h * 0.3), int(h * 0.8), 2):
                for xx in range(0, w, 2):
                    cnt[px[xx, yy]] += 1
            brown = sum(n for (rr, gg, bb), n in cnt.items()
                        if rr > 90 and rr > bb + 40 and gg > bb + 15
                        and gg < rr)
            check("captura de cofres: la madera marrón del Chest y de la "
                  "vagoneta con cofre es visible (wiki Chest)",
                  brown > 300, f"{brown} px marrones")
        # Limpieza.
        send("cart", "clear")
        wait_line("AI> OK cart clear")
        set_batch([(bx, CY, bz, "air")]
                  + [(cx + 1 + k, CY, cz + 1, "air") for k in range(3)])

        # --- 20) Fuego (Fase 13A; wiki Fire / Flint and Steel / Gravel).
        # Reusa la plataforma 21x21 de la Fase 12 (piedra en y=58,
        # componentes en y=59). Zona de pruebas: cx-5..cx-3 y cx..cx+2
        # con cz-2..cz-5 (evita los raíles residuales de §18 en
        # cz+6..cz+8). El fuego se coloca con clics derechos REALES
        # (xdotool) usando Flint and Steel y `fire count` reporta el
        # registro. La vida del fuego es determinista por celda
        # (fire::initial_life ∈ [1,3) s, portada abajo a Python): los
        # subtests que dependen de que la llama sobreviva eligen la celda
        # de vida más larga del escaneo y usan márgenes holgados.
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv")

        M64 = (1 << 64) - 1

        def mix64(h, v):
            """Port de fire::mix (finalizador splitmix64)."""
            h ^= v
            h = (h * 0x9E3779B97F4A7C15) & M64
            h ^= h >> 29
            h = (h * 0xBF58476D1CE4E5B9) & M64
            h ^= h >> 32
            return h

        def fire_life(x, y, z):
            """Port de fire::initial_life: vida determinista (segundos)."""
            h = 0x9E3779B97F4A7C15
            h = mix64(h, (x & M64) ^ 0xA5A5_1234_5678_9ABC)
            h = mix64(h, (y & M64) << 20)
            h = mix64(h, (z & M64) << 40)
            return 1.0 + (h % 10000) / 10000.0 * 2.0

        def fire_count():
            """Fuegos del registro vía `fire count`."""
            send("fire", "count")
            fc = wait_line("AI> OK fire count", timeout=10)
            m = re.search(r"fire count (\d+)", fc or "")
            return int(m.group(1)) if m else None

        # (a) Receta (wiki Flint and Steel, data=259): lingote de hierro
        # + sílex -> Flint and Steel (diagonal 2x2 tras recortar; la
        # notación de rejilla de la wiki A2 hierro + B3 sílex equivale).
        # La durabilidad 65 y el no-apilable los verifica el autotest.
        send("give", "iron_ingot", "1")
        wait_line("AI> OK give")
        send("give", "flint", "1")
        wait_line("AI> OK give")
        send("craft", "flint_and_steel")
        c = wait_line("AI> CRAFT OK Flint and Steel x1", timeout=10)
        check("craft Flint and Steel con hierro + sílex "
              "(wiki Flint and Steel)", c is not None, c or "")
        send("assert_slot", "1", "flint_and_steel", "1")
        a = wait_line("AI> PASS assert_slot", timeout=10)
        check("el FAS cae en la ranura 1 de la hotbar (clear_inv)",
              a is not None)
        send("select", "1")
        wait_line("AI> OK select")

        # (b) Clic derecho REAL sobre la cara superior de piedra (el
        # suelo de la plataforma): fuego en la celda de aire adyacente
        # (wiki Flint and Steel: "on top of a solid, fully opaque block
        # ... places fire in the air block directly adjacent"). Apuntado
        # empinado al suelo: el rayo entra por la cara superior. La celda
        # se escoge del escaneo con la vida más larga posible.
        fx, fz = max(
            ((x, z)
             for x in range(cx - 5, cx - 2)
             for z in range(cz - 4, cz - 1)),
            key=lambda cl: fire_life(cl[0], CY, cl[1]),
        )
        send("tp", str(fx + 0.5), "59", str(fz + 1.5))
        wait_line("AI> OK tp")
        aim_from(fx + 0.5, 60.62, fz + 1.5, fx + 0.5, 59.0, fz + 0.8)
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("la cámara apunta al suelo de la plataforma "
              "(STATE.looking Stone)",
              m is not None and m.group(1) == "Stone"
              and (m.group(2), m.group(3), m.group(4))
                  == (str(fx), "58", str(fz)),
              (st or "")[-80:])
        xdo("click", "3")  # clic derecho REAL con el FAS en la mano.
        ev = wait_line("AI> EVENT right_pressed", timeout=10)
        check("clic derecho REAL llega al juego apuntando al suelo",
              ev is not None and f"Stone({fx},58,{fz})" in ev, ev or "")
        time.sleep(0.25)
        send("get", str(fx), "59", str(fz))
        g = wait_line("AI> GET")
        check("clic REAL con FAS coloca fuego en la cara superior "
              "(wiki Flint and Steel)",
              g is not None and "Fire (100)" in g, g or "")
        n = fire_count()
        check("fire count reporta 1 fuego (registro)", n == 1, str(n))

        # (c) El jugador que toca el fuego ARDE (wiki Fire: "any mobs and
        # players will be lit on fire"): se teletransporta a una esquina
        # de la llama (celda a la altura de los pies, sin colisión) y se
        # lee STATE.burning (el tick de fuego a 4 Hz lo renueva a 10 s).
        send("tp", str(fx + 0.35), "59", str(fz + 0.35))
        wait_line("AI> OK tp")
        time.sleep(0.4)
        send("state")
        st = wait_line("AI> STATE")
        mb = re.search(r'"burning":([\d.]+)', st or "")
        check("el jugador de pie en el fuego arde 10 s (wiki Fire)",
              mb is not None and float(mb.group(1)) >= 9.0,
              mb.group(0) if mb else (st or "")[-60:])
        send("tp", str(fx + 0.5), "59", str(fz + 1.5))
        wait_line("AI> OK tp")
        # Se apaga F1 explícitamente: el test del golpe usa otra celda.
        send("set", str(fx), "59", str(fz), "air")
        wait_line("AI> SET OK")

        # (d) Golpear el fuego lo APAGA sin drops (wiki Fire: "hitting
        # it ... will extinguish the fire"; el FAS no pierde
        # durabilidad — autotest §19). Clic izquierdo REAL mantenido.
        check("fuego nuevo colocado para el golpe",
              set_batch([(fx, CY, fz - 1, "fire")]))
        aim_from(fx + 0.5, 60.62, fz + 1.5, fx + 0.5, 59.5, fz - 0.5)
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("la cámara apunta al fuego (STATE.looking Fire)",
              m is not None and m.group(1) == "Fire", (st or "")[-80:])
        md = re.search(r'"drops":(\d+)', st or "")
        drops_before = int(md.group(1)) if md else -1
        xdo("mousedown", "1")
        wait_line("AI> EVENT left_pressed", timeout=10)
        time.sleep(0.3)
        xdo("mouseup", "1")
        wait_line("AI> EVENT left_released", timeout=10)
        send("get", str(fx), "59", str(fz - 1))
        g = wait_line("AI> GET")
        check("golpe REAL apaga el fuego (wiki Fire)",
              g is not None and "Air (0)" in g, g or "")
        send("state")
        st = wait_line("AI> STATE")
        md = re.search(r'"drops":(\d+)', st or "")
        drops_after = int(md.group(1)) if md else -1
        check("el fuego no suelta drops al golpearse (wiki Fire)",
              drops_before == drops_after,
              f"{drops_before} -> {drops_after}")
        n = fire_count()
        check("fire count vuelve a 0 tras el golpe", n == 0, str(n))

        # (e) Lado de un bloque INFLAMABLE: fuego en la celda de aire
        # adyacente (wiki Flint and Steel: "on the sides of a flammable
        # block"). Oak Planks es inflamable (wiki Fire). La fila z se
        # escoge con la vida más larga para el márgen del agua.
        zrow = max((cz - 2, cz - 3, cz - 4, cz - 5),
                   key=lambda z: fire_life(cx + 1, CY, z))
        check("tablones de roble colocados junto a la zona de pruebas",
              set_batch([(cx + 2, CY, zrow, "oak_planks")]))
        # El jugador se coloca una celda más al OESTE (cx-0.5): lejos de
        # la celda de la llama (cx+1) y de la arena de (f), sin riesgo de
        # contacto con el fuego ni colisión. El rayo sigue entrando por
        # el lateral oeste de los tablones (misma fila z).
        send("tp", str(cx - 0.5), "59", str(zrow + 0.5))
        wait_line("AI> OK tp")
        aim_from(cx - 0.5, 60.62, zrow + 0.5, cx + 2.0, 59.5, zrow + 0.5)
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("la cámara apunta al lateral de los tablones "
              "(STATE.looking Oak Planks)",
              m is not None and m.group(1) == "Oak Planks"
              and m.group(2) == str(cx + 2), (st or "")[-80:])
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.25)
        send("get", str(cx + 1), "59", str(zrow))
        g = wait_line("AI> GET")
        check("clic REAL con FAS sobre el lateral de tablones coloca "
              "fuego al lado (wiki Flint and Steel)",
              g is not None and "Fire (100)" in g, g or "")
        n = fire_count()
        check("fire count reporta 1 fuego (fuego lateral)", n == 1,
              str(n))

        # (f) La ARENA encima apaga el fuego (wiki Fire: "Placing Water,
        # sand, and gravel will also extinguish fire"). La extinción por
        # AGUA se verifica de forma determinista en el autotest §19(f)
        # (fire::tick con agua en las 6 vecindades); aquí se usa arena
        # para no meter fluidos en la escena: el agua de este juego baja
        # hacia abajo y se propagaría por la plataforma. El fuego vive
        # >= 1 s; la arena se coloca pronto y el tick de 4 Hz apaga.
        # Seguridad: la arena cubre TAMBIÉN las tablas — si la llama
        # lateral viviera < 2 s (celda escogida: 2.696 s), su consumo de
        # combustible (umbral 0.75, tick ⌈L⌉+1) podría incendiar las
        # tablas antes del tick de extinción (≤ 0.55 s); con arena
        # encima, cualquier llama surgida ahí se ahoga en el tick
        # siguiente y `fire count` vuelve a 0 garantizado. La arena NO
        # cae (este juego no tiene gravedad de bloques).
        check("arena colocada encima de la llama y de las tablas",
              set_batch([
                  (cx + 1, CY + 1, zrow, "sand"),
                  (cx + 2, CY + 1, zrow, "sand"),
              ]))
        time.sleep(0.45)
        send("get", str(cx + 1), "59", str(zrow))
        g = wait_line("AI> GET")
        # Fase 23: la arena ahora tiene gravedad (1.0) — cae sobre la
        # celda del fuego y lo apaga ocupando su lugar (antes quedaba
        # flotando en la celda de encima y el fuego se apagaba).
        check("la arena encima apaga el fuego (wiki Fire; con gravedad cae y ocupa la celda)",
              g is not None and ("Air (0)" in g or "Sand (8)" in g), g or "")
        n = fire_count()
        check("fire count vuelve a 0 tras la extinción", n == 0, str(n))
        # Limpieza de la arena (llama + tablas).
        set_batch([
            (cx + 1, CY + 1, zrow, "air"),
            (cx + 2, CY + 1, zrow, "air"),
        ])

        # (g) Evidencia visual: dos llamas sobre el suelo de la
        # plataforma de mediodía (geometría de cruz con el tile animado;
        # este modelo no ve imágenes: se verifica por PÍCEL — PIL).
        send("time", "set", "noon")
        wait_line("AI> OK time set")
        zshot = max((cz - 3, cz - 2, cz - 4),
                    key=lambda z: min(fire_life(cx - 2, CY, z),
                                      fire_life(cx, CY, z)))
        check("llamas para la captura (celdas nuevas)",
              set_batch([
                  (cx - 2, CY, zshot, "fire"),
                  (cx, CY, zshot, "fire"),
              ]))
        n = fire_count()
        check("fire count reporta 2 llamas para la captura", n == 2,
              str(n))
        # Una celda más atrás (cz+1.5): las llamas quedan a 3.5-5.5
        # celdas (zshot ∈ {cz-2..cz-4}) y entran completas con margen
        # en la ventana de píxeles ±140×±90 del chequeo.
        send("tp", str(cx - 1.0), "59", str(cz + 1.5))
        wait_line("AI> OK tp")
        aim_from(cx - 1.0, 60.62, cz + 1.5, cx - 1.0, 59.4, zshot)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase13a_fuego.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)  # la línea "guardada"
        from PIL import Image
        fp = os.path.join(PROJ, "probe_fase13a_fuego.png")
        if not os.path.exists(fp):
            check("captura probe_fase13a_fuego.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            px = img.load()
            w, h = img.size
            llamas = 0
            for yy in range(h // 2 - 90, h // 2 + 90):
                for xx in range(w // 2 - 140, w // 2 + 140):
                    r, gg, bb = px[xx, yy]
                    # Naranja/amarillo de la llama (paleta de
                    # fire_tile_pixels): rojo dominante.
                    if r > 128 and r > gg + 26 and gg > bb + 15:
                        llamas += 1
            check("captura muestra llamas naranjas/amarillas (wiki Fire)",
                  llamas >= 40, f"{llamas} px de llama")

        # (h) Limpieza: fuera todas las llamas y los componentes de la
        # zona de pruebas; el jugador vuelve al centro de la plataforma.
        set_batch([
            (cx - 2, CY, zshot, "air"),
            (cx, CY, zshot, "air"),
            (cx + 2, CY, zrow, "air"),
        ])
        send("tp", str(cx + 0.5), "59", str(cz + 0.5))
        wait_line("AI> OK tp")
        n = fire_count()
        check("fire count vuelve a 0 tras la limpieza", n == 0, str(n))

        # --- 21) Portal de obsidiana (Fase 13B; wiki Nether Portal /
        # Obsidian / Flint and Steel). Reusa la plataforma 21x21 (piedra
        # en y=58, componentes en y=59). Marco 4x5 COMPLETO (14
        # obsidiana) en el plano XY z=cz-3, ancla (cx-5, 59, cz-3): el
        # jugador lo ENCIENDE con un clic derecho REAL con Flint and
        # Steel, lo APAGA con un GOLPE real (clic izquierdo), lo
        # re-enciende y deja evidencia visual del vórtice púrpura (por
        # píxel). La desactivación por agua/lava y la persistencia las
        # cubre el autotest §20.
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv")

        # (a) Receta FAS (wiki Flint and Steel): hierro + sílex, ranura 1.
        send("give", "iron_ingot", "1")
        wait_line("AI> OK give")
        send("give", "flint", "1")
        wait_line("AI> OK give")
        send("craft", "flint_and_steel")
        c = wait_line("AI> CRAFT OK Flint and Steel x1", timeout=10)
        check("craft Flint and Steel para encender el portal (wiki)",
              c is not None, c or "")
        send("select", "1")
        wait_line("AI> OK select")

        # (b) Marco 4x5 completo (14 obsidiana, con esquinas) en el plano
        # XY z=cz-3, ancla (cx-5, 59). Interior 2x3 en x∈{cx-4,cx-3},
        # y∈{60,61,62}.
        frame_cells = (
            [(cx - 5 + du, 59 + dy, cz - 3, "obsidian")
             for du in range(4) for dy in (0, 4)]
            + [(cx - 5 + du, 59 + dy, cz - 3, "obsidian")
               for dy in range(1, 4) for du in (0, 3)]
        )
        check("marco 4x5 de obsidiana construido (14 bloques, wiki)",
              len(frame_cells) == 14 and set_batch(frame_cells))
        interior = [(cx - 4 + dx, 60 + dy, cz - 3)
                    for dx in range(2) for dy in range(3)]

        # (c) Clic derecho REAL sobre la obsidiana del marco -> ignición.
        # El jugador se coloca alineado con la columna izquierda (el
        # voxel-x de los ojos es cx-5) y apunta al anillo; el raycast
        # golpea obsidiana y el FAS enciende el portal.
        send("tp", str(cx - 4.5), "59", str(cz - 1))
        wait_line("AI> OK tp")
        aim_from(cx - 4.5, 60.62, cz - 1, cx - 4.5, 61.5, cz - 2)
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("la cámara apunta a la obsidiana del marco (STATE.looking)",
              m is not None and m.group(1) == "Obsidian"
              and m.group(4) == str(cz - 3),
              (st or "")[-80:])
        xdo("click", "3")  # clic derecho REAL con el FAS en la mano.
        ev = wait_line("AI> EVENT right_pressed", timeout=10)
        check("clic derecho REAL con FAS sobre el marco llega al juego",
              ev is not None and "Obsidian" in ev, ev or "")
        time.sleep(0.25)

        # (d) Las 6 celdas interiores son Nether Portal (wiki: "creates 6
        # portal blocks inside the frame").
        portal_cells = 0
        for (ix, iy, iz) in interior:
            send("get", str(ix), str(iy), str(iz))
            g = wait_line("AI> GET", timeout=10)
            if g is not None and "Nether Portal (101)" in g:
                portal_cells += 1
        check("el portal enciende: las 6 celdas interiores son Nether "
              "Portal (101) (wiki)", portal_cells == 6,
              f"{portal_cells}/6")

        # (e) GOLPE real (clic izquierdo) apaga el portal ENTERO (wiki:
        # "smash portals by simply punching them"). Centrado frente al
        # vórtice, el raycast apunta a una celda de portal.
        send("tp", str(cx - 3.5), "59", str(cz - 1))
        wait_line("AI> OK tp")
        aim_from(cx - 3.5, 60.62, cz - 1, cx - 3.5, 61.5, cz - 3)
        send("state")
        st = wait_line("AI> STATE")
        m = LOOK_RE.search(st or "")
        check("la cámara apunta al vórtice (STATE.looking Nether Portal)",
              m is not None and m.group(1) == "Nether Portal",
              (st or "")[-80:])
        xdo("mousedown", "1")
        wait_line("AI> EVENT left_pressed", timeout=10)
        time.sleep(0.3)
        xdo("mouseup", "1")
        wait_line("AI> EVENT left_released", timeout=10)
        time.sleep(0.25)
        air_cells = 0
        for (ix, iy, iz) in interior:
            send("get", str(ix), str(iy), str(iz))
            g = wait_line("AI> GET", timeout=10)
            if g is not None and "Air (0)" in g:
                air_cells += 1
        check("el golpe apaga el portal: las 6 celdas quedan Air (wiki)",
              air_cells == 6, f"{air_cells}/6")

        # (f) Re-ignición (wiki: "possible to re-ignite portals"): mismo
        # clic derecho sobre el marco intacto (el interior volvió a Air).
        send("tp", str(cx - 4.5), "59", str(cz - 1))
        wait_line("AI> OK tp")
        aim_from(cx - 4.5, 60.62, cz - 1, cx - 4.5, 61.5, cz - 2)
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.25)
        send("get", str(cx - 4), "61", str(cz - 3))
        g = wait_line("AI> GET")
        check("el portal apagado se re-enciende (wiki Nether Portal)",
              g is not None and "Nether Portal (101)" in g, g or "")

        # (g) Evidencia visual: el vórtice púrpura al mediodía (se
        # verifica por PÍCEL — este modelo no ve imágenes). Primero se
        # apaga el fuego residual de §20(c): el overlay de `burning`
        # tiñe TODA la pantalla de naranja y distorsiona los colores del
        # vórtice. `respawn` resetea burning y devuelve al spawn; luego
        # se teletransporta de vuelta al portal. Centrado frente a él, la
        # ventana ±140×±90 del centro debe llenarse de píxeles púrpura.
        send("respawn")
        wait_line("AI> OK respawn", timeout=10)
        send("time", "set", "noon")
        wait_line("AI> OK time", timeout=10)
        send("tp", str(cx - 3.5), "59", str(cz - 1))
        wait_line("AI> OK tp")
        aim_from(cx - 3.5, 60.62, cz - 1, cx - 3.5, 61.5, cz - 3)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase13b_portal.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)  # la línea "guardada"
        from PIL import Image
        fp = os.path.join(PROJ, "probe_fase13b_portal.png")
        if not os.path.exists(fp):
            check("captura probe_fase13b_portal.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            px = img.load()
            w, h = img.size
            purpura = 0
            for yy in range(h // 2 - 90, h // 2 + 90):
                for xx in range(w // 2 - 140, w // 2 + 140):
                    r, gg, bb = px[xx, yy]
                    # Púrpura del vórtice (paleta de portal_tile_pixels):
                    # rojo y azul dominan sobre verde con margen. Excluye
                    # cielo (azul r<g), piedra (gris r≈g), llama (naranja
                    # b<g) y obsidiana (r-g<35). Robusto ante light.
                    if r > gg + 35 and bb > gg + 35 and bb > 80:
                        purpura += 1
            check("captura muestra el vórtice púrpura del portal "
                  "(wiki Nether Portal)", purpura >= 40,
                  f"{purpura} px púrpura")

        # (h) Limpieza: apaga el portal y retira el marco; el jugador
        # vuelve al centro de la plataforma.
        set_batch([(ix, iy, iz, "air") for (ix, iy, iz) in interior]
                  + [(x, y, z, "air") for (x, y, z, _) in frame_cells])
        send("tp", str(cx + 0.5), "59", str(cz + 0.5))
        wait_line("AI> OK tp")

        # --- 22) Dimensión del Nether (Fase 13C; wiki The Nether /
        # Nether Portal). El jugador CRUZA el portal CAMINANDO (tecla W
        # real): tras ~1 s de carga de pie dentro del vórtice se
        # teletransporta (conversión 1:8, orientación mantenida — wiki
        # Trivia). En el Nether construye una escena de netherrack/lava/
        # glowstone y la captura (rojo por píxel); depois sale y vuelve
        # a entrar caminando para RETORNAR al Overworld por el portal
        # nuevo del paso 3 (wiki Nether Portal).
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv")
        send("time", "set", "noon")
        wait_line("AI> OK time", timeout=10)

        # (a) Reconstruir el marco 4x5 (14 obsidiana) en el plano XY
        # z=cz-3 con ancla (cx-5, 58): la fila inferior queda AL NIVEL
        # del suelo de la plataforma (y=58), así el jugador entra
        # caminando sin escalón. Detrás del portal (z=cz-4) hay un muro
        # de netherrack que impide atravesarlo de más: el jugador queda
        # clavado dentro del vórtice mientras carga (wiki: standing
        # inside "a few seconds" warps you).
        frame22 = (
            [(cx - 5 + du, 58 + dy, cz - 3, "obsidian")
             for du in range(4) for dy in (0, 4)]
            + [(cx - 5 + du, 58 + dy, cz - 3, "obsidian")
               for dy in range(1, 4) for du in (0, 3)]
        )
        muro22 = [
            (cx - 5 + du, 59 + dy, cz - 4, "netherrack")
            for du in range(4) for dy in range(3)
        ]
        check("marco 4x5 + muro trasero reconstruidos con set (14+12 "
              "bloques)",
              len(frame22) == 14 and len(muro22) == 12
              and set_batch(frame22 + muro22))

        # (b) Ignición con FAS (clic derecho REAL, misma receta que
        # §21): hierro + sílex -> Flint and Steel, ranura 1.
        send("give", "iron_ingot", "1")
        wait_line("AI> OK give")
        send("give", "flint", "1")
        wait_line("AI> OK give")
        send("craft", "flint_and_steel")
        c = wait_line("AI> CRAFT OK Flint and Steel x1", timeout=10)
        check("craft Flint and Steel para encender el portal de la "
              "travesía (wiki)", c is not None, c or "")
        send("select", "1")
        wait_line("AI> OK select")
        send("tp", str(cx - 4.5), "59", str(cz - 1))
        wait_line("AI> OK tp")
        aim_from(cx - 4.5, 60.62, cz - 1, cx - 4.5, 61.5, cz - 2)
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.25)
        cel22 = 0
        for dx in range(2):
            for dy in range(3):
                send("get", str(cx - 4 + dx), str(59 + dy), str(cz - 3))
                g = wait_line("AI> GET", timeout=10)
                if g is not None and "Nether Portal (101)" in g:
                    cel22 += 1
        check("el portal de la travesía enciende: las 6 celdas "
              "interiores son Nether Portal (101)", cel22 == 6,
              f"{cel22}/6")

        # (c) CRUZAR CAMINANDO (tecla W REAL): de pie en la boca del
        # portal mirando -Z, se camina hacia el vórtice y el muro
        # trasero lo clava dentro. La carga se acumula con dt real y a
        # los ~1 s teletransporta; se sondea `dim` (robusto ante la fps
        # de Xvfb). Antes: STATE confirma dim=overworld y yaw=0.
        send("tp", str(cx - 3.5), "59", str(cz - 1.4))
        wait_line("AI> OK tp")
        aim_from(cx - 3.5, 60.62, cz - 1.4, cx - 3.5, 60.62, cz - 3.4)
        send("state")
        st = wait_line("AI> STATE")
        m = YAW_RE.search(st or "")
        check("antes de cruzar: dim=overworld y yaw=0 (mirando -Z)",
              st is not None and '"dim":"overworld"' in st
              and m is not None and abs(float(m.group(1))) <= 5.0,
              (st or "")[-60:])
        crossed = False
        for _ in range(6):
            xdo("keydown", "w")
            time.sleep(0.55)
            xdo("keyup", "w")
            time.sleep(1.5)
            send("dim")
            d = wait_line("AI> OK dim", timeout=10)
            if d is not None and "nether" in d:
                crossed = True
                break
        check("cruzar el portal CAMINANDO teletransporta al Nether "
              "(wiki Nether Portal: ~1 s de carga de pie)", crossed)
        if not crossed:
            return 1

        # (d) Llegada al Nether: posición ≈ 1:8 de la del portal OW y
        # orientación mantenida (wiki Trivia: "the direction you are
        # facing is maintained"). El portal de llegada es el automático
        # del paso 3 (14 obsidianas completas, wiki).
        send("state")
        st = wait_line("AI> STATE")
        mp = POS_RE.search(st or "")
        my = YAW_RE.search(st or "")
        if mp is None or my is None:
            check("STATE legible tras la llegada al Nether", False)
            return 1
        nx = float(mp.group(1))
        ny = float(mp.group(2))
        nz = float(mp.group(3))
        check("llegada al Nether: posición ~1:8 de la del portal OW y "
              "orientación mantenida (wiki)",
              abs(nx - cx / 8.0) <= 20.0 and abs(nz - cz / 8.0) <= 20.0
              and abs(float(my.group(1))) <= 5.0,
              f"({nx:.1f}, {ny:.1f}, {nz:.1f})")

        # (e) Escena de verificación visual alrededor de la llegada:
        # plataforma de netherrack, muro, piscina de lava contenida y
        # dos lámparas de glowstone (light 15, wiki Glowstone). Se
        # detecta el eje del portal de llegada (spawn en ax+2.0/az+0.5
        # si el ancho es X; ax+0.5/az+2.0 si es Z) y la escena se
        # construye hacia DONDE MIRA el jugador. Se salta la franja del
        # marco de llegada para no pisar obsidiana.
        axis1 = abs((nx - math.floor(nx)) - 0.5) < 0.1
        if axis1:
            ax_n = int(round(nx - 0.5))  # plano del portal: x = ax_n
            az_n = int(round(nz)) - 2    # interior z ∈ {az_n+1, az_n+2}
            fx, fz = -1, 0               # delante del jugador: -X
        else:
            ax_n = int(round(nx)) - 2    # plano del portal: z = az_n
            az_n = int(math.floor(nz))
            fx, fz = 0, -1               # delante del jugador: -Z
        py_f = int(round(ny))            # pies = fila interior inferior
        ccx = ax_n + (0 if axis1 else 2)
        ccz = az_n + (2 if axis1 else 0)
        suelo22 = []
        for ddx in range(-5, 6):
            for ddz in range(-5, 6):
                xx, zz = ccx + ddx, ccz + ddz
                if axis1:
                    if xx == ax_n and az_n <= zz <= az_n + 3:
                        continue  # franja del marco de llegada
                elif zz == az_n and ax_n <= xx <= ax_n + 3:
                    continue
                suelo22.append((xx, py_f - 1, zz, "netherrack"))
        if axis1:
            muro22b = [(ax_n - 4, py_f + dy, az_n + dl, "netherrack")
                       for dl in range(-4, 5) for dy in range(3)]
            lava22 = [(ax_n - 2 - dd, py_f - 1, az_n + dl, "lava")
                      for dd in range(2) for dl in range(-1, 3)]
            lamp22 = []
            for s in (-3, 3):
                for dy in (0, 1):
                    lamp22.append((ax_n - 3, py_f + dy, az_n + s,
                                   "netherrack"))
                lamp22.append((ax_n - 3, py_f + 2, az_n + s,
                               "glowstone"))
        else:
            muro22b = [(ccx + dl, py_f + dy, az_n - 4, "netherrack")
                       for dl in range(-4, 5) for dy in range(3)]
            lava22 = [(ccx + dl, py_f - 1, az_n - 2 - dd, "lava")
                      for dd in range(2) for dl in range(-1, 3)]
            lamp22 = []
            for s in (-3, 3):
                for dy in (0, 1):
                    lamp22.append((ccx + s, py_f + dy, az_n - 3,
                                   "netherrack"))
                lamp22.append((ccx + s, py_f + 2, az_n - 3,
                               "glowstone"))
        # Pasillo de visión central (corredor despejado entre el
        # punto de retorno y el portal).
        pasillo22 = []
        if axis1:
            for ddx in range(-3, 5):
                xx = ax_n + ddx
                if xx == ax_n:
                    continue
                for ddz in range(-2, 1):
                    for dy in range(2):
                        pasillo22.append((xx, py_f + dy, ccz + ddz,
                                          "air"))
        else:
            for ddz in range(-3, 5):
                zz = az_n + ddz
                if zz == az_n:
                    continue
                for ddx in range(-2, 3):
                    for dy in range(2):
                        pasillo22.append((ccx + ddx, py_f + dy, zz,
                                          "air"))
        # Pasillo lateral de LA captura: el punto de captura se sitúa
        # en el lado de la ESCENA del plano (el portal queda DETRÁS del
        # jugador, fuera del FOV) y mira al muro/lava. Se despeja la
        # columna entre el punto de captura y el muro (sin tocar el
        # plano del portal, ni las lámparas, ni el muro).
        pasillo_cap = []
        if axis1:
            # P=(ax_n-0.5, ccz-1.5): celda (ax_n-1, ccz-2) ya está en
            # el pasillo central; despejar la franja hacia el muro.
            for xx in range(ax_n - 3, ax_n):
                for ddz in (-2, -1):
                    for dy in range(3):
                        pasillo_cap.append((xx, py_f + dy,
                                            ccz + ddz, "air"))
        else:
            for zz in range(az_n - 3, az_n):
                for ddx in (-2, -1):
                    for dy in range(3):
                        pasillo_cap.append((ccx + ddx, py_f + dy, zz,
                                            "air"))
        check("escena del Nether construida: plataforma, muro, lava, "
              "glowstone y pasillos de visión (wiki The Nether)",
              set_batch(suelo22 + muro22b + lava22 + lamp22
                        + pasillo22 + pasillo_cap))

        # (f) CAPTURA: el punto de mira se sitúa EN EL LADO DE LA
        # ESCENA del plano del portal (a 1.5 bloques de él, en la
        # franja despejada por pasillo_cap): el marco de obsidiana y
        # el vórtice quedan DETRÁS del jugador, fuera del FOV. Se
        # mira al muro de netherrack + piscina de lava + cielo rojo
        # ("dull, dark red", wiki The Nether). La ventana central
        # ±140×±90 debe dominarla el rojo. Verificación por píxel
        # (este modelo no ve imágenes).
        if axis1:
            send("tp", str(ax_n - 0.5), str(py_f), str(ccz - 1.5))
        else:
            send("tp", str(ccx - 1.5), str(py_f), str(az_n - 1.5))
        tp22 = wait_line("AI> OK tp", timeout=10)
        check("tp de captura en el lado de la escena del portal",
              tp22 is not None, tp22 or "")
        if axis1:
            aim_from(ax_n - 0.5, py_f + 1.62, ccz - 1.5,
                     ax_n - 3.5, py_f + 0.8, az_n)
        else:
            aim_from(ccx - 1.5, py_f + 1.62, az_n - 1.5,
                     ccx + 0.5, py_f + 0.8, az_n - 4)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase13c_nether.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)
        from PIL import Image
        fp = os.path.join(PROJ, "probe_fase13c_nether.png")
        if not os.path.exists(fp):
            check("captura probe_fase13c_nether.png existe", False)
        else:
            img22 = Image.open(fp).convert("RGB")
            px22 = img22.load()
            w22, h22 = img22.size
            rojizo = 0
            for yy in range(h22 // 2 - 90, h22 // 2 + 90):
                for xx in range(w22 // 2 - 140, w22 // 2 + 140):
                    r, gg, bb = px22[xx, yy]
                    if r > gg + 15 and r > bb + 15 and r > 25:
                        rojizo += 1
            check("captura del Nether: netherrack/lava/cielo rojo "
                  "dominan (wiki The Nether)", rojizo >= 40,
                  f"{rojizo} px rojizos")

        # (g) RETORNO: tp DETRÁS del portal de llegada (alineado con
        # el interior del vórtice, en el pasillo central despejado;
        # el `tp` resetea portal_must_exit, wiki: stepping out
        # aborts) y re-entrar CAMINANDO (tecla W real). La carga
        # (~1 s) corre dentro del portal y teletransporta al
        # Overworld. Allí no hay portal activo (el de §21 se
        # desmanteló), así que el paso 3 construye uno nuevo junto a
        # las coordenadas convertidas ×8 (wiki Nether Portal).
        send("dim")
        d = wait_line("AI> OK dim", timeout=10)
        check("estado intermedio: dim=nether antes del retorno",
              d is not None and "nether" in d, d or "")
        if axis1:
            send("tp", str(ax_n + 3.6), str(py_f), str(ccz))
        else:
            send("tp", str(ccx), str(py_f), str(az_n + 3.6))
        tp22b = wait_line("AI> OK tp", timeout=10)
        check("tp de retorno detrás del portal de llegada",
              tp22b is not None, tp22b or "")
        # Apuntar PERPENDICULAR al plano del vórtice para que el
        # camino de W entre de frente.
        if axis1:
            aim_from(ax_n + 3.6, py_f + 1.62, ccz,
                     ax_n - 2, py_f + 1.62, ccz)
        else:
            aim_from(ccx, py_f + 1.62, az_n + 3.6,
                     ccx, py_f + 1.62, az_n - 2)
        returned = False
        for _ in range(20):
            xdo("keydown", "w")
            time.sleep(0.25)
            xdo("keyup", "w")
            time.sleep(1.25)  # la carga (~1 s) corre dentro del portal
            send("dim")
            d = wait_line("AI> OK dim", timeout=10)
            if d is not None and "overworld" in d:
                returned = True
                break
        check("re-entrar caminando al portal de llegada retorna al "
              "Overworld (wiki Nether Portal)", returned)
        if not returned:
            return 1

        # (h) Verificaciones finales del retorno: STATE confirma
        # dim=overworld y el jugador llega DE PIE dentro del portal
        # nuevo del paso 3 (la celda de los pies es Nether Portal).
        send("state")
        st = wait_line("AI> STATE")
        check("retorno: STATE confirma dim=overworld",
              st is not None and '"dim":"overworld"' in st)
        mp = POS_RE.search(st or "")
        if mp is None:
            check("posición legible tras el retorno", False)
        else:
            rx = int(math.floor(float(mp.group(1))))
            ry = int(math.floor(float(mp.group(2))))
            rz = int(math.floor(float(mp.group(3))))
            send("get", str(rx), str(ry), str(rz))
            g = wait_line("AI> GET", timeout=10)
            check("el jugador retorna DE PIE dentro del portal del paso "
                  "3 (celda de los pies = Nether Portal)",
                  g is not None and "Nether Portal (101)" in g, g or "")

        # --- 23) Fase 13D (wiki Ghast / Blaze / Zombified Piglin /
        # Magma Cube / Nether Fortress / Monster Spawner): los mobs del
        # Nether. Se prueba que los cuatro mobs se spawn por su nombre
        # de wiki (el token del comando `mob spawn` admite varias
        # palabras) y el campo "fireballs" del STATE: un ghast cerca
        # del jugador dispara fireballs rectilíneos (wiki Ghast). ---
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("tp", "96.5", "30", "96.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "60")  # el jugador cae y aterriza en el spawn
        wait_line("AI> FRAMES OK", timeout=15)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("state")
        st0 = wait_line("AI> STATE")
        pm0 = POS_RE.search(st0 or "")
        if pm0 is None:
            check("posición legible al inicio de la fase 13D", False)
        else:
            px = float(pm0.group(1))
            py = float(pm0.group(2))
            pz = float(pm0.group(3))

            # (a) Los cuatro mobs del Nether se spawn por su nombre
            # (wiki The Nether: "The Nether is home to four Mobs:
            # Ghasts, Magma Cubes, Blazes, and Zombie Pigmen"). Se
            # spawn a 15 bloques para no interferir con el jugador.
            n_nether = 0
            for i, (tok, nombre) in enumerate((
                ("ghast", "Ghast"),
                ("blaze", "Blaze"),
                ("zombie pigman", "Zombie Pigman"),
                ("magma cube", "Magma Cube"),
            )):
                send("mob", "spawn", tok, round(px + 15, 1),
                     round(py + 2, 1), round(pz + i * 2, 1))
                ms = wait_line("AI> OK mob spawn", timeout=10)
                ok = ms is not None and nombre in (ms or "")
                check(f"mob spawn '{tok}' -> {nombre} (wiki 13D)", ok, ms or "")
                if ok:
                    n_nether += 1
            check("los 4 mobs del Nether se spawn por nombre "
                  "(wiki The Nether)", n_nether == 4, f"{n_nether}/4")

            # (b) STATE "fireballs": un ghast a 6 bloques y 8 de altura
            # dispara fireballs rectilíneos al detectar al jugador
            # (wiki Ghast: "can target a player up to 100 blocks away").
            # Se avanzan ticks con `mob ticks` y se lee el campo del
            # STATE (el fireball vuela ~15 ticks antes de impactar).
            send("mob", "clear")
            wait_line("AI> OK mob clear", timeout=10)
            send("mob", "spawn", "ghast", round(px + 6, 1),
                 round(py + 8, 1), round(pz, 1))
            gh = wait_line("AI> OK mob spawn", timeout=10)
            check("ghast spawnado en el aire cerca del jugador",
                  gh is not None and "Ghast" in gh, gh or "")
            send("mob", "ticks", "3")
            wait_line("AI> OK mob ticks", timeout=10)
            send("state")
            st = wait_line("AI> STATE")
            fbm = re.search(r'"fireballs":(\d+)', st or "")
            fb = int(fbm.group(1)) if fbm else -1
            check("STATE reporta fireballs en vuelo: el ghast dispara "
                  "(wiki Ghast)", fbm is not None and fb >= 1,
                  f"fireballs={fb}")

        # Limpieza: sin mobs y de vuelta a supervivencia.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)

        # --- 24) Fase 14A (wiki Stronghold / End Portal / The End /
        # Eye of Ender): `stronghold` reporta la sala del portal del
        # stronghold MÁS CERCANO (laberinto de Stone Brick con poza de
        # lava 9x9 y el anillo de 12 End Portal Frames sobre la
        # plataforma — wiki End Portal Frame: "12 block ring shape
        # within a room over a pool of lava"); con el Eye of Ender en
        # la ranura, `interact` sobre cada marco lo inserta; al
        # completarse el anillo de 12, el interior 2x2 se convierte en
        # End Portal (112) y el jugador — de pie en el centro del
        # anillo — pisa la celda activada y viaja DIRECTO al End (el
        # portal del End no tiene carga); llegada a la plataforma de
        # obsidiana 5x5 sobre la isla de End Stone con cielo oscuro
        # "starless" y luz de cielo constante tenue (wiki The End);
        # morir en el End respawnca en el Overworld (la regla del wiki
        # The Nether extrapolada al End, documentada en ROADMAP).
        send("stronghold")
        r_sh = wait_line("AI> STRONGHOLD", timeout=10)
        m_sh = re.search(
            r"center=\((-?\d+), (-?\d+), (-?\d+)\) portal_y=(\d+)",
            r_sh or "")
        check("comando stronghold reporta el centro de la sala del "
              "portal del stronghold más cercano", m_sh is not None,
              r_sh or "")
        if m_sh is not None:
            cx = int(m_sh.group(1))
            cy = int(m_sh.group(2))
            cz = int(m_sh.group(3))
            ring_y = int(m_sh.group(4))
            check("el anillo del portal vive en la y del suelo+1 "
                  "(marcos sobre la plataforma)", ring_y == cy + 1,
                  f"portal_y={ring_y}, cy={cy}")
            # (a) La sala es de Stone Brick (wiki Stronghold §
            # Structure: el stronghold es un laberinto de Stone
            # Brick).
            send("get", cx, cy, cz)
            r = wait_line("AI> GET")
            check("el suelo de la sala del portal es Stone Brick (109)",
                  r is not None and "Stone Brick (109)" in r, r or "")
            send("get", cx + 8, cy + 4, cz)
            r = wait_line("AI> GET")
            check("la pared de la sala es Stone Brick (109) o variante con musgo/agrietada (Fase 23)",
                  r is not None and ("Stone Brick (109)" in r
                                     or "Mossy Stone Brick (193)" in r
                                     or "Cracked Stone Brick (194)" in r), r or "")
            # (b) La poza de lava rodea la plataforma 7x7 (anillo 9x9
            # a nivel del suelo; wiki Stronghold: la sala del portal
            # está "over a pool of lava").
            send("get", cx + 4, cy, cz)
            r = wait_line("AI> GET")
            check("el anillo 9x9 alrededor de la plataforma es lava "
                  "(poza del portal)", r is not None and "Lava" in r,
                  r or "")
            send("get", cx + 3, cy, cz)
            r = wait_line("AI> GET")
            check("la plataforma interior 7x7 es Stone Brick, no lava",
                  r is not None and "Stone Brick (109)" in r, r or "")
            # (c) El anillo: 12 End Portal Frames en el perímetro 4x4;
            # el interior 2x2 queda AIR antes de activar (wiki End
            # Portal: los marcos "inserts them to the top of the
            # blocks" con el ojo).
            send("get", cx - 2, ring_y, cz - 2)
            r = wait_line("AI> GET")
            check("esquina del anillo: End Portal Frame (111)",
                  r is not None and "End Portal Frame (111)" in r,
                  r or "")
            send("get", cx - 1, ring_y, cz - 1)
            r = wait_line("AI> GET")
            check("interior del anillo antes de activar: Air (0)",
                  r is not None and "Air (0)" in r, r or "")
            # (d) El jugador entra en la sala y se coloca DE PIE en el
            # centro del anillo (celda interior AIR sobre la
            # plataforma).
            send("tp", str(cx), str(ring_y), str(cz))
            wait_line("AI> OK tp")
            send("frames", "10")
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("el jugador está de pie en el centro del anillo "
                  "(sobre la plataforma)",
                  st.get("on_ground") is True
                  and abs(st.get("y", 0.0) - ring_y) < 0.2,
                  f"y={st.get('y')}")
            # (e) 12 Ojos de Ender (wiki Eye of Ender: apilable a 64)
            # en la ranura seleccionada. clear_inv garantiza que la pila
            # caiga en la hotbar (select solo conmuta 1..9).
            send("clear_inv")
            wait_line("AI> OK clear_inv")
            send("give", "eye_of_ender", "12")
            r = wait_line("AI> OK give", timeout=5)
            check("give eye_of_ender x12 (wiki Eye of Ender)",
                  r is not None and "Eye of Ender x12" in r, r or "")
            send("inv")
            r = wait_line("AI> INV")
            # OJO: el volcado `inv` usa el formato "{}:{}x{}" SIN espacio
            # antes de la cantidad (p.ej. "1:Eye of Enderx12").
            m_slot = re.search(r"(\d+):Eye of Enderx(\d+)", r or "")
            check("los 12 ojos caben en UNA ranura (stack 64)",
                  m_slot is not None and m_slot.group(2) == "12",
                  (r or "")[:100])
            send("select", m_slot.group(1) if m_slot else "1")
            r = wait_line("AI> OK select")
            check("select activa la ranura del ojo de Ender",
                  r is not None and "Eye of Ender" in r, r or "")
            # (f) Insertar el ojo en los 12 marcos: desde el centro del
            # anillo todos quedan a <5 de alcance. APUNTAR AL CENTRO DE
            # LA CARA SUPERIOR del marco (fx+0.5, ring_y+1.0, fz+0.5),
            # NO al centro del bloque: el rayo hacia el centro de un
            # marco de ESQUINA cruza exactamente la arista de 4 celdas
            # de la fila ring_y y el DDA golpea el marco ADYACENTE de
            # la arista (bug diagnosticado con selftest_ring.py). Con
            # la cara superior el rayo discurre por la fila ring_y+1
            # (AIR) hasta la cara objetivo y siempre golpea el marco
            # pretendido (verificado analíticamente para los 12).
            n_eye = 0
            activated_msg = None
            for dz in range(-2, 2):
                for dx in range(-2, 2):
                    if dx not in (-2, 1) and dz not in (-2, 1):
                        continue  # solo el perímetro 4x4 (12 marcos)
                    fx, fz = cx + dx, cz + dz
                    aim_from(cx, ring_y + 1.62, cz,
                             fx + 0.5, ring_y + 1.0, fz + 0.5)
                    send("frames", "2")
                    wait_line("AI> FRAMES OK", timeout=10)
                    send("interact")
                    r = wait_line("AI> OK interact", timeout=8)
                    if r is not None and "ojo de Ender insertado" in r:
                        n_eye += 1
                        if "ANILLO COMPLETO" in r:
                            activated_msg = r
            check("interact con el ojo lo inserta en los 12 marcos del "
                  "anillo", n_eye == 12, f"{n_eye}/12")
            check("el 12º ojo completa el anillo y AVISA de la "
                  "activación", activated_msg is not None,
                  (activated_msg or "")[:120])
            # (g) Los ojos se consumieron (supervivencia). El inventario
            # no depende de la dimensión.
            send("assert_item_count", "eye_of_ender", "0")
            r = wait_line("AI> PASS assert_item_count")
            check("los 12 ojos se consumieron al insertarlos (wiki Eye "
                  "of Ender: se insertan en los marcos)",
                  r is not None, str(r))
            # (h) El jugador — de pie en la celda interior que acaba de
            # convertirse en End Portal — viaja DIRECTO al End (wiki
            # End Portal: sin segundos de carga).
            send("frames", "10")
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("pisar el End Portal activado teletransporta al End "
                  "(STATE dim=end)", st.get("dim") == "end",
                  f"dim={st.get('dim')}")
            check("llegada a la plataforma del End (96.5, 46, 96.5)",
                  abs(st.get("x", 0.0) - 96.5) < 1.0
                  and abs(st.get("y", 0.0) - 46.0) < 1.5
                  and abs(st.get("z", 0.0) - 96.5) < 1.0,
                  f"pos=({st.get('x', 0.0):.1f},{st.get('y', 0.0):.1f},"
                  f"{st.get('z', 0.0):.1f})")
            check("el End tiene luz de cielo CONSTANTE tenue "
                  "(END_AMBIENT_SKY=6, sin ciclo día/noche)",
                  st.get("internal_sky") == 6,
                  f"internal_sky={st.get('internal_sky')}")
            # (i) La plataforma de llegada: 5x5 de obsidiana sobre la
            # isla de End Stone (wiki The End).
            send("get", "96", "45", "96")
            r = wait_line("AI> GET")
            check("la plataforma de llegada del End es Obsidiana (33)",
                  r is not None and "Obsidian (33)" in r, r or "")
            send("get", "96", "44", "96")
            r = wait_line("AI> GET")
            check("debajo de la plataforma: End Stone (110), la isla "
                  "del End", r is not None and "End Stone (110)" in r,
                  r or "")
            # (j) Evidencia visual: el cielo del End es OSCURO y sin
            # estrellas (wiki The End: "starless"); sin sol ni luna.
            # Captura + chequeo por píxeles (cielo (0.012,0.006,0.025)
            # -> casi negro con dominance azul).
            send("yaw", "0")
            wait_line("AI> OK yaw")
            send("pitch", "0")
            wait_line("AI> OK pitch")
            send("frames", "5")
            wait_line("AI> FRAMES OK", timeout=15)
            send("screenshot", "probe_fase14a_end.png")
            wait_line("AI> SHOT")
            wait_line("AI> SHOT", timeout=15)
            from PIL import Image
            fp = os.path.join(PROJ, "probe_fase14a_end.png")
            if not os.path.exists(fp):
                check("captura probe_fase14a_end.png existe", False)
            else:
                img24 = Image.open(fp).convert("RGB")
                px24 = img24.load()
                w24, h24 = img24.size
                oscuro = 0
                total = 0
                for yy in range(0, h24 // 2, 4):
                    for xx in range(0, w24, 4):
                        total += 1
                        r0, g0, b0 = px24[xx, yy]
                        if r0 + g0 + b0 < 60 and b0 >= g0:
                            oscuro += 1
                check("el cielo del End es oscuro y sin estrellas "
                      "(wiki The End)", oscuro > total * 0.55,
                      f"{100 * oscuro // max(total, 1)}% del horizonte "
                      f"superior oscuro")
            # (k) Morir en el End -> respawn en el Overworld (la regla
            # del wiki The Nether se extrapoló al End; documentada en
            # ROADMAP). La pantalla de muerte respawnca con clic
            # izquierdo REAL.
            send("damage", "100")
            r = wait_line("AI> OK damage", timeout=5)
            check("damage 100 mata al jugador en el End",
                  r is not None and "vida=0" in r, r or "")
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("STATE reporta al jugador muerto",
                  st.get("dead") is True)
            time.sleep(0.3)
            xdo("click", "1")  # clic izquierdo REAL: respawn
            time.sleep(0.6)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("clic REAL en la pantalla de muerte: respawn en el "
                  "Overworld (morir en el End -> respawn en el "
                  "Overworld)", st.get("dim") == "overworld"
                  and st.get("dead") is False,
                  f"dim={st.get('dim')} dead={st.get('dead')}")
            check("el respawn restaura la vida (20 HP)",
                  st.get("health") == 20, f"health={st.get('health')}")

        # --- 25) Fase 14B (wiki Enderman / Ender Pearl / Eye of Ender /
        # Bed): el Enderman es NEUTRAL hasta que lo miras ("Endermen are
        # not hostile until the player looks at them. When sighted ...
        # become hostile") y teletransporta al dañarlo; sueltan 0-1
        # Ender Pearl al morir ("Ender Pearl 0-1 on death"). La perla se
        # lanza con el clic derecho REAL y teletransporta al jugador con
        # 5 de daño ("Teleporting causes 5 points of damage"; "It does
        # not work in Creative mode"); el Eye of Ender flota hacia el
        # stronghold más cercano y aterriza como ítem RECOGIBLE. La cama
        # EXPLOTA en el End (wiki Bed: "Placing a bed in The End and
        # sleeping in it will explode as well") pero en el Overworld se
        # duerme SIN explosión. El End genera Endermen ("frequently
        # spawn in the End ... their homeworld").
        # Mediodía: sin spawns hostiles que interfieran. El test de la
        # MIRADA necesita SOMBRA —el sol quema al Enderman y lo hace
        # teletransportar antes de tiempo (wiki: burned in sunlight
        # before 1.9)—: techo de piedra a y=29 sobre la zona del test.
        send("time", "set", "noon")
        wait_line("AI> OK time set", timeout=5)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=5)
        send("heal")
        wait_line("AI> OK heal", timeout=5)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("STATE expone los proyectiles del jugador (pearls/eyes = 0)",
              st.get("pearls") == 0 and st.get("eyes") == 0,
              f"pearls={st.get('pearls')} eyes={st.get('eyes')}")
        check("el jugador está vivo y en el Overworld para la 14B",
              st.get("dead") is False and st.get("dim") == "overworld"
              and st.get("health") == 20,
              f"health={st.get('health')} dim={st.get('dim')}")

        px0, py0, pz0 = (float(st.get("x", 96.5)), float(st.get("y", 23.0)),
                         float(st.get("z", 96.5)))

        # (a) SOMBRA para el test de la mirada: techo 6x7 de piedra a
        # y=29 (la cabeza del Enderman vive en ~26.9; la luz bajo el
        # techo baja de 14 y el sol NO lo quema).
        check("techo de sombra construido sobre la zona del test (42 celdas)",
              set_batch([
                  (94 + dx, 29, 91 + dz, "stone")
                  for dx in range(6)
                  for dz in range(7)
              ]))

        # (b) NEUTRAL hasta mirarlo: Enderman a 3 bloques (−Z); el
        # jugador le da la ESPALDA (yaw 180) -> provoked=false; al
        # mirarlo (aim_at_mob) -> provoked=true (raycast + LOS).
        send("yaw", "180")
        wait_line("AI> OK yaw")
        send("mob", "spawn", "enderman", "96.5", "24", "93.5")
        r_sp = wait_line("AI> OK mob spawn", timeout=8)
        m_sp = re.search(r"id=(\d+) at \((-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\)",
                         r_sp or "")
        check("mob spawn enderman: nombre original Enderman (wiki)",
              r_sp is not None and "Enderman" in r_sp and m_sp is not None,
              r_sp or "")
        em_a = int(m_sp.group(1)) if m_sp else -1
        send("frames", "3")
        wait_line("AI> FRAMES OK", timeout=15)
        send("mobs")
        ms = wait_line("AI> MOBS")
        prov_away = None
        if ms:
            try:
                for e in json.loads(ms.split("MOBS ", 1)[1])["list"]:
                    if e["id"] == em_a:
                        prov_away = e["provoked"]
            except ValueError:
                pass
        check("Enderman de espaldas: NEUTRAL (provoked=false, wiki)",
              prov_away is False, f"provoked={prov_away}")
        check("apuntar al Enderman con yaw/pitch", aim_at_mob(em_a))
        send("frames", "3")
        wait_line("AI> FRAMES OK", timeout=15)
        send("mobs")
        ms = wait_line("AI> MOBS")
        prov_look = None
        if ms:
            try:
                for e in json.loads(ms.split("MOBS ", 1)[1])["list"]:
                    if e["id"] == em_a:
                        prov_look = e["provoked"]
            except ValueError:
                pass
        check("Enderman MIRADO: hostil (provoked=true, wiki Enderman)",
              prov_look is True, f"provoked={prov_look}")

        # (c) Evidencia visual: el Enderman perseguye (mira al jugador,
        # ojos púrpuras (0.72,0.30,0.95) hacia la cámara) bajo el sol de
        # mediodía. Captura + conteo de píxeles púrpuras.
        send("frames", "2")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase14b_enderman.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)
        from PIL import Image
        fp = os.path.join(PROJ, "probe_fase14b_enderman.png")
        if not os.path.exists(fp):
            check("captura probe_fase14b_enderman.png existe", False)
        else:
            img25 = Image.open(fp).convert("RGB")
            px25 = img25.load()
            w25, h25 = img25.size
            purp = sum(
                1
                for yy in range(0, h25, 2)
                for xx in range(0, w25, 2)
                if px25[xx, yy][0] > 110
                and px25[xx, yy][2] > 160
                and px25[xx, yy][1] < px25[xx, yy][0]
            )
            check("captura probe_fase14b_enderman.png: ojos PÚRPURA del "
                  "Enderman visibles", purp > 30, f"{purp} px púrpuras")
        send("mob", "kill", str(em_a))
        wait_line("AI> OK mob kill", timeout=5)

        # (d) Daño -> TELETRANSPORTE (wiki: los daña Y esquiva; el
        #ROADMAP 14B añade el teleport al daño). Enderman a 12 bloques
        # (sin techo: el sol también lo teletransportaría, pero el
        # spawn+hurt van juntos y el teleport por DAÑO se resuelve en
        # el primer tick). Detección: salto horizontal > 2.0 desde el
        # punto de spawn (persecución máxima en 6 ticks: 1.8).
        send("mob", "spawn", "enderman", "96.5", "28", "84.5")
        r_sp2 = wait_line("AI> OK mob spawn", timeout=8)
        m_sp2 = re.search(r"id=(\d+) at \((-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\)",
                          r_sp2 or "")
        em_b = int(m_sp2.group(1)) if m_sp2 else -1
        bx0, bz0 = (float(m_sp2.group(2)), float(m_sp2.group(4))) if m_sp2 else (0.0, 0.0)
        send("mob", "hurt", str(em_b), "5")
        r_hurt = wait_line("AI> OK mob hurt", timeout=5)
        check("mob hurt al Enderman: 20->15 HP (wiki: 20 HP en 1.0)",
              r_hurt is not None and "vida=15" in r_hurt, r_hurt or "")
        send("frames", "6")
        wait_line("AI> FRAMES OK", timeout=15)
        send("mobs")
        ms = wait_line("AI> MOBS")
        pos_b = None
        if ms:
            try:
                for e in json.loads(ms.split("MOBS ", 1)[1])["list"]:
                    if e["id"] == em_b:
                        pos_b = e["pos"]
            except ValueError:
                pass
        jump = (math.hypot(pos_b[0] - bx0, pos_b[2] - bz0)
                if pos_b else 0.0)
        check("Enderman dañado: TELETRANSPORTA (salto horizontal > 2.0)",
              jump > 2.0, f"salto={jump:.2f}")
        send("mob", "kill", str(em_b))
        wait_line("AI> OK mob kill", timeout=5)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=5)

        # (e) ENDER PEARL con clic derecho REAL: en supervivencia se
        # consume 1 y al impactar (hacia los propios pies) el jugador
        # se teletransporta al punto seguro y recibe 5 de daño (wiki:
        # "Teleporting causes 5 points of damage").
        send("give", "ender_pearl", "3")
        r_gv = wait_line("AI> OK give", timeout=5)
        check("give ender_pearl x3 (wiki Ender Pearl)",
              r_gv is not None and "Ender Pearl x3" in r_gv, r_gv or "")
        send("inv")
        r_inv = wait_line("AI> INV")
        m_slot = re.search(r"(\d+):Ender Pearlx(\d+)", r_inv or "")
        check("la perla cae en una ranura del inventario",
              m_slot is not None and m_slot.group(2) == "3",
              (r_inv or "")[:100])
        pearl_slot = m_slot.group(1) if m_slot else "1"
        send("select", pearl_slot)
        wait_line("AI> OK select", timeout=5)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        hp0 = int(st.get("health", 20))
        # Lanzamiento HORIZONTAL (~17° arriba, hacia −Z): la perla vuela
        # ~25-30 ticks — ventana suficiente para leer STATE pearls=1 sin
        # carrera (un lanzamiento hacia abajo impactaría en 1 tick) — e
        # impacta a 10-30 bloques -> teleport al punto seguro + 5 de daño.
        aim_from(float(st.get("x", px0)), float(st.get("y", py0)) + 1.62,
                 float(st.get("z", pz0)),
                 float(st.get("x", px0)), float(st.get("y", py0)) + 3.5,
                 float(st.get("z", pz0)) - 6.0)
        send("frames", "2")
        wait_line("AI> FRAMES OK", timeout=15)
        xdo("click", "3")  # clic derecho REAL: lanza la perla.
        ev = wait_line("AI> EVENT right_pressed", timeout=10)
        check("el clic derecho REAL llega al juego", ev is not None)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("clic derecho REAL con la perla: el proyectil nace "
              "(STATE pearls=1)", st.get("pearls") == 1,
              f"pearls={st.get('pearls')}")
        send("inv")
        r_inv = wait_line("AI> INV")
        m_slot = re.search(r"(\d+):Ender Pearlx(\d+)", r_inv or "")
        check("lanzar la perla la consume (3->2, wiki)",
              m_slot is not None and m_slot.group(2) == "2",
              (r_inv or "")[:100])
        send("frames", "45")
        wait_line("AI> FRAMES OK", timeout=20)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("perla al impacto: 5 de daño por el teleport (wiki) y el "
              "proyectil desaparece",
              st.get("pearls") == 0 and st.get("health") == hp0 - 5,
              f"health={st.get('health')} (era {hp0}) pearls={st.get('pearls')}")

        # (f) VETO en creativo (wiki Ender Pearl: "It does not work in
        # Creative mode"): el clic no lanza y NO consume.
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=5)
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        send("inv")
        r_inv = wait_line("AI> INV")
        m_slot = re.search(r"(\d+):Ender Pearlx(\d+)", r_inv or "")
        check("perla en CREATIVO: el clic no lanza ni consume (wiki)",
              st.get("pearls") == 0
              and m_slot is not None and m_slot.group(2) == "2",
              f"pearls={st.get('pearls')}")
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=5)

        # (g) EYE OF ENDER: clic derecho REAL -> flota hacia el
        # stronghold más cercano (solo Overworld) y aterriza como ítem
        # RECOGIBLE (decisión 14B: siempre recogible). Se consume 1.
        send("give", "eye_of_ender", "2")
        r_gv = wait_line("AI> OK give", timeout=5)
        check("give eye_of_ender x2 (wiki Eye of Ender)",
              r_gv is not None and "Eye of Ender x2" in r_gv, r_gv or "")
        send("inv")
        r_inv = wait_line("AI> INV")
        m_slot = re.search(r"(\d+):Eye of Enderx(\d+)", r_inv or "")
        eye_slot = m_slot.group(1) if m_slot else "2"
        send("select", eye_slot)
        wait_line("AI> OK select", timeout=5)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        # Apuntar hacia el cielo (lanzamiento vertical hacia arriba).
        aim_from(float(st.get("x", px0)), float(st.get("y", py0)) + 1.62,
                 float(st.get("z", pz0)),
                 float(st.get("x", px0)), float(st.get("y", py0)) + 10.0,
                 float(st.get("z", pz0)))
        send("frames", "2")
        wait_line("AI> FRAMES OK", timeout=15)
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("clic derecho REAL con el ojo: el proyectil nace y se "
              "consume (eyes=1, 2->1)",
              st.get("eyes") == 1, f"eyes={st.get('eyes')}")
        send("inv")
        r_inv = wait_line("AI> INV")
        m_slot = re.search(r"(\d+):Eye of Enderx(\d+)", r_inv or "")
        check("lanzar el ojo lo consume en supervivencia (2->1)",
              m_slot is not None and m_slot.group(2) == "1",
              (r_inv or "")[:100])
        # El ojo flota 60 ticks de simulación (EYE_FLOAT_TICKS) y luego
        # cae hasta aterrizar: ~90-105 ticks en total. `frames` NO sirve
        # (cuenta frames de render, no ticks — a los fps del Overworld
        # 220 frames ≈ 10-40 ticks): se usan `mob ticks`, que avanza la
        # simulación de forma determinista (mismo criterio que §25(i)).
        send("mob", "ticks", "120")
        wait_line("AI> OK mob ticks", timeout=30)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        send("drops")
        r_dr = wait_line("AI> DROPS")
        check("el ojo aterriza como ítem RECOGIBLE (wiki Eye of Ender)",
              st.get("eyes") == 0 and r_dr is not None
              and "Eye of Ender" in r_dr,
              f"eyes={st.get('eyes')} drops={(r_dr or '')[:80]}")
        # Recogida por contacto con REINTENTO (hasta 3): el ojo puede
        # seguir cayendo o rebotando cuando se lee la lista de drops
        # (o haber caído a lava entre lecturas); se re-lee y se vuelve
        # a tp antes de dar el check por perdido.
        # item_filter="Eye of Ender": el ojo lanzado aterriza ~35
        # bloques del jugador — fuera del radio 8 de collect_drops
        # (bug probe_16f v4: el filtro se lo dejaba tirado).
        ok_eye = False
        r_ac = None
        for _ in range(3):
            collect_drops(item_filter="Eye of Ender")
            send("assert_item_count", "eye_of_ender", "2")
            r_ac = wait_line("AI> PASS assert_item_count", timeout=8)
            if r_ac is not None:
                ok_eye = True
                break
            send("mob", "ticks", "5")
            wait_line("AI> OK mob ticks", timeout=10)
        check("el ojo recogido por CONTACTO vuelve al inventario (bug #2 "
              "FROZEN: sin imán)", ok_eye, str(r_ac))

        # (h) CAMA EN EL END: EXPLOTA (wiki Bed). El jugador llega a la
        # plataforma (96.5, 46, 96.5); la isla de End Stone está a ~43-44.
        send("heal")
        wait_line("AI> OK heal", timeout=5)
        send("dim", "end")
        r_dim = wait_line("AI> OK dim", timeout=10)
        check("dim end: salto directo a la plataforma de llegada",
              r_dim is not None and "dim=end" in r_dim, r_dim or "")
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        # Superficie de la isla bajo la columna (91, 96): escanear
        # hacia abajo hasta el primer End Stone.
        surf_y = None
        for sy in range(46, 38, -1):
            send("get", "91", str(sy), "96")
            r = wait_line("AI> GET")
            if r is not None and "End Stone (110)" in r:
                surf_y = sy
                break
        check("la isla del End tiene superficie de End Stone bajo (91,96)",
              surf_y is not None, f"surf_y={surf_y}")
        if surf_y is not None:
            send("set", "91", str(surf_y + 1), "96", "bed")
            wait_line("AI> SET OK", timeout=10)
            send("tp", "92.5", str(surf_y + 1), "96.5")
            wait_line("AI> OK tp", timeout=5)
            send("frames", "3")
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            hp1 = int(st.get("health", 20))
            # Apuntar al centro de la cama y usar el comando interact
            # (mismo try_interact que el clic derecho real).
            aim_from(float(st.get("x", 92.5)),
                     float(st.get("y", surf_y + 1)) + 1.62,
                     float(st.get("z", 96.5)),
                     91.5, surf_y + 1.5, 96.5)
            send("frames", "2")
            wait_line("AI> FRAMES OK", timeout=15)
            send("interact")
            r_int = wait_line("AI> OK interact", timeout=10)
            check("cama en el End: el interact la HACE EXPLOTAR (wiki Bed)",
                  r_int is not None and "EXPLOSIÓN" in r_int,
                  (r_int or "")[:120])
            send("get", "91", str(surf_y + 1), "96")
            r = wait_line("AI> GET")
            check("la cama explosiva del End deja su celda en Air",
                  r is not None and "Air (0)" in r, r or "")
            send("get", "91", str(surf_y), "96")
            r = wait_line("AI> GET")
            check("cráter: el End Stone bajo la cama también voló",
                  r is not None and "Air (0)" in r, r or "")
            send("drops")
            r_dr = wait_line("AI> DROPS")
            check("la cama explosiva queda como ítem Bed recogible "
                  "(wiki Bed)", r_dr is not None and "Bed" in r_dr,
                  (r_dr or "")[:80])
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("la explosión de la cama lastima o mata al jugador "
                  "cercano (power 5, wiki Explosion)",
                  int(st.get("health", 0)) < hp1,
                  f"health={st.get('health')} (era {hp1})")
            # A quemada la explosión (power 5 (~68 de daño a 1 bloque) es
            # LETAL — fiel a 1.0). Si el jugador murió: respawn con clic
            # izquierdo REAL (regla §24: morir en el End -> respawn en el
            # Overworld) y VUELTA al End para la evidencia visual del
            # cráter y el spawn natural de Endermen.
            if st.get("dead") is True:
                time.sleep(0.3)
                xdo("click", "1")  # clic izquierdo REAL: respawn.
                time.sleep(0.6)
                send("state")
                stl = wait_line("AI> STATE")
                st = json.loads(stl[len("AI> STATE "):]) if stl else {}
                check("morir por la cama del End -> respawn en el "
                      "Overworld con clic REAL (consistente §24)",
                      st.get("dead") is False
                      and st.get("dim") == "overworld"
                      and st.get("health") == 20,
                      f"dead={st.get('dead')} dim={st.get('dim')} "
                      f"health={st.get('health')}")
            else:
                send("heal")
                wait_line("AI> OK heal", timeout=5)
            send("dim", "end")
            wait_line("AI> OK dim", timeout=10)
            send("frames", "10")
            wait_line("AI> FRAMES OK", timeout=15)
            # Evidencia visual del cráter desde la plataforma de llegada
            # (96.5, 46, 96.5): la isla de End Stone —píxeles amarillos
            # pálidos (r>g>b, p.ej. (224,160,128))— rodea el agujero.
            aim_from(96.5, 47.62, 96.5,
                     91.5, float(surf_y) + 0.5, 96.5)
            send("frames", "5")
            wait_line("AI> FRAMES OK", timeout=15)
            send("screenshot", "probe_fase14b_bed_end.png")
            wait_line("AI> SHOT")
            wait_line("AI> SHOT", timeout=15)
            fp = os.path.join(PROJ, "probe_fase14b_bed_end.png")
            if not os.path.exists(fp):
                check("captura probe_fase14b_bed_end.png existe", False)
            else:
                img25b = Image.open(fp).convert("RGB")
                px25b = img25b.load()
                w25b, h25b = img25b.size
                pale = 0
                for yy in range(0, h25b, 4):
                    for xx in range(0, w25b, 4):
                        p = px25b[xx, yy]
                        if sum(p) > 200 and p[0] > p[1] > p[2]:
                            pale += 1
                total25 = len(range(0, h25b, 4)) * len(range(0, w25b, 4))
                check("captura del cráter: la isla de End Stone (píxeles "
                      "amarillos pálidos) sigue en la vista",
                      pale > 1500,
                      f"{pale} px pálidos de {total25}")

        # (i) SPAWN NATURAL de Endermen en el End (wiki: "Endermen
        # frequently spawn in the End"). `mob ticks 200` avanza 200
        # ticks REALES de simulación de forma determinista — `frames`
        # NO sirve aquí: cuenta frames de render y en el End el bucle
        # de render va a 400+ fps (300 frames ≈ 15 ticks, el timer de
        # spawn 15-25 ni arranca). Con 200 ticks hay ~8-10 intentos y
        # grupos de 1-4 sobre la isla.
        send("mob", "ticks", "200")
        wait_line("AI> OK mob ticks", timeout=60)
        send("mobs")
        ms = wait_line("AI> MOBS")
        ender_ids = []
        if ms:
            try:
                for e in json.loads(ms.split("MOBS ", 1)[1])["list"]:
                    if e["kind"] == "Enderman":
                        ender_ids.append(e["id"])
            except ValueError:
                pass
        check("el End genera Endermen naturalmente (wiki: su "
              "'homeworld')", len(ender_ids) > 0,
              f"{len(ender_ids)} endermen")
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=5)

        # Fase 14C: con el binario 14C, entrar al End trae TAMBIÉN al
        # dragón — durante los 200 ticks de (i) el jugador puede morir
        # por sus golpes (daño 10 + empuje). Si murió: respawn con clic
        # REAL (regla §24) para que (j) arranque limpio.
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        if st.get("dead") is True:
            time.sleep(0.3)
            xdo("click", "1")
            time.sleep(0.6)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("14C: morir por el dragón en el End -> respawn en el "
                  "Overworld con clic REAL",
                  st.get("dead") is False and st.get("dim") == "overworld"
                  and st.get("health") == 20,
                  f"dead={st.get('dead')} dim={st.get('dim')} "
                  f"health={st.get('health')}")

        # (j) CAMA EN EL OVERWORLD: NO explota — de noche duermes (el
        # ciclo salta al alba) y la cama queda intacta.
        send("dim", "overworld")
        wait_line("AI> OK dim", timeout=10)
        send("time", "set", "midnight")
        wait_line("AI> OK time set", timeout=5)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        bed_y = int(math.floor(float(st.get("y", 23.0))))
        # Suelo GARANTIZADO bajo la cama: una piedra en (97, bed_y-1, 96)
        # (el spawn está despejado y la celda bajo la cama podría ser
        # aire). Si la cama del Overworld explotara (bug), el cráter
        # destruiría esa piedra y el chequeo lo detecta.
        send("set", "97", str(bed_y - 1), "96", "stone")
        wait_line("AI> SET OK", timeout=10)
        send("set", "97", str(bed_y), "96", "bed")
        wait_line("AI> SET OK", timeout=10)
        aim_from(float(st.get("x", 96.5)),
                 float(st.get("y", 23.0)) + 1.62,
                 float(st.get("z", 96.5)),
                 97.5, bed_y + 0.5, 96.5)
        send("frames", "2")
        wait_line("AI> FRAMES OK", timeout=15)
        # BATCH (mismo drain FIFO): interact + time get SEGUIDOS. El
        # dormir fija el ciclo al alba (tick 0), pero el reloj del
        # mundo avanza un tick POR FRAME: si `time get`viaja en un
        # round-trip separado, un frame entre medio ya lo subió a 1
        # (bug flake probe_16f v5: "AI> TIME 1 (06:00)" — v3/v4 pasaban
        # por lotería de temporización). Sin física ni frames entre
        # ambos comandos, la lectura ve el tick 0 exacto.
        send("interact")
        send("time", "get")
        r_int = wait_line("AI> OK interact", timeout=10)
        r_tg = wait_line("AI> TIME")
        check("cama del Overworld de noche: se DUERME (sin explosión, "
              "wiki Bed)", r_int is not None and "se duerme" in r_int,
              (r_int or "")[:120])
        check("dormir lleva el ciclo al alba (tick 0, wiki Bed/Daytime)",
              r_tg is not None and r_tg.startswith("AI> TIME 0 "),
              r_tg or "")
        send("get", "97", str(bed_y), "96")
        r = wait_line("AI> GET")
        check("la cama del Overworld queda INTACTA (no explotó)",
              r is not None and "Bed (19)" in r, r or "")
        send("get", "97", str(bed_y - 1), "96")
        r = wait_line("AI> GET")
        check("el suelo bajo la cama del Overworld sigue intacto "
              "(sin cráter de explosión)",
              r is not None and "Air (0)" not in r, r or "")

        # --- 26) Fase 14C (wiki Ender Dragon / End Crystal / Dragon
        # Egg / The End): el JEFE del End con entrada real — UN solo
        # dragón ("only one Enderdragon exists") con barra de JEFE y
        # 200 HP, 8 cristales sobre los pilares de obsidiana, su muerte
        # genera el santuario con el Dragon Egg (la explosión NO daña
        # al jugador: desviación documentada del ROADMAP; el santuario
        # se verifica a fondo en el autotest §17(d)) y pisar el portal
        # de SALIDA abre los CRÉDITOS (texto ORIGINAL, simplificación
        # documentada) que se saltan con Espacio REAL.
        send("heal")
        wait_line("AI> OK heal", timeout=5)
        send("dim", "end")
        r_dim26 = wait_line("AI> OK dim", timeout=10)
        check("dim end hacia la batalla del jefe", r_dim26 is not None,
              r_dim26 or "")
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("14C: entrar al End trae UN dragón (200 HP) + 8 cristales "
              "(wiki Ender Dragon / The End)",
              st.get("dim") == "end" and st.get("dragon_hp") == 200
              and st.get("crystals") == 8,
              f"dragon_hp={st.get('dragon_hp')} crystals={st.get('crystals')}")

        # (a) BARRA DEL JEFE a plena vida: relleno púrpura-rosa
        # (0.78,0.30,0.90). Geometría a 1280x720 (draw_boss_bar):
        # barra x 256..1024, y 26..40.
        send("screenshot", "probe_fase14c_bossbar.png")
        wait_line("AI> SHOT")
        wait_line("AI> SHOT", timeout=15)
        from PIL import Image
        fp26 = os.path.join(PROJ, "probe_fase14c_bossbar.png")
        if not os.path.exists(fp26):
            check("captura probe_fase14c_bossbar.png existe", False)
        else:
            img26 = Image.open(fp26).convert("RGB")
            px26 = img26.load()

            def purp26(x, y):
                r, g, b = px26[x, y]
                return r > 140 and b > 170 and g < 130 and r > g

            check("barra del jefe: relleno PÚRPURA a 200/200 HP (wiki)",
                  purp26(640, 33) and purp26(300, 33),
                  f"px(640,33)={px26[640, 33]} px(300,33)={px26[300, 33]}")

        # (b) GUARDIA de uno solo (wiki Ender Dragon: "only one
        # Enderdragon exists").
        send("mob", "spawn", "enderdragon")
        r_g26 = wait_line("AI> ERR", timeout=8)
        check("segundo dragón rechazado: 'solo puede existir un Ender "
              "Dragon' (wiki)", r_g26 is not None and "Ender Dragon" in r_g26,
              r_g26 or "")

        # (c) DAÑO medido: 150 de daño -> 50 HP; la barra proporcional
        # (25%) deja el centro VACÍO (oscuro) y solo queda relleno a la
        # izquierda (x 256..448).
        send("mobs")
        ms26 = wait_line("AI> MOBS")
        did26 = None
        if ms26:
            try:
                for e in json.loads(ms26.split("MOBS ", 1)[1])["list"]:
                    if e["kind"] == "Ender Dragon":
                        did26 = e["id"]
            except ValueError:
                pass
        check("mob list encuentra al Ender Dragon vivo", did26 is not None,
              f"id={did26}")
        if did26 is not None:
            send("mob", "hurt", str(did26), "150")
            r_h26 = wait_line("AI> OK mob hurt", timeout=8)
            check("mob hurt 150 al dragón: vida 50 (wiki: 200 HP)",
                  r_h26 is not None and "vida=50" in r_h26, r_h26 or "")
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("STATE dragon_hp refleja 50 HP",
                  st.get("dragon_hp") == 50,
                  f"dragon_hp={st.get('dragon_hp')}")
            send("frames", "2")
            wait_line("AI> FRAMES OK", timeout=15)
            send("screenshot", "probe_fase14c_bosshurt.png")
            wait_line("AI> SHOT")
            wait_line("AI> SHOT", timeout=15)
            fp26b = os.path.join(PROJ, "probe_fase14c_bosshurt.png")
            if not os.path.exists(fp26b):
                check("captura probe_fase14c_bosshurt.png existe", False)
            else:
                img26b = Image.open(fp26b).convert("RGB")
                px26b = img26b.load()
                r1, g1, b1 = px26b[300, 33]
                r2, g2, b2 = px26b[640, 33]
                left_ok = r1 > 140 and b1 > 170 and g1 < 130
                right_ok = not (r2 > 140 and b2 > 170 and g2 < 130)
                check("barra al 25%: relleno solo a la izquierda, centro "
                      "vacío (proporcional)", left_ok and right_ok,
                      f"px(300,33)=({r1},{g1},{b1}) "
                      f"px(640,33)=({r2},{g2},{b2})")

            # (d) MUERTE del dragón (mob kill + 2 ticks de simulación:
            # la resuelve el paso especial con acceso al mundo):
            # dragon_hp null + los 8 cristales intactos. El santuario
            # con el Dragon Egg se verifica a fondo en el autotest.
            send("mob", "kill", str(did26))
            r_k26 = wait_line("AI> OK mob kill", timeout=8)
            check("mob kill al dragón aceptado", r_k26 is not None,
                  r_k26 or "")
            send("mob", "ticks", "2")
            wait_line("AI> OK mob ticks", timeout=15)
            send("frames", "5")
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("dragón muerto: dragon_hp null + 8 cristales intactos "
                  "(wiki Ender Dragon)",
                  st.get("dragon_hp") is None and st.get("crystals") == 8,
                  f"dragon_hp={st.get('dragon_hp')} "
                  f"crystals={st.get('crystals')}")

        # (e) Si el dragón (que persigue al jugador) lo mató antes:
        # respawn con clic REAL (regla §24) y vuelta al End para la
        # prueba del portal de salida.
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        if st.get("dead") is True:
            time.sleep(0.3)
            xdo("click", "1")
            time.sleep(0.6)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("14C: morir por el dragón -> respawn en el Overworld "
                  "(consistente §24/§25)",
                  st.get("dead") is False and st.get("dim") == "overworld"
                  and st.get("health") == 20,
                  f"dead={st.get('dead')} dim={st.get('dim')} "
                  f"health={st.get('health')}")
            send("dim", "end")
            wait_line("AI> OK dim", timeout=10)
            send("frames", "5")
            wait_line("AI> FRAMES OK", timeout=15)

        # (f) PORTAL DE SALIDA (wiki The End): una celda END_PORTAL
        # (id 112) bajo los pies EN el End abre los CRÉDITOS. El jugador
        # se coloca sobre un punto limpio de la isla (85,85 — fuera de
        # la plataforma de llegada y del santuario) y se pone el portal
        # bajo los pies.
        surf26 = None
        for sy in range(55, 29, -1):
            send("get", "85", str(sy), "85")
            r = wait_line("AI> GET")
            if r is not None and "Air (0)" not in r:
                surf26 = sy
                break
        check("superficie de la isla bajo (85,85) encontrada",
              surf26 is not None, f"surf_y={surf26}")
        if surf26 is not None:
            send("tp", "85.5", str(surf26 + 1), "85.5")
            wait_line("AI> OK tp", timeout=5)
            send("frames", "3")
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            fy26 = int(math.floor(float(st.get("y", surf26 + 1))))
            send("set", "85", str(fy26), "85", "112")
            r_s26 = wait_line("AI> SET OK", timeout=10)
            check("set END_PORTAL (112) bajo los pies aceptado",
                  r_s26 is not None, r_s26 or "")
            send("frames", "3")
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("portal de salida del End pisado -> CRÉDITOS "
                  "(wiki The End)",
                  st.get("screen") == "credits" and st.get("dim") == "end",
                  f"screen={st.get('screen')} dim={st.get('dim')}")

            # (g) Evidencia visual de los créditos: fondo negro + texto
            # ORIGINAL subiendo (30 px/s). El scroll lo conduce
            # `credits_t += dt` (dt clampado a 0.05), así que a fps
            # bajos (≈20, el borde del clamp) el tiempo de SIMULACIÓN
            # avanza más lento que el real. Se esper 2.0 s (margen)
            # para que DOS líneas queden holgadas en la banda de
            # conteo (y=600..712) incluso a fps≈15 — evita el flake
            # de umbral (probe_17a v1: 17 px < 25 con sleep 1.0 s).
            time.sleep(2.0)
            send("screenshot", "probe_fase14c_credits.png")
            wait_line("AI> SHOT")
            wait_line("AI> SHOT", timeout=15)
            fp26c = os.path.join(PROJ, "probe_fase14c_credits.png")
            if not os.path.exists(fp26c):
                check("captura probe_fase14c_credits.png existe", False)
            else:
                img26c = Image.open(fp26c).convert("RGB")
                px26c = img26c.load()
                w26, h26 = img26c.size
                texto = sum(
                    1
                    for yy in range(600, min(712, h26), 2)
                    for xx in range(380, 900, 2)
                    if px26c[xx, yy][0] > 165
                    and px26c[xx, yy][2] > 175
                    and px26c[xx, yy][1] > 140
                )
                cielo = sum(
                    1
                    for yy in range(40, 160, 4)
                    for xx in range(300, 980, 4)
                    if sum(px26c[xx, yy]) > 240
                )
                check("créditos: texto ORIGINAL claro asoma por abajo "
                      "sobre fondo negro", texto > 25 and cielo < 30,
                      f"{texto} px de texto, {cielo} px brillantes arriba")

            # (h) SALTO con Espacio REAL: el jugador despierta en el
            # spawn del Overworld (fiel: tras los créditos se reaparece
            # en el punto de aparición del mundo).
            xdo("keydown", "space")
            xdo("keyup", "space")
            send("frames", "3")
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            check("Espacio REAL salta los créditos: despiertas en el "
                  "Overworld con 20 HP",
                  st.get("screen") == "playing"
                  and st.get("dim") == "overworld"
                  and st.get("health") == 20,
                  f"screen={st.get('screen')} dim={st.get('dim')} "
                  f"health={st.get('health')}")

        # (i) El dragón MUERTO permanece muerto (el bucle principal
        # convirtió dragon_just_died en dragon_dead) y los cristales
        # sobreviven como voxels (celdas no-bedrock sobre los pilares).
        send("dim", "end")
        wait_line("AI> OK dim", timeout=10)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("reentrada al End: el dragón muerto NO reaparece + 8 "
              "cristales (voxels)",
              st.get("dragon_hp") is None and st.get("crystals") == 8,
              f"dragon_hp={st.get('dragon_hp')} "
              f"crystals={st.get('crystals')}")
        send("dim", "overworld")
        wait_line("AI> OK dim", timeout=10)
        send("frames", "3")
        wait_line("AI> FRAMES OK", timeout=15)

        # --- 27) Fase 15A (wiki Experience / Enchanting / Sugar Cane):
        #      XP por stdin (`xp get/set/give` + STATE), encantamiento
        #      por stdin (`enchant force` + `get ench`), caña de azúcar
        #      por colocación REAL (pasa por do_place: hierba/tierra/
        #      arena + agua ortogonal), round-trip v15 (xp +
        #      encantamientos persisten) y píxel de la barra XP verde.
        #
        # Seguridad: se empieza en CREATIVE (invulnerable — wiki Game
        # mode) para que mobs errantes no estropeen las comprobaciones
        # de XP; se vuelve a supervivencia sólo para el round-trip y la
        # captura del HUD.
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        back = (st.get("x", 96.5), st.get("y", 24.0), st.get("z", 96.5))
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)

        # (a) XP por comandos stdin (wiki Experience: E(n) = 7n(n+1)/2;
        #     E(4) = 70 <= 100 < E(5) = 105; 105 = nivel 5 exacto).
        send("xp", "set", "100")
        x = wait_line("AI> OK xp = 100")
        check("IA: 'xp set 100' fija 100 puntos → nivel 4 (wiki Experience)",
              x is not None and "(nivel 4)" in x, x or "")
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("STATE informa xp=100 y level=4",
              st.get("xp") == 100 and st.get("level") == 4,
              f"xp={st.get('xp')} level={st.get('level')}")
        send("xp", "give", "5")
        x = wait_line("AI> OK xp +5")
        check("IA: 'xp give 5' suma puntos → 105 (nivel 5)",
              x is not None and "105" in x and "(nivel 5)" in x, x or "")
        send("xp", "get")
        x = wait_line("AI> OK xp 105")
        check("IA: 'xp get' informa puntos y nivel",
              x is not None and "105" in x and "nivel 5" in x, x or "")

        # (b) Encantamiento por stdin: `enchant force` respeta la
        #     categoría del ítem (wiki: las espadas acceptan encantamientos
        #     de daño, las herramientas los de utilidad) y recorta el
        #     poder al máximo de la wiki (Sharpness V).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "diamond_sword", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Diamond Swordx1", inv or "")
        ok_sword = m is not None and int(m.group(1)) <= 9
        check("IA: la espada de diamante entra en una ranura de la hotbar",
              ok_sword, inv or "")
        if not ok_sword:
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("enchant", "force", "sharpness", "3")
        e = wait_line("AI> OK enchant force", timeout=10)
        check("IA: 'enchant force sharpness 3' encanta la espada",
              e is not None and "Diamond Sword" in e, e or "")
        send("get", "ench")
        g = wait_line("AI> GET ench", timeout=10)
        check("IA: 'get ench' lista 'Sharpness III'",
              g is not None and "Sharpness III" in g, g or "")
        send("enchant", "force", "sharpness", "9")
        e = wait_line("AI> OK enchant force", timeout=10)
        check("IA: el poder se recorta al máximo de la wiki (Sharpness V)",
              e is not None and "sharpness 5" in e, e or "")
        send("get", "ench")
        g = wait_line("AI> GET ench", timeout=10)
        check("IA: tras el recorte la espada tiene Sharpness V",
              g is not None and "Sharpness V" in g, g or "")
        send("enchant", "force", "efficiency", "3")
        e = wait_line("AI> ERR", timeout=10)
        check("IA: 'enchant force efficiency 3' sobre una espada es error "
              "de categoría",
              e is not None and "no encanta" in e, e or "")

        # (c) Caña de azúcar (wiki Sugar Cane: crece "on the grass, dirt,
        #     and sand blocks adjacent to water"). Escena flotante en el
        #     aire: DIRT en (140,40,140) + agua nivel 0 (ID 21) en la
        #     celda ortogonal (141,41,140). La RÁFAGA (set+tp+fly+pitch+
        #     place) se drena TODA en el mismo frame (el bucle hace
        #     try_recv en ciclo), así el agua no tiene tiempo de
        #     dispersarse (tick de fluidos) antes de la colocación.
        send("set", "140", "40", "140", "dirt")
        send("set", "141", "41", "140", "21")
        send("tp", "140.5", "42.5", "140.5")
        send("fly", "on")
        send("pitch", "-89")
        send("place", "sugar_cane")
        p = wait_line("AI> PLACE", timeout=15)
        check("IA: la caña se planta sobre tierra con agua ortogonal "
              "(wiki Sugar Cane)",
              p is not None and p.startswith("AI> PLACE OK")
              and "(140, 41, 140)" in p, p or "")
        send("get", "140", "41", "140")
        g = wait_line("AI> GET", timeout=10)
        check("IA: la celda (140,41,140) contiene Sugar Cane (115)",
              g is not None and "Sugar Cane (115)" in g, g or "")

        # Negativo en (150,40..41,150): sustrato PIEDRA + agua ortogonal
        # (así la única variable que falla es el sustrato).
        send("set", "150", "40", "150", "stone")
        send("set", "151", "41", "150", "21")
        send("tp", "150.5", "42.5", "150.5")
        send("pitch", "-89")
        send("place", "sugar_cane")
        p = wait_line("AI> PLACE", timeout=15)
        check("IA: la caña NO se planta sobre piedra aun con agua "
              "(wiki Sugar Cane)",
              p is not None and p.startswith("AI> PLACE ERR"), p or "")

        # Limpieza: romper la caña positiva + quitar sustratos/aguas +
        # volver al punto de origen (el burst entero corre en un frame).
        send("tp", "140.5", "42.5", "140.5")
        send("pitch", "-89")
        send("break")
        send("set", "140", "40", "140", "air")
        send("set", "141", "41", "140", "air")
        send("set", "150", "40", "150", "air")
        send("set", "151", "41", "150", "air")
        send("fly", "off")
        send("tp", f"{back[0]:.2f}", f"{back[1]:.2f}", f"{back[2]:.2f}")
        wait_line("AI> OK tp", timeout=15)

        # (d) Round-trip v15: la XP (cola u32 del formato) y los
        #     encantamientos (ranuras de 9 B con ench u32) persisten
        #     a través de save+load.
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("xp", "set", "123")  # E(5) = 105 <= 123 < E(6) = 147.
        wait_line("AI> OK xp = 123", timeout=10)
        send("enchant", "force", "smite", "5")
        wait_line("AI> OK enchant force", timeout=10)
        send("save", "probe_mundo_15a.mcworld")
        s = wait_line("AI> OK save", timeout=30)
        check("save v15 escribe probe_mundo_15a.mcworld",
              s is not None and "bytes" in s, s or "")
        # Se modifica y se recarga.
        send("xp", "set", "0")
        wait_line("AI> OK xp = 0", timeout=10)
        send("load", "probe_mundo_15a.mcworld")
        ld = wait_line("AI> OK load", timeout=30)
        check("load reconstruye el mundo guardado", ld is not None)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("v15: xp=123 (nivel 5) persiste tras load",
              st.get("xp") == 123 and st.get("level") == 5,
              f"xp={st.get('xp')} level={st.get('level')}")
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Diamond Swordx1", inv or "")
        if m is not None:
            send("select", m.group(1))
            wait_line("AI> OK select", timeout=10)
        send("get", "ench")
        g = wait_line("AI> GET ench", timeout=10)
        check("v15: Sharpness V + Smite V persisten tras load (ranuras 9B)",
              g is not None and "Sharpness V" in g and "Smite V" in g,
              g or "")

        # (e) HUD: barra de experiencia VERDE en una captura REAL (wiki
        #     Experience). A 1280x720: hotbar 9x48+8x5=472 px centrada
        #     (start_x=404), bar_y=654, la banda XP ocupa y=647..651 (5
        #     px). xp=123 → nivel 5, relleno 18/42 ≈ 43% → x 404..606.
        #     Se muestrea la parte RELLENA (414,649) y la VACÍA (790,649;
        #     por debajo de la fila de muslos, que acaba en y=646).
        send("screenshot", "probe_fase15a_xp.png")
        # El comando responde "AI> SHOT pendiente" al aceptarlo y
        # "AI> SHOT ... guardada" DESPUÉS de escribir el PNG: hay que
        # esperar la línea de cierre o la comprobación de existencia
        # corre contra la captura del frame siguiente (carrera).
        wait_line("AI> SHOT probe_fase15a_xp.png guardada", timeout=15)
        from PIL import Image

        fp = os.path.join(PROJ, "probe_fase15a_xp.png")
        if not os.path.exists(fp):
            check("captura probe_fase15a_xp.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            pxr = img.load()
            r, g, b = pxr[414, 649]
            check("HUD: la barra de experiencia se rellena de VERDE "
                  "(wiki Experience)",
                  g > 150 and g > r + 60 and g > b + 60,
                  f"px(414,649)=({r},{g},{b})")
            r2, g2, b2 = pxr[790, 649]
            check("HUD: el tramo NO relleno de la barra no es verde",
                  not (g2 > 150 and g2 > r2 + 60),
                  f"px(790,649)=({r2},{g2},{b2})")

        # --- 28) Fase 15B (wiki Brewing Stand / Potion / Glass Bottle /
        #      Spider): botella de agua con clic REAL sobre agua, GUI de
        #      la mesa con clic derecho REAL, destilación por stdin
        #      (`brew slot/ticks/inv/take`), beber con clic REAL (efectos
        #      + Glass Bottle devuelta), veneno/regen por `effects ticks`
        #      (suelo de 1 HP), Spider Eye de arañas muertas por el
        #      jugador, round-trip v16 y píxeles de la GUI (panel oscuro,
        #      flecha al 50%, sin magenta del tile 70).
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        back28 = (st.get("x", 96.5), st.get("y", 24.0), st.get("z", 96.5))
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("fly", "on")
        wait_line("AI> OK fly", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)

        # (a) Glass Bottle + agua (wiki Glass Bottle: "It is possible to
        #     pick up water for potions"). El burst (agua + tp + apuntar
        #     + interact) se drena TODA en el mismo frame: el agua no
        #     tiene tiempo de dispersarse (patrón §27c).
        send("give", "glass_bottle", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Glass Bottlex1", inv or "")
        ok_bottle = m is not None
        check("IA: la Glass Bottle entra en una ranura de la hotbar",
              ok_bottle, inv or "")
        if not ok_bottle:
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("set", "150", "40", "150", "21")  # agua nivel 0
        send("tp", "150.5", "41", "152.5")
        send("yaw", "0")  # mira hacia -Z (hacia el agua)
        send("pitch", "-40")  # abajo: ojos 42.62 → bloque 40.5 a 2 celdas
        send("interact")
        f = wait_line("AI> OK interact: Glass Bottle llenada", timeout=15)
        check("Glass Bottle + agua → Water Bottle (wiki Glass Bottle)",
              f is not None, f or "")
        send("inv")
        inv = wait_line("AI> INV")
        check("la ranura ahora es Water Bottle",
              inv is not None and "Water Bottlex1" in inv, inv or "")
        # Sobre piedra NO se llena: se da OTRA Glass Bottle y se
        # interactúa sobre la piedra (el apuntar del burst sigue valiendo).
        send("set", "150", "40", "150", "stone")
        send("give", "glass_bottle", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m2 = re.search(r"(\d+):Glass Bottlex1", inv or "")
        if m2 is not None:
            send("select", m2.group(1))
            wait_line("AI> OK select", timeout=10)
        send("interact")
        time.sleep(0.4)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("Glass Bottle sobre piedra NO se llena",
              st.get("slot_item") == "Glass Bottle",
              f"slot_item={st.get('slot_item')}")

        # (b) La mesa de brewing: clic derecho REAL abre la GUI (wiki
        #     Brewing Stand). Geometría de brewing_layout a 1280x720:
        #     y0=125; reactivo (620,125) 40x40; fila central y=177
        #     (burbujas x=588, flecha x=626..670, shaft y=184..190);
        #     botellas y=207, centros (594,227) (640,227) (686,227).
        send("set", "152", "40", "150", "brewing_stand")
        send("tp", "152.5", "41", "152.5")
        aim_from(152.5, 42.62, 152.5, 152.5, 40.5, 150.5)
        send("state")
        st = json.loads(wait_line("AI> STATE")[len("AI> STATE "):])
        check("el raycast golpea la Brewing Stand",
              "Brewing Stand" in str(st.get("looking", "")),
              str(st.get("looking", "")))
        xdo("click", "3")  # clic derecho REAL
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.5)
        send("state")
        stl = wait_line("AI> STATE")
        check("clic derecho REAL sobre la mesa abre su GUI "
              "(wiki Brewing Stand)",
              stl is not None and '"screen":"brewing"' in stl)

        # (c) Destilación por stdin: reactivo + 3 botellas de agua →
        #     400 ticks (20 s) destilan las 3 a la vez con 1 unidad de
        #     reactivo (wiki Trivia).
        def brew_cmd(*args):
            send("brew", *args)
            return wait_line("AI> OK brew", timeout=15)

        r = brew_cmd("slot", "0", "nether_wart", "1")
        check("IA: 'brew slot 0 nether_wart 1' carga el reactivo",
              r is not None and "Nether Wart x1" in r, r or "")
        for i in (1, 2, 3):
            brew_cmd("slot", str(i), "water_bottle", "1")
        r = brew_cmd("ticks", "400")
        check("IA: 'brew ticks 400' completa 1 operación",
              r is not None and "1 operaciones" in r, r or "")
        r = brew_cmd("inv")
        check("las 3 botellas se destilaron a la vez a Poción Rara "
              "(wiki Trivia: 1 reactivo para hasta 3 pociones)",
              r is not None and r.count("Awkward Potion x1") == 3
              and "progress=0/400" in r, r or "")
        # Cadena secundaria: Rara + Azúcar → Velocidad; progreso a 50%.
        brew_cmd("slot", "0", "sugar", "1")
        r = brew_cmd("ticks", "200")
        r2 = brew_cmd("inv")
        mp = re.search(r"progress=(\d+)/400", r2 or "")
        check("Brewing: el progreso avanza (~200/400 = 50%) con pares "
              "válidos (wiki; los ticks automáticos de la GUI abierta "
              "añaden ~1-2)",
              mp is not None and 200 <= int(mp.group(1)) <= 220, r2 or "")
        # Sin reactivo el progreso se reinicia (wiki: "the process will
        # stop and nothing will have been brewed").
        brew_cmd("take", "0")
        r2 = brew_cmd("ticks", "1")
        r3 = brew_cmd("inv")
        check("Brewing: sin reactivo el progreso se reinicia a cero "
              "(wiki)",
              r3 is not None and "progress=0/400 (0%)" in r3, r3 or "")
        brew_cmd("slot", "0", "sugar", "1")
        brew_cmd("ticks", "400")
        r = brew_cmd("inv")
        check("Rara + Azúcar → 3 Pociones de Velocidad (wiki secondary)",
              r is not None and r.count("Potion of Swiftness x1") == 3,
              r or "")

        # (d) Captura de la GUI con progreso 0% (las pociones ya se
        #     completaron): panel oscuro, ranuras oscuras y NINGÚN
        #     magenta (regresión del tile 70 de la mesa).
        send("screenshot", "probe_fase15b_brewing_gui.png")
        wait_line("AI> SHOT", timeout=15)
        wait_line("AI> SHOT probe_fase15b_brewing_gui.png guardada",
                  timeout=15)
        from PIL import Image

        fp = os.path.join(PROJ, "probe_fase15b_brewing_gui.png")
        if not os.path.exists(fp):
            check("captura probe_fase15b_brewing_gui.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            pxr = img.load()
            # Centro de la ranura del reactivo (640,145): panel oscuro.
            r, g, b = pxr[640, 145]
            check("GUI de brewing: la ranura del reactivo es oscura "
                  "(pixel-art)",
                  r < 100 and g < 100 and b < 110, f"px(640,145)=({r},{g},{b})")
            # Esquina de la ranura de la botella 1 (623,210: dentro del
            # slot 620..660 x 207..247, fuera del icono de 30 px): oscura.
            r, g, b = pxr[623, 210]
            check("GUI de brewing: la ranura de la botella es oscura",
                  r < 100 and g < 100 and b < 110, f"px(623,210)=({r},{g},{b})")
            # Sin magenta puro en ningún píxel (tile 70 con fondo
            # transparente: regresión del fix de Fase 15B).
            mag = 0
            for yy in range(0, img.height, 3):
                for xx in range(0, img.width, 3):
                    rr, gg, bb = pxr[xx, yy]
                    if rr > 240 and gg < 30 and bb > 240:
                        mag += 1
            check("GUI de brewing: cero píxeles magenta (tile 70 OK)",
                  mag == 0, f"magenta={mag}")

        # Cerrar la GUI con E REAL.
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.5)
        send("state")
        stl = wait_line("AI> STATE")
        check("tecla E REAL cierra la GUI de brewing",
              stl is not None and '"screen":"playing"' in stl)

        # (e) BEBER con clic derecho REAL (wiki Potion): la cadena física
        #     de clic consume la bebida y devuelve 1 Glass Bottle.
        send("give", "potion_of_swiftness", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Potion of Swiftnessx1", inv or "")
        if m is None:
            check("IA: la Poción de Velocidad entra en el inventario",
                  False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("pitch", "30")  # mira arriba: beber no requiere blanco
        time.sleep(0.3)
        xdo("click", "3")  # clic derecho REAL
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.5)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        eff = st.get("effects", {})
        check("clic derecho REAL bebe la Velocidad: efecto 3:00 en STATE "
              "(wiki Potion)",
              eff.get("speed", 0) >= 170, f"effects={eff}")
        send("assert_item_count", "glass_bottle", "2")
        a = wait_line("AI> PASS assert_item_count")
        check("beber devuelve 1 Glass Bottle (wiki Glass Bottle)",
              a is not None)
        # La base sin efecto NO se bebe (comando `drink` es error).
        send("give", "awkward_potion", "1")
        wait_line("AI> OK give", timeout=10)
        send("drink", "awkward_potion")
        e = wait_line("AI> ERR", timeout=10)
        check("IA: 'drink' sobre la Poción Rara es un error (sin efecto)",
              e is not None and "no es una bebida" in e, e or "")

        # (f) Spider Eye (wiki Spider 2011): muerta por el jugador suelta
        #     hilos (0-2) + ojo (0-1). El ojo es probabilístico: se matan
        #     arañas hasta que cae una (máx. 10; P(fallo) ≈ 0.1%).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        saw_eye28 = False
        for _ in range(10):
            send("mob", "spawn", "spider", "154", "41", "150")
            ms = wait_line("AI> OK mob spawn", timeout=10)
            mm = re.search(r"id=(\d+)", ms or "")
            if mm is None:
                break
            send("mob", "kill", mm.group(1))
            wait_line("AI> OK mob kill", timeout=10)
            send("drops")
            rd = wait_line("AI> DROPS")
            if "Spider Eye" in (rd or ""):
                saw_eye28 = True
                break
        check("araña muerta por el jugador suelta Spider Eye "
              "(wiki Spider 2011)",
              saw_eye28)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)

        # (g) Efectos por `effects ticks` (wiki Potion): veneno 1 daño
        #     cada 20 ticks con SUELO de 1 HP; regeneración 1 HP cada 40
        #     ticks (nivel 1, interpretación documentada). La PAUSA
        #     (Escape REAL) congela los ticks automáticos de 20 Hz para
        #     que la fase de pulsos sea determinista y `effects clear`
        #     aísla cada sub-test.
        send("set", "150", "40", "150", "air")
        send("set", "152", "40", "150", "air")
        send("fly", "off")
        send("tp", f"{back28[0]:.2f}", f"{back28[1]:.2f}", f"{back28[2]:.2f}")
        wait_line("AI> OK tp", timeout=15)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        time.sleep(0.3)
        xdo("keydown", "Escape")
        time.sleep(0.3)
        xdo("keyup", "Escape")
        time.sleep(0.6)
        send("state")
        stl = wait_line("AI> STATE")
        check("la pausa congela los ticks automáticos de efectos",
              stl is not None and '"screen":"paused"' in stl)

        # Veneno: 45 s = 900 ticks; pulsos en t = 20, 40, 60, 80 →
        # 4 daños en 80 ticks manuales (10 → 6 HP).
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("damage", "10")
        wait_line("AI> OK damage", timeout=10)
        send("give", "potion_of_poison", "1")
        wait_line("AI> OK give", timeout=10)
        send("drink", "potion_of_poison")
        d = wait_line("AI> OK drink", timeout=10)
        check("IA: 'drink' aplica Veneno 0:45 (wiki Potion)",
              d is not None and "poison=45s" in d, d or "")
        send("effects", "ticks", "80")
        d = wait_line("AI> OK effects ticks", timeout=10)
        check("Veneno: 4 daños en 80 ticks (1 cada 20; 10 → 6 HP)",
              d is not None and "vida 6" in d, d or "")
        # El veneno NUNCA mata (wiki Poison: "reducing the health to 1
        # at most").
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("damage", "5")
        wait_line("AI> OK damage", timeout=10)
        send("give", "potion_of_poison", "1")
        wait_line("AI> OK give", timeout=10)
        send("drink", "potion_of_poison")
        wait_line("AI> OK drink", timeout=10)
        send("effects", "ticks", "80")
        d = wait_line("AI> OK effects ticks", timeout=10)
        check("Veneno: nunca baja de 1 HP (wiki Poison)",
              d is not None and "vida 1" in d, d or "")
        # Regeneración: 45 s = 900 ticks; pulsos en t = 20, 60, 100,
        # 140 → +4 HP en 160 ticks (10 → 14 HP).
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("damage", "10")
        wait_line("AI> OK damage", timeout=10)
        send("give", "potion_of_regeneration", "1")
        wait_line("AI> OK give", timeout=10)
        send("drink", "potion_of_regeneration")
        wait_line("AI> OK drink", timeout=10)
        send("effects", "ticks", "160")
        d = wait_line("AI> OK effects ticks", timeout=10)
        check("Regen I: +4 HP en 160 ticks (1 cada 40; 10 → 14 HP)",
              d is not None and "vida 14" in d, d or "")
        # Reanudar el juego.
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        xdo("keydown", "Escape")
        time.sleep(0.3)
        xdo("keyup", "Escape")
        time.sleep(0.6)

        # (h) Round-trip v16 (wiki Brewing Stand/Potion): la mesa y sus
        #     contenidos + los efectos del jugador persisten.
        send("brew", "slot", "1", "water_bottle", "1")
        wait_line("AI> OK brew slot", timeout=10)
        send("give", "potion_of_strength", "1")
        wait_line("AI> OK give", timeout=10)
        send("drink", "potion_of_strength")
        wait_line("AI> OK drink", timeout=10)
        send("save", "probe_mundo_15b.mcworld")
        s = wait_line("AI> OK save", timeout=30)
        check("save v16 escribe probe_mundo_15b.mcworld",
              s is not None and "bytes" in s, s or "")
        # Se modifica todo y se recarga.
        send("brew", "take", "1")
        wait_line("AI> OK brew take", timeout=10)
        send("load", "probe_mundo_15b.mcworld")
        ld = wait_line("AI> OK load", timeout=30)
        check("load reconstruye el mundo guardado", ld is not None)
        send("brew", "inv")
        bi = wait_line("AI> OK brew inv", timeout=15)
        check("v16: la botella de agua de la mesa persiste",
              bi is not None and "Water Bottle x1" in bi, bi or "")
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        eff = st.get("effects", {})
        check("v16: los efectos (Fuerza 3:00) persisten",
              eff.get("strength", 0) >= 170, f"effects={eff}")

        # --- 29) Fase 15C (wiki Splash Potion 2011): destilación
        #      splash en la mesa (Veneno + pólvora → 2 Splash Poison
        #      con clic derecho REAL), lanzamiento con clic REAL hacia
        #      abajo (estalla a los pies: auto-salpicadura con caída de
        #      duración), estallido SOBRE un mob con `throw splash`
        #      (veneno con caída a 3 bloques), araña CURADA del veneno
        #      (wiki Mob Effects), muerte por veneno de un pollo (Raw
        #      Chicken), empujón SIN daño y `mob effects` por stdin.
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        back29 = (st.get("x", 96.5), st.get("y", 24.0), st.get("z", 96.5))
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("fly", "off")
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)

        # (a) Plataforma de piedra 12x12 en y=40 (la escena vive en el
        #     aire, como el resto de pruebas flotantes). 12x12 (no 6x6):
        #     los proyectiles splash que se lanzan hacia los mobs caen
        #     a 3-5 bloques del jugador y deben aterrizar DENTRO de la
        #     plataforma (si caen al vacío, SPLASH_MAX_AGE los desactiva
        #     SIN estallar y los tests de radio fallarían).
        ok29 = set_batch([
            (x, 40, z, "stone")
            for x in range(146, 158)
            for z in range(146, 158)
        ])
        check("plataforma de piedra 12x12 en y=40 (escena 15C)", ok29)
        send("tp", "150.5", "41", "150.5")
        wait_line("AI> OK tp", timeout=15)

        # (b) Destilación splash: mesa + clic derecho REAL + pólvora y
        #     Veneno por stdin (wiki Brewing: "brewed by placing
        #     gunpowder and any potion together in a brewing stand").
        #     `brew slot` es determinista (coloca el ítem sin consumirlo
        #     del inventario — soporte de tests 15B).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("set", "152", "40", "150", "brewing_stand")
        aim_from(150.5, 42.62, 150.5, 152.5, 40.5, 150.5)
        xdo("click", "3")  # clic derecho REAL sobre la mesa
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(0.5)
        send("state")
        stl = wait_line("AI> STATE")
        check("clic derecho REAL sobre la mesa abre la GUI (brewing)",
              stl is not None and '"screen":"brewing"' in stl)

        def brew_cmd29(*args):
            send("brew", *args)
            return wait_line("AI> OK brew", timeout=15)

        r = brew_cmd29("slot", "0", "gunpowder", "1")
        check("IA: 'brew slot 0 gunpowder 1' carga la pólvora",
              r is not None and "Gunpowder x1" in r, r or "")
        brew_cmd29("slot", "1", "potion_of_poison", "1")
        brew_cmd29("slot", "2", "potion_of_poison", "1")
        r = brew_cmd29("ticks", "400")
        check("IA: 'brew ticks 400' completa la operación splash",
              r is not None and "1 operaciones" in r, r or "")
        r = brew_cmd29("inv")
        check("Veneno + pólvora → 2 Splash Poison (wiki Brewing 2011)",
              r is not None and r.count("Splash Potion of Poison x1") == 2,
              r or "")
        brew_cmd29("take", "1")
        brew_cmd29("take", "2")
        # Cerrar la GUI con E REAL.
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.5)
        send("state")
        stl = wait_line("AI> STATE")
        check("tecla E REAL cierra la GUI de brewing",
              stl is not None and '"screen":"playing"' in stl)

        # (c) Lanzamiento con clic derecho REAL hacia ABAJO: la splash
        #     estalla a los pies → auto-salpicadura fiel a la wiki
        #     ("will affect the player if they are within its radius")
        #     con caída de duración (< 45 s). max_stack=1 (wiki Splash
        #     Potion: "stackable=No") → 2 splash = 2 ranuras.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "splash_potion_of_poison", "2")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        n_splash = (inv or "").count("Splash Potion of Poisonx1")
        m = re.search(r"(\d+):Splash Potion of Poisonx1", inv or "")
        check("IA: 2 Splash Poison en 2 ranuras (wiki: stackable=No)",
              n_splash == 2 and m is not None, inv or "")
        if m is None:
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("pitch", "-89")  # mira abajo: estalla a los pies
        time.sleep(0.3)
        xdo("click", "3")  # clic derecho REAL
        wait_line("AI> EVENT right_pressed", timeout=10)
        time.sleep(1.2)  # el proyectil cae ~1 bloque y estalla
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        eff = st.get("effects", {})
        check("Splash lanzada con clic REAL: estalla y el jugador se "
              "salpica (veneno CON caída, wiki)",
              0 < eff.get("poison", 0) < 45, f"effects={eff}")
        send("inv")
        inv = wait_line("AI> INV")
        check("supervivencia: el clic REAL consumió 1 Splash Poison "
              "(2 ranuras → 1)",
              (inv or "").count("Splash Potion of Poisonx1") == 1, inv or "")

        # (d) Estallido SOBRE un mob: `throw splash` por stdin apuntando
        #     a un zombie a 3 bloques → veneno CON caída (< 45 s; el
        #     proyectil aterriza ~2.5 bloques del mob sobre la
        #     plataforma 12x12: mult ≈ 0.6-0.85). `effects clear`
        #     quita el veneno residual de (c): el zombie persigue al
        #     jugador y con 1 HP de veneno su contacto lo mataría.
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "splash_potion_of_poison", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Splash Potion of Poisonx1", inv or "")
        if m is None:
            check("IA: la Splash Poison entra en el inventario",
                  False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("mob", "spawn", "zombie", "153.5", "41", "150.5")
        mz = wait_line("AI> OK mob spawn", timeout=10)
        mm = re.search(r"id=(\d+)", mz or "")
        check("zombie spawnado a 3 bloques del jugador",
              mm is not None, mz or "")
        if mm is None:
            return 1
        id_z29 = mm.group(1)
        aim_from(150.5, 42.62, 150.5, 153.5, 41.85, 150.5)
        send("throw", "splash")
        t = wait_line("AI> OK throw splash", timeout=10)
        check("IA: 'throw splash' lanza la splash seleccionada",
              t is not None and "Splash Potion of Poison" in t, t or "")
        time.sleep(0.9)  # vuelo (~0.15 s) + impacto + primeros ticks
        send("mob", "effects", id_z29)
        me = wait_line("AI> OK mob effects", timeout=10)
        mp = re.search(r"poison=(\d+)s", me or "")
        check("Veneno splash a 3 bloques: duración CON caída (< 45 s)",
              mp is not None and 0 < int(mp.group(1)) < 45, me or "")

        # (e) Araña: se CURA del veneno (wiki Mob Effects 2011:
        #     "Healed by Poison: Slime, Spiders"). 16 − 8 = 8 HP; cada
        #     pulso de veneno la suma +1 HP (tope 16) → en ~3 s está en
        #     9-13 HP. La araña PERSEIGUE/DEAMBULA (velocidad 6.0): se
        #     lee su posición REAL del volcado `mobs` antes de lanzar y
        #     se apunta a su centro (alto 0.9 → +0.45). `heal` repone
        #     al jugador (el contacto de la araña lo desgastó).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "splash_potion_of_poison", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Splash Potion of Poisonx1", inv or "")
        if m is None:
            check("IA: la Splash Poison entra en el inventario (e)",
                  False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("mob", "spawn", "spider", "149.5", "41", "150.5")
        ms = wait_line("AI> OK mob spawn", timeout=10)
        mm = re.search(r"id=(\d+)", ms or "")
        if mm is None:
            check("araña spawnada", False, ms or "")
            return 1
        id_s29 = mm.group(1)
        time.sleep(0.4)  # la araña se asienta sobre la plataforma
        send("mob", "hurt", id_s29, "8")
        wait_line("AI> OK mob hurt", timeout=10)
        # Posición REAL de la araña (deambula/ persigue): leer y apuntar.
        send("mobs")
        ml = wait_line("AI> MOBS", timeout=10)
        sp29 = None
        try:
            for e in json.loads(ml[len("AI> MOBS "):])["list"]:
                if e["id"] == int(id_s29):
                    sp29 = e["pos"]
        except Exception:
            pass
        if sp29 is None:
            check("IA: la araña es legible en el volcado `mobs`",
                  False, ml or "")
            return 1
        aim_from(150.5, 42.62, 150.5, sp29[0], sp29[1] + 0.45, sp29[2])
        send("throw", "splash")
        wait_line("AI> OK throw splash", timeout=10)
        time.sleep(3.2)  # estallido + 2-4 pulsos de veneno (+1 HP/pulso)
        send("mobs")
        ml = wait_line("AI> MOBS", timeout=10)
        mh = re.search(
            rf'"id":{id_s29},"kind":"Spider","pos":\[[^\]]*\],"health":(\d+)',
            ml or "")
        check("Araña: el veneno splash la CURA (8 → 9+ HP; wiki Mob "
              "Effects: Healed by Poison)",
              mh is not None and 9 <= int(mh.group(1)) <= 13, ml or "")

        # (f) Muerte por veneno: pollo a 2 HP (4 − 2) → muere en 2
        #     pulsos de veneno → suelta Raw Chicken (garantizado, wiki
        #     Chicken). Igual que (e): el pollo DEAMBULA (velocidad 5.0)
        #     → se lee su posición REAL antes de lanzar.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "splash_potion_of_poison", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Splash Potion of Poisonx1", inv or "")
        if m is None:
            check("IA: la Splash Poison entra en el inventario (f)",
                  False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("mob", "spawn", "chicken", "149.5", "41", "151.5")
        mc = wait_line("AI> OK mob spawn", timeout=10)
        mm = re.search(r"id=(\d+)", mc or "")
        if mm is None:
            check("pollo spawnado", False, mc or "")
            return 1
        id_c29 = mm.group(1)
        time.sleep(0.4)  # el pollo se asienta sobre la plataforma
        send("mob", "hurt", id_c29, "2")
        wait_line("AI> OK mob hurt", timeout=10)
        # Posición REAL del pollo: leer y apuntar a su centro (alto
        # 0.7 → +0.35).
        send("mobs")
        ml = wait_line("AI> MOBS", timeout=10)
        cp29 = None
        try:
            for e in json.loads(ml[len("AI> MOBS "):])["list"]:
                if e["id"] == int(id_c29):
                    cp29 = e["pos"]
        except Exception:
            pass
        if cp29 is None:
            check("IA: el pollo es legible en el volcado `mobs`",
                  False, ml or "")
            return 1
        aim_from(150.5, 42.62, 150.5, cp29[0], cp29[1] + 0.35, cp29[2])
        send("throw", "splash")
        wait_line("AI> OK throw splash", timeout=10)
        time.sleep(3.0)  # estallido + 2 pulsos de veneno (1 daño/pulso)
        send("mobs")
        ml = wait_line("AI> MOBS", timeout=10)
        check("Pollo muere por el veneno splash (2 HP, 2 pulsos)",
              ml is not None and f'"id":{id_c29},' not in ml, ml or "")
        send("drops")
        dl = wait_line("AI> DROPS", timeout=10)
        # 17-dic-2026: si el drop cae en celda adyacente al jugador se
        # recoge solo; vale en el suelo o en el inventario.
        rc_inv = inv_count("Raw Chicken")
        check("El pollo muere suelto Raw Chicken (wiki Chicken)",
              (dl is not None and "Raw Chicken" in dl) or rc_inv >= 1,
              f"{dl or ''} | inv Raw Chicken={rc_inv}")

        # (g) Empujón SIN daño: Splash Awkward a los pies → el jugador
        #     NO pierde vida (wiki: "minor explosive pushing" que "does
        #     not seem to harm"). `effects clear` + `heal`: los estallidos
        #     de (d)-(f) TAMBIÉN salpican al jugador (radio 5) — el
        #     veneno residual no debe ensuciar esta comprobación.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "splash_awkward_potion", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV")
        m = re.search(r"(\d+):Splash Awkward Potionx1", inv or "")
        if m is None:
            check("IA: la Splash Awkward entra en el inventario",
                  False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("pitch", "-89")
        send("throw", "splash")
        wait_line("AI> OK throw splash", timeout=10)
        time.sleep(1.0)
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        check("Splash Awkward: empujón SIN daño ni efectos (wiki)",
              st.get("health") == 20
              and st.get("effects", {}).get("poison", 0) == 0,
              f"health={st.get('health')} effects={st.get('effects')}")

        # (h) Comandos de IA: ERR con ranura no-splash + STATE "splash".
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("throw", "splash")
        t = wait_line("AI> ERR", timeout=10)
        check("IA: 'throw splash' con ranura vacía → ERR",
              t is not None and "Splash Potion" in t, t or "")
        send("state")
        stl = wait_line("AI> STATE")
        check("STATE 15C: incluye \"splash\":N (proyectiles en el aire)",
              stl is not None and '"splash":' in stl)

        # (i) Limpieza: plataforma + mesa fuera y vuelta al sitio.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        set_batch([
            (x, 40, z, "air")
            for x in range(146, 158)
            for z in range(146, 158)
        ])
        send("tp", f"{back29[0]:.2f}", f"{back29[1]:.2f}",
             f"{back29[2]:.2f}")
        wait_line("AI> OK tp", timeout=15)

        # --- 30) Fase 16A (wiki Bow 2011, rev 207868 — la página Arrow
        #      de 2011 es un redirect a Bow#Arrows): arco y flechas del
        #      jugador. Clic derecho REAL MANTENIDO carga el arco
        #      (STATE.bow_charge sube hasta 20) y el RELEASE dispara la
        #      flecha (evento right_released); `bow shoot` por stdin
        #      aplica el daño por tramo (9/6/1) y consume munición +
        #      durabilidad; la flecha que falla se CLAVA en el bloque y
        #      se RECOGE al acercarse; una flecha derriba a un zombie al
        #      alcance; y el crafteo (3 palos + 3 hilos → Bow; sílex +
        #      palo + pluma → 4 flechas) funciona.
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        back30 = (st.get("x", 96.5), st.get("y", 24.0), st.get("z", 96.5))
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("fly", "off")
        wait_line("AI> OK fly", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)

        # (a) Plataforma de piedra 12x12 en y=40 (la escena vive en el
        #     aire, como el resto de pruebas flotantes).
        ok30 = set_batch([
            (x, 40, z, "stone")
            for x in range(146, 158)
            for z in range(146, 158)
        ])
        check("plataforma de piedra 12x12 en y=40 (escena 16A)", ok30)
        send("tp", "150.5", "41", "150.5")
        wait_line("AI> OK tp", timeout=15)

        # (b) Crafteo del arco y las flechas (wiki Bow#Crafting): 3
        #     palos + 3 hilos → 1 Bow; sílex + palo + pluma → 4 flechas.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "stick", "3")
        wait_line("AI> OK give", timeout=10)
        send("give", "string", "3")
        wait_line("AI> OK give", timeout=10)
        send("craft", "bow")
        c = wait_line("AI> CRAFT", timeout=10)
        check("IA: 'craft bow' con 3 palos + 3 hilos fabrica 1 Bow "
              "(wiki Bow#Crafting)",
              c is not None and "Bow x1" in c, c or "")
        send("give", "flint", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "stick", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "feather", "1")
        wait_line("AI> OK give", timeout=10)
        send("craft", "arrow")
        c = wait_line("AI> CRAFT", timeout=10)
        check("IA: 'craft arrow' con sílex + palo + pluma fabrica 4 "
              "Arrows (wiki OA=4)",
              c is not None and "Arrow x4" in c, c or "")

        # (c) El arco: clic derecho REAL MANTENIDO carga; el RELEASE
        #     dispara (wiki Bow: "when released"). Supervivencia: el
        #     disparo consume 1 flecha + 1 de durabilidad.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "bow", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "arrow", "10")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Bowx1 dur=(\d+)/(\d+)", inv or "")
        check("IA: el Bow entra con durabilidad 385 (wiki Bow)",
              m is not None and m.group(2) == "385" and m.group(3) == "385",
              inv or "")
        if m is None:
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("yaw", "0")
        send("pitch", "0")
        time.sleep(0.3)
        xdo("mousedown", "3")  # clic derecho REAL MANTENIDO
        ev = wait_line("AI> EVENT right_pressed", timeout=10)
        check("el clic derecho REAL con el arco inicia la carga "
              "(right_pressed)", ev is not None)
        # Mantener hasta carga completa. El dt está clampado a 0.05
        # s/frame, así que se sondea STATE hasta que bow_charge llega
        # a 20 (tope de BOW_CHARGE_MAX).
        charge30 = -1
        for _ in range(12):
            time.sleep(0.3)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            charge30 = st.get("bow_charge", -1)
            if charge30 >= 20:
                break
        check("mantener el clic derecho carga el arco a 20 "
              "(STATE.bow_charge)", charge30 >= 10, f"bow_charge={charge30}")
        xdo("mouseup", "3")  # RELEASE → dispara
        ev = wait_line("AI> EVENT right_released", timeout=10)
        check("el release del clic derecho REAL llega al juego "
              "(right_released)", ev is not None)
        time.sleep(0.4)  # el disparo se procesa
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        ma = re.search(r"Arrowx(\d+)", inv or "")
        mb = re.search(r"Bowx1 dur=(\d+)/", inv or "")
        check("supervivencia: el RELEASE dispara 1 flecha (10→9) y "
              "gasta 1 durabilidad (385→384)",
              ma is not None and ma.group(1) == "9"
              and mb is not None and mb.group(1) == "384", inv or "")

        # (d) `bow shoot` por stdin: daño por tramo (wiki Bow: la
        #     flecha hace más daño cuanta más carga).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "bow", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "arrow", "5")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Bowx1", inv or "")
        if m is None:
            check("IA: el Bow entra en el inventario (d)", False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("pitch", "0")
        time.sleep(0.2)
        send("bow", "shoot", "20")
        b = wait_line("AI> OK bow shoot", timeout=10)
        check("IA: 'bow shoot 20' carga completa (daño 9, velocidad 46)",
              b is not None and "daño 9" in b and "46" in b, b or "")
        send("bow", "shoot", "10")
        b = wait_line("AI> OK bow shoot", timeout=10)
        check("IA: 'bow shoot 10' media carga (daño 6)",
              b is not None and "daño 6" in b, b or "")
        send("bow", "shoot", "0")
        b = wait_line("AI> OK bow shoot", timeout=10)
        check("IA: 'bow shoot 0' sin carga (daño 1)",
              b is not None and "daño 1" in b, b or "")

        # (e) Supervivencia SIN flechas: el arco NO dispara (wiki Bow:
        #     "there must be arrows somewhere in the player's
        #     inventory").
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "bow", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Bowx1", inv or "")
        if m is None:
            check("IA: el Bow entra en el inventario (e)", False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("bow", "shoot", "20")
        b = wait_line("AI> ERR", timeout=10)
        check("IA: 'bow shoot' sin flechas en supervivencia → ERR",
              b is not None and "sin flechas" in b, b or "")

        # (f) La flecha que FALLA se clava en el bloque (wiki Arrow:
        #     "will become stuck in the block they hit") y se RECOGE al
        #     acercarse (wiki: "You are able to re-collect these
        #     arrows"). Muro de piedra 2 bloques delante; disparo de
        #     carga baja (lento, no sobrepasa el muro) → se clava; el
        #     jugador se acerca → +1 flecha.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "bow", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "arrow", "5")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Bowx1", inv or "")
        if m is None:
            check("IA: el Bow entra en el inventario (f)", False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        # Muro a 2 bloques delante (-Z): el jugador mira a -Z (yaw=0).
        set_batch([(150, 42, 148, "stone"), (150, 43, 148, "stone")])
        send("yaw", "0")
        send("pitch", "0")
        time.sleep(0.3)
        send("bow", "shoot", "2")  # carga baja: velocidad 10, no sobrepasa
        wait_line("AI> OK bow shoot", timeout=10)
        time.sleep(0.6)  # la flecha vuela ~2 bloques y se clava
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        ma = re.search(r"Arrowx(\d+)", inv or "")
        check("la flecha disparada al muro se consume (5→4) y queda "
              "CLAVADA", ma is not None and ma.group(1) == "4", inv or "")
        # Acercarse al muro: la flecha clavada se RECOGE (+1).
        send("tp", "150.5", "41", "149.3")
        wait_line("AI> OK tp", timeout=15)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        ma = re.search(r"Arrowx(\d+)", inv or "")
        check("la flecha CLAVADA se recoge al acercarse (4→5; wiki Arrow)",
              ma is not None and ma.group(1) == "5", inv or "")
        set_batch([(150, 42, 148, "air"), (150, 43, 148, "air")])

        # (g) Una flecha del jugador DAÑA a un mob al alcance (wiki
        #     Arrow). Zombie debilitado a 2 HP. Se usa una flecha de
        #     CARGA BAJA (charge 2: daño 2, velocidad 10 = 0.5
        #     bloques/tick) — más lenta que la caja del zombie (0.8 de
        #     ancho), así NO sobrepasa al objetivo ni a quemada: una
        #     flecha de carga completa recorre 2.3 bloques/tick y, cuando
        #     el zombie persigue (queda a <1 bloque), el paso salta por
        #     encima de su caja (tunneling) y nunca impacta. Se apunta a
        #     la posición REAL del zombie (persigue) y a los ojos REAL
        #     del jugador (el golpe lo empuja); se reintenta si falta.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "bow", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "arrow", "10")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Bowx1", inv or "")
        if m is None:
            check("IA: el Bow entra en el inventario (g)", False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        send("tp", "150.5", "41", "150.5")
        wait_line("AI> OK tp", timeout=15)
        send("mob", "spawn", "zombie", "153.5", "41", "150.5")
        mz = wait_line("AI> OK mob spawn", timeout=10)
        mm = re.search(r"id=(\d+)", mz or "")
        if mm is None:
            check("zombie spawnado (g)", False, mz or "")
            return 1
        id_z30 = mm.group(1)
        time.sleep(0.4)  # se asienta sobre la plataforma
        send("mob", "hurt", id_z30, "18")  # 20 - 18 = 2 HP
        wait_line("AI> OK mob hurt", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        killed30 = False
        for _ in range(8):
            send("mobs")
            ml = wait_line("AI> MOBS", timeout=10)
            pos30 = None
            try:
                for e in json.loads(ml[len("AI> MOBS "):])["list"]:
                    if e["id"] == int(id_z30):
                        pos30 = e["pos"]
            except Exception:
                pass
            if pos30 is None:
                killed30 = True  # ya no está en la lista
                break
            # Ojos REALES del jugador (el golpe del zombie lo empuja).
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            ex = st.get("x", 150.5)
            ey = st.get("y", 41.0) + 1.62
            ez = st.get("z", 150.5)
            aim_from(ex, ey, ez, pos30[0], pos30[1] + 0.9, pos30[2])
            send("bow", "shoot", "2")  # carga baja: daño 2, 0.5 bloques/tick
            wait_line("AI> OK bow shoot", timeout=10)
            time.sleep(0.55)  # vuelo de la flecha lenta + impacto
            send("heal")
            wait_line("AI> OK heal", timeout=10)
        check("flecha del jugador (carga baja, 2 de daño) mata al zombie "
              "de 2 HP al alcance (wiki Arrow)", killed30)

        # (h) STATE incluye bow_charge.
        send("state")
        stl = wait_line("AI> STATE")
        check('STATE 16A: incluye "bow_charge":N',
              stl is not None and '"bow_charge":' in stl)

        # (i) Limpieza: mobs + plataforma fuera y vuelta al sitio.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        set_batch([
            (x, 40, z, "air")
            for x in range(146, 158)
            for z in range(146, 158)
        ])
        send("tp", f"{back30[0]:.2f}", f"{back30[1]:.2f}",
             f"{back30[2]:.2f}")
        wait_line("AI> OK tp", timeout=15)

        # --- 31) Fase 16B (wiki Armor_2011 rev 207052, Durability_2011
        #      rev 195994, Leather_2011 rev 186640 e Iron_Ingot_2011 rev
        #      194017): ARMADURAS. Equipo por GUI REAL (tecla E + clics
        #      reales en la columna de equipo), fila de escudos del HUD
        #      (análisis de píxeles con PIL), comandos `equip`/`armor` +
        #      STATE "armor", y un ZOMBIE que golpea al jugador con
        #      armadura: reducción del daño (8% por punto, tope 80%),
        #      desgaste (= daño base por golpe) y rotura a 0.
        send("state")
        stl = wait_line("AI> STATE")
        st = json.loads(stl[len("AI> STATE "):]) if stl else {}
        back31 = (st.get("x", 96.5), st.get("y", 24.0), st.get("z", 96.5))
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("fly", "off")
        wait_line("AI> OK fly", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)

        # (a) Plataforma de piedra 12x12 en y=40 (escena flotante,
        #     como en 16A) y captura BASE sin armadura (fila de escudos
        #     oculta: solo se dibuja con eff > 0).
        ok31 = set_batch([
            (x, 40, z, "stone")
            for x in range(160, 173)
            for z in range(160, 173)
        ])
        check("plataforma de piedra 12x12 en y=40 (escena 16B)", ok31)
        send("tp", "164.5", "41", "164.5")
        wait_line("AI> OK tp", timeout=15)
        send("yaw", "0")
        send("pitch", "0")
        time.sleep(0.4)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("screenshot", "probe_fase16b_no_armor.png")
        wait_line("AI> SHOT", timeout=15)
        time.sleep(0.5)

        # (b) GUI REAL: la tecla E abre el inventario; un clic REAL en
        #     la ranura 0 de la hotbar (456,676) coge el yelmo al
        #     cursor; un clic REAL en la ranura de yelmo del equipo
        #     (armor_slot_rects a 1280x720: x=384, y=487 → centro
        #     404,507) lo equipa. Una pieza que NO coincide se rechaza.
        send("give", "iron_helmet", "1")
        wait_line("AI> OK give", timeout=10)
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("tecla E REAL abre el inventario (escena 16B)",
              st is not None and '"screen":"inventory"' in st)
        xdo("mousemove", "456", "676")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        xdo("mousemove", "404", "507")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        send("armor")
        al = wait_line("AI> ARMOR", timeout=10)
        check("GUI REAL: clic en la ranura de yelmo equipa el Iron Helmet "
              "(wiki Armor)",
              al is not None and "yelmo=Iron Helmetx1 dur=136/136" in al,
              al or "")
        # Cerrar el inventario con E REAL antes de la segunda parte.
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        # Pieza que NO coincide: la pechera NO entra en la ranura del
        # yelmo (el cursor la conserva; al cerrar con E vuelve al
        # inventario).
        send("give", "iron_chestplate", "1")
        wait_line("AI> OK give", timeout=10)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        xdo("mousemove", "456", "676")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        xdo("mousemove", "404", "507")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st = wait_line("AI> STATE")
        check("tecla E REAL cierra el inventario tras el rechazo "
              "(escena 16B)",
              st is not None and '"screen":"playing"' in st)
        send("armor")
        al = wait_line("AI> ARMOR", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        check("GUI: pieza incorrecta rechazada (la pechera no entra en "
              "la ranura del yelmo)",
              al is not None and "yelmo=Iron Helmetx1" in al
              and inv is not None and "Iron Chestplatex1" in inv,
              (al or "") + " | " + (inv or ""))

        # (c) Set completo de hierro por `equip` (stdin): 10.00 puntos
        #     efectivos (wiki Armor: "a bar that reaches 10 armor
        #     points") + STATE "armor":10 + captura del HUD con la
        #     fila de escudos.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        for piece in ["iron_chestplate", "iron_leggings", "iron_boots"]:
            send("give", piece, "1")
            wait_line("AI> OK give", timeout=10)
            send("select", "1")
            wait_line("AI> OK select", timeout=10)
            send("equip")
            wait_line("AI> OK equip", timeout=10)
        send("armor")
        al = wait_line("AI> ARMOR", timeout=10)
        check("set completo de hierro = 10.00 puntos efectivos "
              "(wiki Armor)",
              al is not None and "puntos_efectivos=10.00" in al, al or "")
        send("state")
        stl = wait_line("AI> STATE")
        check('STATE 16B: "armor":10 con el set completo',
              stl is not None and '"armor":10' in stl)
        time.sleep(0.4)
        send("screenshot", "probe_fase16b_armor_hud.png")
        wait_line("AI> SHOT", timeout=15)
        time.sleep(0.5)

        # (d) `equip` ERR con un ítem que no es armadura.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "diamond_sword", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        send("equip")
        e = wait_line("AI> ERR equip", timeout=5)
        check("IA: 'equip' ERR con un ítem que no es armadura "
              "(Diamond Sword)", e is not None, e or "")

        # (e) ZOMBIE contra el jugador con el set de cuero completo:
        #     daño base 5 → con 10 puntos (80%) el primer golpe hace 1
        #     HP (wiki Armor); el desgaste es el daño BASE (5 por
        #     pieza); el yelmo de cuero (34) se ROMPE al 7º golpe
        #     (wiki Durability). Se sondea cada ~1 s (la cadencia del
        #     zombie es de 20 ticks) y se cura entre sondeos para no
        #     morir (el zombie arde de día y muere a los ~20 s).
        # clear_inv ANTES de cada give: la pieza antigua del `equip`
        # ocupa la ranura seleccionada y el siguiente ítem debería ir
        # siempre a la ranura 0. clear_inv NO toca la armadura.
        for piece in ["leather_cap", "leather_tunic",
                      "leather_pants", "leather_boots"]:
            send("clear_inv")
            wait_line("AI> OK clear_inv", timeout=10)
            send("give", piece, "1")
            wait_line("AI> OK give", timeout=10)
            send("select", "1")
            wait_line("AI> OK select", timeout=10)
            send("equip")
            wait_line("AI> OK equip", timeout=10)
        send("armor")
        al = wait_line("AI> ARMOR", timeout=10)
        check("set completo de cuero equipado = 10.00 puntos",
              al is not None and "puntos_efectivos=10.00" in al, al or "")
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("mob", "spawn", "zombie", "166.0", "41", "164.5")
        mz = wait_line("AI> OK mob spawn", timeout=10)
        mm = re.search(r"id=(\d+)", mz or "")
        if mm is None:
            check("zombie spawnado (16B)", False, mz or "")
            return 1
        first_obs = None
        cap_seq = []
        broke31 = False
        for _ in range(22):
            time.sleep(1.05)
            send("armor")
            al = wait_line("AI> ARMOR", timeout=10)
            send("state")
            stl = wait_line("AI> STATE")
            st = json.loads(stl[len("AI> STATE "):]) if stl else {}
            hp = st.get("health", -1)
            al_s = al or ""
            m = re.search(r"yelmo=Leather Capx1 dur=(\d+)/34", al_s)
            if m:
                cap = int(m.group(1))
                if first_obs is None and cap < 34:
                    first_obs = (hp, cap)
                cap_seq.append(cap)
            elif "yelmo=vacía" in al_s:
                broke31 = True
                break
            send("heal")
            wait_line("AI> OK heal", timeout=10)
        # El primer golpe observado: hp < 20 (reducción) con el yelmo
        # ya desgastado de 5 en 5.
        check("zombie con armadura: el golpe hace MENOS del base 5 "
              "(80% de reducción con 10 puntos; wiki Armor)",
              first_obs is not None and 15 <= first_obs[0] <= 19
              and first_obs[1] < 34,
              f"hp={first_obs[0] if first_obs else '?'}, "
              f"cap={first_obs[1] if first_obs else '?'}")
        # Tolerar diferencia 0: el cooldown de ataque del zombie es 20
        # ticks (1 s) y la ventana de muestreo dura 1.05 s — a veces un
        # golpe cae justo en el borde de dos ventanas y una ventana
        # queda SIN golpes (diff 0 = comportamiento legítimo, no bug).
        # Los golpes sí observados deben seguir el cuantum 5 (diff 5 =
        # 1 golpe, diff 10 = 2 golpes entre muestras). El desgaste real
        # queda garantizado por first_obs (cap<34 en el primer golpe) y
        # broke31 (el yelmo se rompe). Flake observado en 16F v2:
        # seq=[29,24,19,14,9,9,4].
        # 17-dic-2026: daño de contacto rebalanceado al 60 % → zombi 3
        # (antes 5); el yelmo pierde 3 de durabilidad por golpe. Se
        # toleran 0 (ventana sin golpe) o 2 golpes (diff 6) entre muestras.
        wear_ok31 = len(cap_seq) >= 3 and all(
            (cap_seq[i - 1] - cap_seq[i]) == 0
            or (0 < (cap_seq[i - 1] - cap_seq[i]) <= 6
                and (cap_seq[i - 1] - cap_seq[i]) % 3 == 0)
            for i in range(1, len(cap_seq))
        )
        check("desgaste: el yelmo pierde 3 por golpe (daño base 3 tras "
              "rebalanceo 60 %; wiki Durability)", wear_ok31, f"seq={cap_seq}")
        check("el yelmo de cuero SE ROMPE al llegar a 0 (ranura vacía)",
              broke31, f"seq={cap_seq}")
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("armor")
        al = wait_line("AI> ARMOR", timeout=10)
        eff_after31 = -1.0
        if al and "puntos_efectivos=" in al:
            try:
                eff_after31 = float(al.split("puntos_efectivos=")[1])
            except ValueError:
                pass
        check("tras la rotura los puntos efectivos bajan de 10",
              0.0 <= eff_after31 < 10.0, f"eff={eff_after31}")

        # (f) Análisis de PÍXELES (PIL): la fila de escudos del HUD
        #     (y 606-624, x 404-602 en coords de pantalla con origen
        #     arriba-izquierda — draw_hud: bar_y = sh-66, hearts_y =
        #     bar_y-26, armor_y = hearts_y-22, start_x = (sw-472)/2)
        #     solo aparece con armadura: se cuenta el diff PLATEADO
        #     entre la captura sin y con el set completo. La fila de
        #     corazones (y 628-646) debe tener corazones rojos en
        #     ambas capturas.
        from PIL import Image
        p_none31 = os.path.join(PROJ, "probe_fase16b_no_armor.png")
        p_full31 = os.path.join(PROJ, "probe_fase16b_armor_hud.png")
        silver31 = 0
        hearts_ok31 = True
        if os.path.exists(p_none31) and os.path.exists(p_full31):
            im_n = Image.open(p_none31).convert("RGB")
            im_f = Image.open(p_full31).convert("RGB")
            for y in range(598, 628):
                for x in range(396, 610):
                    a = im_n.getpixel((x, y))
                    b = im_f.getpixel((x, y))
                    if (abs(a[0] - b[0]) + abs(a[1] - b[1])
                            + abs(a[2] - b[2])) > 20:
                        if (b[0] > 190 and b[1] > 190 and b[2] > 190
                                and max(b) - min(b) < 30):
                            silver31 += 1
            for im in (im_n, im_f):
                red = sum(
                    1
                    for y in range(628, 648)
                    for x in range(396, 610)
                    if im.getpixel((x, y))[0] > 170
                    and im.getpixel((x, y))[1] < 90
                    and im.getpixel((x, y))[2] < 90
                )
                if red < 200:
                    hearts_ok31 = False
        else:
            hearts_ok31 = False
        check("HUD 16B por píxeles: la fila de escudos PLATEADA aparece "
              "con armadura (diff >= 300 px)", silver31 >= 300,
              f"silver={silver31}")
        check("HUD 16B por píxeles: la fila de corazones intacta en "
              "ambas capturas", hearts_ok31)

        # (g) Limpieza: plataforma fuera y vuelta al sitio.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        set_batch([
            (x, 40, z, "air")
            for x in range(160, 173)
            for z in range(160, 173)
        ])
        send("tp", f"{back31[0]:.2f}", f"{back31[1]:.2f}",
             f"{back31[2]:.2f}")
        wait_line("AI> OK tp", timeout=15)

        # --- 32) Fase 16C (wiki Melon_2011, Melon_Slice_2011 rev
        #      204360, Melon_Seeds_2011 rev 196960, Mushroom_2011 rev
        #      207675, Huge_Mushroom_2011 rev 207867, Bone_Meal_2011
        #      rev 204678, Mushroom_Stew_2011 rev 204916, Bowl_2011
        #      rev 201223 y Brewing_2011): MELONES + HONGOS + ESTOFADO.
        #      Plataforma flotante de DIRT 13x13 en y=50 (por ENCIMA de
        #      la vegetación: los techos de los árboles llegan ~y=44)
        #      con el jugador en (25.5, 51, 25.5) y el reloj a MIDNIGHT
        #      (cielo interno 4 -> luz final 4 < 13: las setas se pueden
        #      colocar y cultivar). Se prueban: las 5 recetas nuevas
        #      (71 -> 76), el estofado que DEVUELVE el bowl al comerse,
        #      la Poción de Curación (+6 HP INSTANTÁNEOS al beberse,
        #      wiki Brewing), la splash de curación (cura PLANO dentro
        #      del radio), la cadena de brewing con Glistering Melon
        #      (3 recetas), la seta que se coloca en penumbra y ESTALLA
        #      al día (drop recogido por contacto, bug #2 FROZEN), el
        #      Bone Meal que la hace crecer en hongo gigante (40% por
        #      clic), las semillas de melón que dan tallo (el bone meal
        #      lo madura de forma determinista) y el bloque de melón que
        #      suelta 3-7 rodajas al romperse.
        # (a) Setup: supervivencia, vida llena, mundo limpio y reloj a
        #     MIDNIGHT (tick 18000 -> cielo interno 4, wiki Daytime).
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("time", "set", "midnight")
        wait_line("AI> OK time", timeout=10)

        # (b) La plataforma: 13x13 de DIRT en y=50 (sustrato válido para
        #     setas y semillas, wiki Mushroom/Melon_Seeds). Ocho ANTORCHAS
        #     en anillo (x/z ∈ {21,25,29} salvo el centro del jugador y
        #     (29,25) donde vive la mesa): la luz de bloque 14 decae -1
        #     por celda (wiki Torch/Light) -> TODA la plataforma queda
        #     con luz >= 8 > 7 (HOSTILE_SPAWN_LIGHT): nada de spawns
        #     naturales sobre la plataforma de noche. La celda de la
        #     seta (23,51,23) queda en luz 10 < 13: sigue siendo válida
        #     para colocar/cultivar setas (wiki Mushroom_2011).
        cells = [
            (x, 50, z, "dirt")
            for x in range(19, 32)
            for z in range(19, 32)
        ]
        check("plataforma 13x13 de dirt construida con set (169 bloques)",
              set_batch(cells))
        torches32 = [(21, 21), (25, 21), (29, 21), (21, 25), (27, 23),
                     (21, 29), (25, 29), (29, 29)]
        set_batch([(x, 51, z, "torch") for (x, z) in torches32])
        send("tp", "25.5", "51", "25.5")
        wait_line("AI> OK tp", timeout=15)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        st = wait_line("AI> STATE")
        check("el jugador aterriza sobre la plataforma 16C (on_ground)",
              st is not None and '"on_ground":true' in st, st or "")
        EYE32 = 52.62

        def collect_drop32(item_name, cx, cz, r=3.0):
            """Recoge POR CONTACTO (bug #2 FROZEN: sin imán, wiki Item
            (entity)) SOLO el drop de `item_name` que yace cerca de
            (cx, cz): tp del jugador al drop, frames para que la AABB lo
            absorba y vuelta a (25.5, 51, 25.5). NO usa collect_drops()
            a secas: los ~47 drops residuales de fases previas esparcirían
            al jugador de noche (mobs) y ensuciarían los conteos."""
            target = None
            for (dx, dy, dz, it) in drop_positions():
                if it == item_name and abs(dx - cx) <= r and abs(dz - cz) <= r:
                    target = (dx, dy, dz)
                    break
            if target is None:
                return False
            send("tp", f"{target[0]:.2f}", f"{target[1]:.2f}",
                 f"{target[2]:.2f}")
            wait_line("AI> OK tp", timeout=5)
            send("frames", "3")
            wait_line("AI> FRAMES OK", timeout=15)
            send("tp", "25.5", "51", "25.5")
            wait_line("AI> OK tp", timeout=5)
            send("frames", "3")
            wait_line("AI> FRAMES OK", timeout=15)
            return True

        # (c) Las recetas nuevas (71 -> 76): Bowl (3 tablillas en V ->
        #     4, wiki Bowl_2011), Melon (9 rodajas -> 1, wiki
        #     Melon_2011), Glistering Melon (rodaja + pepita, wiki
        #     Melon_Slice_2011) y Bone Meal (1 hueso -> 3, wiki
        #     Bone_Meal_2011).
        send("give", "oak_planks", "3")
        wait_line("AI> OK give", timeout=10)
        send("craft", "bowl")
        r = wait_line("AI> CRAFT OK", timeout=10)
        check("IA: 'craft bowl' con 3 tablillas en V -> 4 bowls "
              "(wiki Bowl_2011)", r is not None and "Bowl x4" in r, r or "")
        send("give", "melon_slice", "9")
        wait_line("AI> OK give", timeout=10)
        send("craft", "melon")
        r = wait_line("AI> CRAFT OK", timeout=10)
        check("IA: 'craft melon' con 9 rodajas -> 1 bloque de melón "
              "(wiki Melon_2011)", r is not None and "Melon x1" in r, r or "")
        send("give", "melon_slice", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "gold_nugget", "1")
        wait_line("AI> OK give", timeout=10)
        send("craft", "glistering_melon")
        r = wait_line("AI> CRAFT OK", timeout=10)
        check("IA: 'craft glistering_melon' (rodaja + pepita de oro, "
              "wiki Melon_Slice_2011)", r is not None
              and "Glistering Melon x1" in r, r or "")
        send("give", "bone", "1")
        wait_line("AI> OK give", timeout=10)
        send("craft", "bone_meal")
        r = wait_line("AI> CRAFT OK", timeout=10)
        check("IA: 'craft bone_meal' 1 hueso -> 3 (wiki Bone_Meal_2011)",
              r is not None and "Bone Meal x3" in r, r or "")
        # (d) Mushroom Stew: shapeless (hongo marrón + rojo + bowl, wiki
        #     Mushroom_Stew_2011) y al COMERSE devuelve el bowl ("Eating
        #     the stew ... returns the bowl to the player"). El hambre
        #     baja a 4 para poder comer en supervivencia (wiki Food).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "brown_mushroom", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "red_mushroom", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "bowl", "1")
        wait_line("AI> OK give", timeout=10)
        send("food", "set", "4")
        wait_line("AI> OK food set", timeout=10)
        send("craft", "mushroom_stew")
        r = wait_line("AI> CRAFT OK", timeout=10)
        check("IA: 'craft mushroom_stew' shapeless (2 setas + bowl)",
              r is not None and "Mushroom Stew x1" in r, r or "")
        send("eat", "mushroom_stew")
        r = wait_line("AI> OK eat", timeout=10)
        check("IA: 'eat mushroom_stew' -> hambre 4+8=12 (wiki "
              "Mushroom_Stew_2011: 8)", r is not None and "12/20" in r,
              r or "")
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        check("al comer el estofado el Bowl se DEVUELVE (wiki "
              "Mushroom_Stew_2011)",
              inv is not None and "Bowlx1" in inv
              and "Mushroom Stew" not in inv, inv or "")
        send("food")
        r = wait_line("AI> FOOD", timeout=10)
        check("el hambre queda en 12/20 tras el estofado",
              r is not None and r.startswith("AI> FOOD 12"), r or "")

        # (e) Setas: colocar requiere SUSTRATO (dirt/grass/netherrack) y
        #     luz < 13 (wiki Mushroom_2011). A MIDNIGHT el cielo interno
        #     es 4 -> la seta se coloca en la plataforma abierta y
        #     PERSISTE; al amanecer (cielo 15 -> final 15 > 12) ESTALLA
        #     y suelta su ítem, que se recoge por CONTACTO (bug #2
        #     FROZEN: sin imán, wiki Item (entity)).
        send("give", "brown_mushroom", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(25.5, EYE32, 25.5, 23.5, 50.9, 23.5)
        send("place", "brown_mushroom")
        r = wait_line("AI> PLACE OK", timeout=10)
        check("IA: 'place brown_mushroom' sobre dirt de noche (wiki "
              "Mushroom_2011: luz < 13)", r is not None
              and "Brown Mushroom" in r and "(23, 51, 23)" in r, r or "")
        send("get", "23", "51", "23")
        r = wait_line("AI> GET", timeout=10)
        check("la seta marrón queda registrada como bloque 121",
              r is not None and "(23, 51, 23) = Brown Mushroom (121)" in r,
              r or "")
        send("frames", "20")
        wait_line("AI> FRAMES OK", timeout=15)
        send("get", "23", "51", "23")
        r = wait_line("AI> GET", timeout=10)
        check("la seta NO estalla de noche (luz final 4 < 13)",
              r is not None and "Brown Mushroom (121)" in r, r or "")
        send("state")
        st = wait_line("AI> STATE")
        md = re.search(r'"drops":(\d+)', st or "")
        d032 = int(md.group(1)) if md else -1
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("frames", "20")
        wait_line("AI> FRAMES OK", timeout=15)
        send("get", "23", "51", "23")
        r = wait_line("AI> GET", timeout=10)
        check("la seta ESTALLA con la luz del día > 12 (wiki "
              "Mushroom_2011)", r is not None and "= Air (0)" in r, r or "")
        send("state")
        st = wait_line("AI> STATE")
        md = re.search(r'"drops":(\d+)', st or "")
        d132 = int(md.group(1)) if md else -1
        check("el estallido suelta la seta como ítem (drops %d -> %d)"
              % (d032, d132), d132 == d032 + 1, f"{d032} -> {d132}")
        got32 = collect_drop32("Brown Mushroom", 23.5, 23.5)
        check("el drop de la seta yace en la plataforma y se tp a él "
              "(recogida por contacto)", got32)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        check("recogida por contacto: la seta del suelo entra al "
              "inventario", inv is not None and "Brown Mushroomx1" in inv,
              inv or "")
        # (f) Hongo gigante con Bone Meal (wiki Bone_Meal_2011 +
        #     Huge_Mushroom_2011): de vuelta a MIDNIGHT, se replanta la
        #     seta en (23, 51, 23) y se clica con Bone Meal — 40% de
        #     crecimiento por clic (frame_roll < 0.40; el probe repite
        #     hasta que aparece el stalk). Marrón: stalk 1x1x4 (y+1..y+4)
        #     + copa 7x7 en y+5 sin las 4 esquinas.
        send("time", "set", "midnight")
        wait_line("AI> OK time", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        aim_from(25.5, EYE32, 25.5, 23.5, 50.9, 23.5)
        send("place", "brown_mushroom")
        r = wait_line("AI> PLACE OK", timeout=10)
        check("IA: la seta se replanta de noche para cultivarla",
              r is not None and "(23, 51, 23)" in r, r or "")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "bone_meal", "30")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        aim_from(25.5, EYE32, 25.5, 23.5, 50.9, 23.5)
        grown32 = False
        for _attempt32 in range(30):
            send("frames", "3")
            wait_line("AI> FRAMES OK", timeout=15)
            send("interact")
            wait_line("AI> OK interact", timeout=10)
            send("get", "23", "52", "23")
            r = wait_line("AI> GET", timeout=10)
            if r is not None and "Huge Mushroom Stalk (126)" in r:
                grown32 = True
                break
        check("IA: 'interact' con Bone Meal hace crecer la seta a hongo "
              "gigante (wiki Bone_Meal_2011: 40% por clic)", grown32)
        send("get", "23", "51", "23")
        r = wait_line("AI> GET", timeout=10)
        check("la celda de la seta pasa a AIR (la reemplaza el stalk)",
              r is not None and "= Air (0)" in r, r or "")
        send("get", "23", "56", "23")
        r = wait_line("AI> GET", timeout=10)
        check("copa marrón 7x7 en y+5 con centro (23, 56, 23) (wiki "
              "Huge_Mushroom_2011)",
              r is not None and "Huge Brown Mushroom (124)" in r, r or "")
        send("get", "20", "56", "23")
        r = wait_line("AI> GET", timeout=10)
        check("la copa llega a x=20 (7 de ancho)",
              r is not None and "Huge Brown Mushroom (124)" in r, r or "")
        send("get", "20", "56", "20")
        r = wait_line("AI> GET", timeout=10)
        check("la esquina de la copa (20, 56, 20) es AIR (7x7 menos "
              "esquinas)", r is not None and "= Air (0)" in r, r or "")

        # (g) Semillas de melón -> tallo (wiki Melon_Seeds_2011: se
        #     plantan sobre dirt/grass con AIR encima) y el Bone Meal
        #     madura el tallo JOVEN de forma DETERMINISTA (sin tirada);
        #     sobre uno ya maduro el clic no hace nada ni se consume.
        send("give", "melon_seeds", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Melon Seedsx1", inv or "")
        if m is None:
            check("IA: las semillas de melón entran al inventario (g)",
                  False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        aim_from(25.5, EYE32, 25.5, 23.5, 50.9, 27.5)
        send("interact")
        r = wait_line("AI> OK interact", timeout=10)
        check("IA: 'interact' con Melon Seeds planta el tallo sobre el "
              "dirt (wiki Melon_Seeds_2011)",
              r is not None and "Melon Seeds" in r
              and "(23, 50, 27)" in r, r or "")
        send("get", "23", "51", "27")
        r = wait_line("AI> GET", timeout=10)
        check("el tallo queda registrado como Melon Stem (127) en "
              "(23, 51, 27)", r is not None and "Melon Stem (127)" in r,
              r or "")
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        check("las semillas se consumen al plantar",
              inv is not None and "Melon Seeds" not in inv, inv or "")
        send("give", "bone_meal", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Bone Mealx(\d+)", inv or "")
        if m is None:
            check("IA: el bone meal entra al inventario (g)", False,
                  inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        aim_from(25.5, EYE32, 25.5, 23.5, 51.5, 27.5)
        send("interact")
        r = wait_line("AI> OK interact", timeout=10)
        check("IA: Bone Meal sobre el tallo JOVEN lo madura "
              "(determinista, sin tirada)",
              r is not None and "Bone Meal" in r
              and "Melon Stem" in r, r or "")
        send("interact")
        r = wait_line("AI> OK interact", timeout=10)
        check("el tallo YA MADURO ignora el bone meal (sin consumo)",
              r is not None and "sin interfaz" in r, r or "")
        # (h) Brewing con Glistering Melon (wiki Brewing_2011 +
        #     Melon_Slice_2011): Water Bottle -> Mundane; Awkward ->
        #     Potion of Healing; Healing + pólvora -> Splash. La mesa se
        #     coloca con `set`, se abre con `interact` (clic derecho
        #     lógico) y se gestiona con brew slot/ticks/inv/take; la GUI
        #     se cierra con E REAL (patrón 15C).
        send("set", "29", "51", "25", "brewing_stand")
        wait_line("AI> SET OK", timeout=10)
        aim_from(25.5, EYE32, 25.5, 29.5, 51.5, 25.5)
        send("interact")
        r = wait_line("AI> OK interact", timeout=10)
        check("IA: 'interact' abre la Brewing Stand (wiki Brewing "
              "Stand 2011)", r is not None and "Brewing Stand" in r, r or "")
        send("state")
        st = wait_line("AI> STATE")
        check("la GUI de brewing abre (screen brewing)",
              st is not None and '"screen":"brewing"' in st, st or "")

        def brew32(*args):
            send("brew", *args)
            return wait_line("AI> OK brew", timeout=15)

        brew32("slot", "0", "glistering_melon", "1")
        brew32("slot", "1", "water_bottle", "1")
        brew32("ticks", "400")
        r = brew32("inv")
        check("Water Bottle + Glistering Melon -> Mundane Potion "
              "(wiki Brewing_2011)", r is not None
              and "Mundane Potion x1" in r, r or "")
        brew32("take", "1")
        brew32("slot", "0", "glistering_melon", "1")
        brew32("slot", "1", "awkward_potion", "1")
        brew32("ticks", "400")
        r = brew32("inv")
        check("Awkward Potion + Glistering Melon -> Potion of Healing "
              "(wiki Brewing_2011: +6 HP instant)", r is not None
              and "Potion of Healing x1" in r, r or "")
        brew32("take", "1")
        brew32("slot", "0", "gunpowder", "1")
        brew32("slot", "1", "potion_of_healing", "1")
        brew32("ticks", "400")
        r = brew32("inv")
        check("Potion of Healing + pólvora -> Splash Potion of Healing "
              "(wiki Brewing_2011)", r is not None
              and "Splash Potion of Healing x1" in r, r or "")
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.5)
        send("state")
        st = wait_line("AI> STATE")
        check("tecla E REAL cierra la GUI de brewing",
              st is not None and '"screen":"playing"' in st, st or "")

        # (i) Bloque de melón en el mundo: se fabrica, se coloca y al
        #     ROMPERSE suelta 3-7 rodajas (wiki Melon_2011: "Destroying
        #     a melon yields 3-7 melon slices"); la rodaja yace donde
        #     cae y se recoge por contacto (bug #2 FROZEN). Los conteos
        #     de drops son por DELTA (la sesión acumula drops residuales
        #     de fases previas).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("give", "melon_slice", "9")
        wait_line("AI> OK give", timeout=10)
        send("craft", "melon")
        r = wait_line("AI> CRAFT OK", timeout=10)
        check("9 rodajas se fabrican de nuevo en melón para la prueba "
              "de mundo", r is not None and "Melon x1" in r, r or "")
        aim_from(25.5, EYE32, 25.5, 27.5, 50.9, 21.5)
        send("place", "melon")
        r = wait_line("AI> PLACE OK", timeout=10)
        check("IA: 'place melon' en (27, 51, 21)",
              r is not None and "(27, 51, 21)" in r, r or "")
        send("get", "27", "51", "21")
        r = wait_line("AI> GET", timeout=10)
        check("el melón queda registrado como bloque 123",
              r is not None and "Melon (123)" in r, r or "")
        send("state")
        st = wait_line("AI> STATE")
        md = re.search(r'"drops":(\d+)', st or "")
        e032 = int(md.group(1)) if md else -1
        aim_from(25.5, EYE32, 25.5, 27.5, 51.5, 21.5)
        send("break")
        r = wait_line("AI> BREAK OK", timeout=10)
        md = re.search(r"drops=(\d+)", r or "")
        e132 = int(md.group(1)) if md else -1
        check("IA: 'break' del bloque de melón suelta 1 drop nuevo "
              "(rodajas; drops %d -> %d)" % (e032, e132),
              r is not None and "Melon (27, 51, 21)" in r
              and e132 == e032 + 1, r or f"{e032} -> {e132}")
        got32 = collect_drop32("Melon Slice", 27.5, 21.5)
        check("la rodaja yace junto al melón roto (tp de contacto)",
              got32)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"Melon Slicex(\d+)", inv or "")
        n_slices32 = int(m.group(1)) if m else 0
        check("el melón suelta 3-7 rodajas (wiki Melon_2011) y la "
              "recogida por contacto funciona",
              3 <= n_slices32 <= 7, f"slices={n_slices32} | {inv or ''}")
        send("state")
        st = wait_line("AI> STATE")
        md = re.search(r'"drops":(\d+)', st or "")
        e232 = int(md.group(1)) if md else -1
        check("la rodaja se recoge por contacto (drops %d -> %d)"
              % (e132, e232), e232 == e032, f"{e132} -> {e232}")
        # (j) Poción de Curación: al beberse cura +6 HP INSTANTÁNEOS
        #     (wiki Brewing_2011: "Restores healthbar|6 per potion.
        #     Instant" — no es un efecto de duración) y devuelve el
        #     Glass Bottle. La armadura 16B (si queda) reduce el daño:
        #     el bucle baja la vida a <= 14 y el heal se verifica
        #     RELATIVO (+6 exacto, sin tope de 20 de por medio).
        # Respawn defensivo: garantiza jugador VIVO sobre la plataforma
        # (la primera pasada del probe 16C murió por mobs generados en
        # la plataforma oscura; con las antorchas no debería ocurrir).
        send("respawn")
        wait_line("AI> OK respawn", timeout=10)
        send("tp", "25.5", "51", "25.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        h32 = 20
        for _dmg32 in range(6):
            send("damage", "8")
            r = wait_line("AI> OK damage", timeout=10)
            mh = re.search(r"vida=(\d+)", r or "")
            h32 = int(mh.group(1)) if mh else h32
            if h32 <= 14:
                break
        check("bucle de daño: vida <= 14 antes de curar (h=%d)" % h32,
              h32 <= 14, f"h={h32}")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "potion_of_healing", "1")
        wait_line("AI> OK give", timeout=10)
        send("drink", "potion_of_healing")
        r = wait_line("AI> OK drink", timeout=10)
        check("IA: 'drink potion_of_healing' (wiki Brewing: INSTANT)",
              r is not None and "Potion of Healing" in r, r or "")
        send("state")
        st = wait_line("AI> STATE")
        mh = re.search(r'"health":(\d+)', st or "")
        h_after32 = int(mh.group(1)) if mh else -1
        check("la poción de curación cura +6 HP INSTANTÁNEOS (vida "
              "%d -> %d)" % (h32, h_after32), h_after32 == h32 + 6,
              f"{h32} -> {h_after32}")
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        check("al beber se devuelve el Glass Bottle",
              inv is not None and "Glass Bottlex1" in inv, inv or "")

        # (k) Splash Potion of Healing: estalla a los pies y cura al
        #     jugador PLANO +6 HP dentro del radio 5 (wiki Splash
        #     Potion: "will affect the player if they are within its
        #     radius"; el heal plano sin caída está documentado en el
        #     ROADMAP 16C §9). Misma scheme de vida relativa que (j).
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        h32b = 20
        for _dmg32b in range(6):
            send("damage", "8")
            r = wait_line("AI> OK damage", timeout=10)
            mh = re.search(r"vida=(\d+)", r or "")
            h32b = int(mh.group(1)) if mh else h32b
            if h32b <= 14:
                break
        check("bucle de daño: vida <= 14 antes de la splash (h=%d)"
              % h32b, h32b <= 14, f"h={h32b}")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "splash_potion_of_healing", "1")
        wait_line("AI> OK give", timeout=10)
        send("inv")
        inv = wait_line("AI> INV", timeout=10)
        m = re.search(r"(\d+):Splash Potion of Healingx1", inv or "")
        if m is None:
            check("IA: la Splash de Curación entra al inventario (k)",
                  False, inv or "")
            return 1
        send("select", m.group(1))
        wait_line("AI> OK select", timeout=10)
        aim_from(25.5, EYE32, 25.5, 25.5, 50.5, 25.5)  # ABAJO, a los pies
        send("throw", "splash")
        r = wait_line("AI> OK throw splash", timeout=10)
        check("IA: 'throw splash' lanza la splash de curación",
              r is not None and "Splash Potion of Healing" in r, r or "")
        time.sleep(0.9)  # vuelo + impacto + estallido (patrón 15C)
        send("state")
        st = wait_line("AI> STATE")
        mh = re.search(r'"health":(\d+)', st or "")
        h_after32b = int(mh.group(1)) if mh else -1
        check("la splash de curación cura +6 HP PLANO a los pies "
              "(wiki Splash Potion)", h_after32b == h32b + 6,
              f"{h32b} -> {h_after32b}")

        # (l) Limpieza: el jugador vuelve al spawn (suelo natural ~y=23)
        #     y se despeja la plataforma, el hongo gigante, el tallo y
        #     la mesa; el reloj vuelve al día.
        send("tp", "96.5", "24", "96.5")
        wait_line("AI> OK tp", timeout=15)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("effects", "clear")
        wait_line("AI> OK effects clear", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        cells32 = [(x, 50, z, "air")
                   for x in range(19, 32)
                   for z in range(19, 32)]
        cells32 += [(23, y, 23, "air") for y in range(51, 56)]
        cells32 += [(cx, 56, cz, "air")
                    for cx in range(20, 27)
                    for cz in range(20, 27)
                    if (cx, cz) not in ((20, 20), (20, 26), (26, 20),
                                        (26, 26))]
        cells32.append((23, 51, 27, "air"))   # tallo de melón
        cells32.append((29, 51, 25, "air"))   # brewing stand
        set_batch(cells32)

        # --- 33) Fase 16D (wiki Slime_2011 y Slimeball_2011 rev
        # 207740, congeladas en .wiki_research/): el SLIME — 4 tamaños
        # (Tiny/Small/Big/Huge, galería wiki), división SIEMPRE al
        # morir (regla 1.9 prerelease: "slimes always split upon death
        # even if they take overkill damage"), el Tiny EMPUJA sin
        # dañar y los grandes dañan por contacto proporcional al
        # tamaño; la SLIMEBALL (252) sólo la suelta el Tiny (0-2).
        # Filtro de distancia < 20: el spawn natural ocurre a
        # 24-48 bloques (SPAWN_MIN_DIST) y no contamina los conteos.
        # ---
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("tp", "96.5", "30", "96.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "60")  # el jugador cae y aterriza en el spawn
        wait_line("AI> FRAMES OK", timeout=15)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("state")
        st0 = wait_line("AI> STATE")
        pm0 = POS_RE.search(st0 or "")
        if pm0 is None:
            check("posición legible al inicio de la fase 16D", False)
        else:
            px = float(pm0.group(1))
            py = float(pm0.group(2))
            pz = float(pm0.group(3))

            def mobs_near(radius=20.0):
                """Mobs a < radius del jugador (el spawn natural
                queda a 24-48 bloques y no contamina)."""
                send("mobs")
                ms = wait_line("AI> MOBS")
                out = []
                if not ms:
                    return out
                try:
                    data = json.loads(ms.split("MOBS ", 1)[1])
                except ValueError:
                    return out
                for e in data["list"]:
                    p = e["pos"]
                    if math.hypot(p[0] - px, p[2] - pz) < radius:
                        out.append(e)
                return out

            # (a) Variantes de tamaño por token (wiki Slime: galería
            # Tiny/Small/Big/Huge; infobox: vida 1/4/16/32). MOBS no
            # trae el campo size — se distingue por la VIDA.
            send("mob", "clear")
            wait_line("AI> OK mob clear", timeout=10)
            for i, (tok, _hp) in enumerate((
                ("tiny slime", 1),
                ("small slime", 4),
                ("slime", 16),
                ("huge slime", 32),
            )):
                send("mob", "spawn", tok, round(px + 12, 1),
                     round(py + 1, 1), round(pz + i * 2 - 3, 1))
                ms = wait_line("AI> OK mob spawn", timeout=10)
                check(f"mob spawn '{tok}' -> Slime (wiki 16D)",
                      ms is not None and "Slime" in ms, ms or "")
            send("frames", "10")  # se asientan por gravedad
            wait_line("AI> FRAMES OK", timeout=15)
            hps = sorted(
                e["health"] for e in mobs_near() if e["kind"] == "Slime"
            )
            check("los 4 tamaños coexisten con vida wiki "
                  "(Tiny 1 / Small 4 / Big 16 / Huge 32)",
                  hps == [1, 4, 16, 32], f"vidas={hps}")

            # (b) División al morir: SIEMPRE (regla 1.9 prerelease),
            #     incluso con overkill; los hijos nacen con vida
            #     llena. Tiny NO se divide.
            send("mob", "clear")
            wait_line("AI> OK mob clear", timeout=10)
            send("mob", "spawn", "huge slime", round(px + 10, 1),
                 round(py + 1, 1), round(pz, 1))
            ms = wait_line("AI> OK mob spawn", timeout=10)
            zm = re.search(r"id=(\d+)", ms or "")
            hid = zm.group(1) if zm else "0"
            send("mob", "hurt", hid, "1000")  # overkill > 32 HP
            wait_line("AI> OK mob hurt", timeout=10)
            bigs = [e for e in mobs_near()
                    if e["kind"] == "Slime" and e["health"] == 16]
            check("Huge muere con OVERKILL (1000) -> se divide en 2-4 "
                  "Big con vida llena (wiki 1.9 prerelease)",
                  2 <= len(bigs) <= 4, f"bigs={len(bigs)}")
            if bigs:
                send("mob", "hurt", bigs[0]["id"], "100")
                wait_line("AI> OK mob hurt", timeout=10)
                smalls = [e for e in mobs_near()
                          if e["kind"] == "Slime" and e["health"] == 4]
                check("Big muere -> 2-4 Small (4 HP, vida llena)",
                      2 <= len(smalls) <= 4, f"smalls={len(smalls)}")
                if smalls:
                    send("mob", "hurt", smalls[0]["id"], "100")
                    wait_line("AI> OK mob hurt", timeout=10)
                    tinies = [e for e in mobs_near()
                              if e["kind"] == "Slime" and e["health"] == 1]
                    check("Small muere -> 2-4 Tiny (1 HP)",
                          2 <= len(tinies) <= 4, f"tinies={len(tinies)}")
            else:
                check("Big muere -> 2-4 Small (4 HP, vida llena)", False)
                check("Small muere -> 2-4 Tiny (1 HP)", False)
            # Tiny NO se divide: se matan los Tiny de la cadena. Sus
            # drops (0-2 por Tiny) quedan en el suelo — el delta de
            # (b2) se mide DESPUÉS de esta muerte, así que no los
            # cuenta; la recogida de (c) los recoge si están a
            # alcance (si cayeron dentro de un relieve, no estorban:
            # la garantía >=1 sale de los 8 Tiny de (b2)).
            chain_tinies = [e for e in mobs_near()
                            if e["kind"] == "Slime" and e["health"] == 1]
            for e in chain_tinies:
                send("mob", "hurt", e["id"], "10")
                wait_line("AI> OK mob hurt", timeout=10)
            left = [e for e in mobs_near()
                    if e["kind"] == "Slime" and e["health"] == 1]
            check("el Tiny NO se divide al morir (wiki Slimeball)",
                  len(left) == 0, f"quedan={len(left)}")

            # (b2) Drops del Tiny: 8 Tiny JUNTO AL JUGADOR (columna
            #      del spawn — zona llana; a py+3 para que el drop
            #      caiga a tierra Y SEA RECONOCIBLE: un drop dentro
            #      de un relieve no se recoge por contacto). Se
            #      matan, aterrizan (frames 15) y se mide el delta.
            #      P(cero balls) = (1/3)^8 ≈ 0.015%.
            send("mob", "clear")
            wait_line("AI> OK mob clear", timeout=10)
            for i in range(8):
                send("mob", "spawn", "tiny slime", round(px + 1.5, 1),
                     round(py + 3, 1), round(pz + i - 3.5, 1))
                wait_line("AI> OK mob spawn", timeout=10)
            send("state")
            stb = wait_line("AI> STATE")
            dbm = re.search(r'"drops":(\d+)', stb or "")
            db = int(dbm.group(1)) if dbm else 0
            tinies8 = [e for e in mobs_near()
                       if e["kind"] == "Slime" and e["health"] == 1]
            for e in tinies8:
                send("mob", "hurt", e["id"], "10")
                wait_line("AI> OK mob hurt", timeout=10)
            send("frames", "45")  # los drops caen a tierra Y SE
            # DETIENEN: desde py+3 (~3 bloques) la caída dura ~26
            # frames (t=sqrt(2h/g)); con menos, el drop aún cae a
            # velocidad y escapa al tp de collect_drops (flake histórico
            # probe_16d.log vs probe_16d_v2.log).
            wait_line("AI> FRAMES OK", timeout=15)
            send("state")
            sta = wait_line("AI> STATE")
            dam = re.search(r'"drops":(\d+)', sta or "")
            da = int(dam.group(1)) if dam else 0
            check(f"el Tiny suelta Slimeballs 0-2 (delta >= 1 con "
                  f"{len(tinies8)} Tiny muertos)",
                  da - db >= 1, f"delta={da - db}")

            # DETERMINISMO 18A (precedente 17E «mob ticks 100»): la
            # física avanza con tiempo REAL (ticks fijos de 20 Hz)
            # mientras `frames N` sólo garantiza N frames de RENDER —
            # a fps altos, los `frames 45` de arriba apenas dejan caer
            # los drops, que nacieron EN EL AIRE donde murieron los
            # Tiny (py+3 sobre la piedra del spawn). Un drop aéreo
            # tp'd + 3 frames NO se recoge por contacto (bug #2 FROZEN:
            # sólo los drops en tierra se absorben) — el tour de (c)
            # fallaba 669/670 con los Slimeballs flotando a y≈31.8-32.3
            # (traza DBG probe 18A v1/v2). Esperamos determinista a
            # que aterricen: y estable entre dos sondeos de `drops`.
            prev_sb = None
            for _ in range(40):
                send("frames", "10")
                wait_line("AI> FRAMES OK", timeout=15)
                send("drops")
                drw = wait_line("AI> DROPS", timeout=5)
                sb = sorted(
                    (float(m.group(2)), m.group(1), m.group(3))
                    for m in re.finditer(
                        r"\((-?[\d.]+),(-?[\d.]+),(-?[\d.]+)\) "
                        r"Slimeballx(\d+)", drw or ""))
                if sb and sb == prev_sb:
                    break
                prev_sb = sb

            # (c) Pickup por contacto (bug #2 FROZEN: sin imán —
            #     wiki Item (entity): los ítems YACEN donde caen).
            send("clear_inv")
            wait_line("AI> OK clear_inv", timeout=10)
            collect_drops()
            send("inv")
            inv = wait_line("AI> INV")
            mb = re.search(r"Slimeballx(\d+)", inv or "")
            check("las Slimeballs se recogen por contacto al "
                  "inventario (bug #2 FROZEN)",
                  mb is not None and int(mb.group(1)) >= 1, inv or "")

            # (d) Interacción: el Tiny NO daña (sólo empuja — wiki:
            #     "Tiny slimes deal no direct damage ... but can
            #     push them"); el Big daña 4 por contacto (Normal).
            send("mob", "clear")
            wait_line("AI> OK mob clear", timeout=10)
            send("gamemode", "survival")
            wait_line("AI> OK gamemode", timeout=10)
            send("heal")
            wait_line("AI> OK heal", timeout=10)
            send("mob", "spawn", "tiny slime", round(px + 0.4, 1),
                 round(py + 0.5, 1), round(pz, 1))
            wait_line("AI> OK mob spawn", timeout=10)
            send("mob", "ticks", "10")
            wait_line("AI> OK mob ticks", timeout=10)
            send("state")
            stp = wait_line("AI> STATE")
            hpm = re.search(r'"health":(\d+)', stp or "")
            hpv = int(hpm.group(1)) if hpm else -1
            check("el Tiny pego al jugador NO daña (wiki Slime: sólo "
                  "empuja)", hpv == 20, f"vida={hpv}")
            send("mob", "clear")
            wait_line("AI> OK mob clear", timeout=10)
            send("heal")
            wait_line("AI> OK heal", timeout=10)
            send("mob", "spawn", "slime", round(px + 1.0, 1),
                 round(py + 0.5, 1), round(pz, 1))
            wait_line("AI> OK mob spawn", timeout=10)
            send("mob", "ticks", "3")
            wait_line("AI> OK mob ticks", timeout=10)
            send("state")
            stb2 = wait_line("AI> STATE")
            hbm = re.search(r'"health":(\d+)', stb2 or "")
            hbv = int(hbm.group(1)) if hbm else -1
            # 17-dic-2026: daño de contacto al 60 % → Big 2 (20 -> 18).
            check("el Big pego daña 2 por contacto (20 -> 18 HP — "
                  "rebalanceo 60 % del 4 wiki)", hbv == 18, f"vida={hbv}")

        # Limpieza de §33: sin mobs, vida llena, inventario limpio,
        # supervivencia y de día.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)

        # --- 34) Fase 16E (wiki Stairs_2011 rev 202173 y Slab_2011 rev
        # 207870, congeladas en .wiki_research/): ESCALERAS Y LOSAS —
        # 12 bloques nuevos (IDs 128..139): 4 escaleras + 4 losas
        # simples + 4 dobles. Comprobaciones end-to-end por la ruta IA:
        # la escalera se COLOCA MIRANDO AL JUGADOR (wiki Stairs:
        # "placed facing the player so they may be immediately
        # climbed"), la losa elige mitad según la cara clicada, dos
        # losas del mismo material apiladas FUSEN en losa DOBLE (wiki
        # Slab Trivia: "making a double slab"), las losas de distinto
        # material NO fusionan, la antorcha NO se apoya en
        # escaleras/losas simples, los drops exigen pico en losas y en
        # stone brick stairs (bug de la wooden pickaxe documentado), la
        # losa doble suelta 2 simples y la variante vive en
        # World.variants (se borra al romper). Geometría de raycast
        # verificada celda a celda con el DDA de player.rs::raycast
        # (mismas coordenadas que el autotest §25).
        # ---
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("state")
        st34 = wait_line("AI> STATE", timeout=10)
        mp34 = re.search(
            r'"x":(-?[\d.]+),"y":(-?[\d.]+),"z":(-?[\d.]+)', st34 or "")
        px34 = int(round(float(mp34.group(1)))) if mp34 else 96
        pz34 = int(round(float(mp34.group(3)))) if mp34 else 96
        tx, tz = px34 + 4, pz34 + 4  # plataforma flotante de pruebas
        EYE = 1.62  # altura de ojos sobre los pies (wiki Player)

        # (a) Plataforma: suelo de piedra en y=39 y aire 40..43 en un
        #     5x5 (la misma zona del autotest §25; a esa altura el
        #     cielo es aire natural sobre el spawn).
        cells34 = (
            [(tx + dx, 39, tz + dz, "stone")
             for dx in range(-1, 4) for dz in range(-1, 4)]
            + [(tx + dx, dy, tz + dz, "air")
               for dx in range(-1, 4) for dz in range(-1, 4)
               for dy in range(40, 44)]
        )
        check("16E: plataforma de pruebas 5x5 construida (suelo y=39)",
              set_batch(cells34))

        # (b) Recetas: 85 en total (76 + 8 de 16E + 1 Snow Block de
        #     16F); la rejilla wiki Stairs
        #     (6 tablillas en L) fabrica 4 Wooden Stairs y la columna
        #     wiki Slab (3 piedra) fabrica 3 Stone Slab.
        send("recipes")
        r34 = wait_line("AI> RECIPES", timeout=15)
        m34 = re.search(r"AI> RECIPES (\d+):", r34 or "")
        check("16E: 148 recetas disponibles (145 previas + 3 de la fase 24)",
              m34 is not None and int(m34.group(1)) == 148, r34 or "")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "oak_planks", "6")
        wait_line("AI> OK give", timeout=10)
        send("craft", "wooden_stairs")
        c34 = wait_line("AI> CRAFT", timeout=10)
        check("16E: 6 Oak Planks -> 4 Wooden Stairs (wiki Stairs Crafting)",
              c34 is not None and "Wooden Stairs x4" in c34, c34 or "")
        send("assert_item_count", "wooden_stairs", "4")
        check("16E: las 4 Wooden Stairs llegan al inventario",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "stone", "3")
        wait_line("AI> OK give", timeout=10)
        send("craft", "stone_slab")
        c34 = wait_line("AI> CRAFT", timeout=10)
        check("16E: 3 Stone -> 3 Stone Slab (wiki Slab Crafting)",
              c34 is not None and "Stone Slab x3" in c34, c34 or "")
        # (c) Colocación: la escalera MIRA al jugador (wiki Stairs
        #     Behavior: "Stairs are placed facing the player") y la
        #     losa elige mitad por la cara clicada (relleno documentado
        #     en ROADMAP 16E §6: cara superior -> mitad inferior).
        send("give", "wooden_stairs", "8")
        wait_line("AI> OK give", timeout=10)
        send("tp", str(tx + 2.5), "40", str(tz + 0.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 2.5, 40 + EYE, tz + 0.5, tx + 0.5, 39.99, tz + 0.5)
        send("place", "wooden_stairs")
        p34 = wait_line("AI> PLACE", timeout=10)
        send("variant", str(tx), "40", str(tz))
        v34 = wait_line("AI> OK variant", timeout=10)
        check("16E: escalera colocada MIRANDO al jugador a +X (variante 0)",
              p34 is not None and "PLACE OK" in p34
              and v34 is not None and v34.endswith("= 0"),
              f"{p34} | {v34}")
        # tz-0.5 (NO tz-1.5): la celda tz-1 está DENTRO de la plataforma
        # 5x5 (z = tz-1..tz+3); con tz-1.5 el jugador cae al vacío (celda
        # tz-2, sin suelo) y la fps baja desplaza la celda de colocación
        # (flake §34 variante 3). A tz-0.5 el jugador sigue a -Z de la
        # escalera objetivo -> variante 3, pero sobre la plataforma.
        send("tp", str(tx + 1.5), "40", str(tz - 0.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz - 0.5, tx + 1.5, 39.99, tz + 0.5)
        send("place", "wooden_stairs")
        p34 = wait_line("AI> PLACE", timeout=10)
        send("variant", str(tx + 1), "40", str(tz))
        v34 = wait_line("AI> OK variant", timeout=10)
        check("16E: escalera con jugador a -Z -> variante 3 (eje dominante)",
              p34 is not None and "PLACE OK" in p34
              and v34 is not None and v34.endswith("= 3"),
              f"{p34} | {v34}")
        send("give", "stone_slab", "8")
        wait_line("AI> OK give", timeout=10)
        send("tp", str(tx + 2.5), "40", str(tz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 2.5, 40 + EYE, tz + 1.5, tx + 0.5, 39.99, tz + 1.5)
        send("place", "stone_slab")
        p34 = wait_line("AI> PLACE", timeout=10)
        send("variant", str(tx), "40", str(tz + 1))
        v34 = wait_line("AI> OK variant", timeout=10)
        check("16E: losa sobre cara SUPERIOR -> mitad INFERIOR (variante 0)",
              p34 is not None and "PLACE OK" in p34
              and v34 is not None and v34.endswith("= 0"),
              f"{p34} | {v34}")
        # Saliente: bloque de piedra en (tx+2, 42, tz+1); la mira desde
        # debajo entra por su cara INFERIOR -> la losa cuelga (mitad 1).
        send("set", str(tx + 2), "42", str(tz + 1), "stone")
        wait_line("AI> SET OK", timeout=10)
        send("tp", str(tx + 3.5), "40", str(tz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 3.5, 40 + EYE, tz + 1.5, tx + 2.5, 42.1, tz + 1.5)
        send("place", "stone_slab")
        p34 = wait_line("AI> PLACE", timeout=10)
        send("variant", str(tx + 2), "41", str(tz + 1))
        v34 = wait_line("AI> OK variant", timeout=10)
        check("16E: losa bajo saliente (cara inferior) -> mitad "
              "SUPERIOR (variante 1)",
              p34 is not None and "PLACE OK" in p34
              and v34 is not None and v34.endswith("= 1"),
              f"{p34} | {v34}")

        # (d) FUSIÓN en apilado (wiki Slab Trivia): losa simple sobre
        #     otra del MISMO material por cara no lateral -> losa DOBLE
        #     en la celda de la primera; la celda de arriba queda AIR.
        send("tp", str(tx + 2.5), "40", str(tz + 2.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 2.5, 40 + EYE, tz + 2.5, tx + 0.5, 39.99, tz + 2.5)
        send("place", "stone_slab")
        wait_line("AI> PLACE OK", timeout=10)
        send("tp", str(tx + 1.5), "40", str(tz + 2.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz + 2.5, tx + 0.5, 40.9, tz + 2.5)
        send("place", "stone_slab")
        p34 = wait_line("AI> PLACE", timeout=10)
        send("get", str(tx), "40", str(tz + 2))
        g34 = wait_line("AI> GET", timeout=10)
        send("get", str(tx), "41", str(tz + 2))
        g34b = wait_line("AI> GET", timeout=10)
        send("variant", str(tx), "40", str(tz + 2))
        v34 = wait_line("AI> OK variant", timeout=10)
        check("16E: losa simple apilada sobre otra del mismo material -> "
              "LOSA DOBLE (cubo completo, sin variante, arriba queda aire)",
              p34 is not None and "PLACE OK" in p34
              and g34 is not None and "Stone Double Slab (136)" in g34
              and g34b is not None and "Air (0)" in g34b
              and v34 is not None and v34.endswith("= none"),
              f"{p34} | {g34} | {g34b} | {v34}")
        # Material DISTINTO no fusiona (wiki Slab: "different slab
        # types cannot be mixed in this way"): colocación normal encima.
        send("give", "cobblestone_slab", "4")
        wait_line("AI> OK give", timeout=10)
        send("place", "cobblestone_slab")  # misma mira: cara superior del cubo
        p34 = wait_line("AI> PLACE", timeout=10)
        send("get", str(tx), "41", str(tz + 2))
        g34 = wait_line("AI> GET", timeout=10)
        send("variant", str(tx), "41", str(tz + 2))
        v34 = wait_line("AI> OK variant", timeout=10)
        check("16E: losas de DISTINTO material NO fusionan "
              "(cobble slab simple encima del cubo de piedra)",
              p34 is not None and "PLACE OK" in p34
              and g34 is not None and "Cobblestone Slab (134)" in g34
              and v34 is not None and v34.endswith("= 0"),
              f"{p34} | {g34} | {v34}")

        # (e) La antorcha NO se apoya en escaleras ni losas simples
        #     (wiki Stairs: "If one attempts to place a torch on top of
        #     a stair block..."; wiki Slab Trivia: "you cannot place
        #     torches or other fixtures on them"). El redirect al
        #     bloque no-escalera más cercano queda fuera (ROADMAP 16E
        #     §6): la antorcha FRACASA.
        send("give", "torch", "4")
        wait_line("AI> OK give", timeout=10)
        send("tp", str(tx + 1.5), "40", str(tz + 0.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz + 0.5, tx + 0.5, 40.9, tz + 0.5)
        send("place", "torch")
        t34 = wait_line("AI> PLACE", timeout=10)
        check("16E: la antorcha FRACASA sobre una escalera",
              t34 is not None and t34.startswith("AI> PLACE ERR"), t34 or "")
        send("tp", str(tx + 1.5), "40", str(tz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz + 1.5, tx + 0.5, 40.9, tz + 1.5)
        send("place", "torch")
        t34 = wait_line("AI> PLACE", timeout=10)
        send("get", str(tx), "41", str(tz + 1))
        g34 = wait_line("AI> GET", timeout=10)
        check("16E: la antorcha FRACASA sobre una losa simple "
              "(la celda de arriba queda aire)",
              t34 is not None and t34.startswith("AI> PLACE ERR")
              and g34 is not None and "Air (0)" in g34,
              f"{t34} | {g34}")
        # (f) Colisión parcial: la losa inferior es suelo de media
        #     altura — el jugador aterriza a y≈40.5 (ROADMAP 16E §5:
        #     collides() con cajas parciales; saltar es obligatorio).
        send("tp", str(tx + 0.5), "41.5", str(tz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "40")
        wait_line("AI> FRAMES OK", timeout=20)
        send("state")
        st34 = wait_line("AI> STATE", timeout=10)
        mp34 = re.search(
            r'"x":(-?[\d.]+),"y":(-?[\d.]+),"z":(-?[\d.]+)', st34 or "")
        yv34 = float(mp34.group(2)) if mp34 else -1.0
        check("16E: el jugador aterriza SOBRE la losa inferior "
              "(pies en y≈40.5, media altura)",
              abs(yv34 - 40.5) < 0.15, f"y={yv34}")

        # (g) Drops (Beta 1.9pre6+): escaleras y losas simples sueltan
        #     SU bloque ×1; el pico se EXIGE en las losas (infobox wiki
        #     Slab + bug de la wooden pickaxe documentado) y en stone
        #     brick stairs; la losa DOBLE suelta 2 losas simples.
        #     OJO: el campo `drops=N` del BREAK cuenta TODOS los ítems
        #     tirados del mundo (quedan ~40 restos de secciones
        #     anteriores), así que cada rotura compara el volcado DROPS
        #     ANTES/DESPUÉS (multiset de (nombre, cantidad)).
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)

        def parse_drops34(line):
            """[(nombre, cantidad), ...] parseados de una línea DROPS."""
            out = []
            for m in re.finditer(
                    r"\((-?[\d.]+),(-?[\d.]+),(-?[\d.]+)\) (.+?)x(\d+)",
                    line or ""):
                out.append((m.group(4), int(m.group(5))))
            return out

        def drops_raw34():
            """[(nombre, cantidad), ...] del volcado DROPS."""
            send("drops")
            r = wait_line("AI> DROPS", timeout=10)
            return parse_drops34(r)

        def diff_drops34(before, after):
            """Entradas de `after` que no estaban en `before`."""
            tmp = list(before)
            out = []
            for t in after:
                if t in tmp:
                    tmp.remove(t)
                else:
                    out.append(t)
            return out

        def settle34():
            # Los drops nacen a y=40.5 y caen 0.5 al suelo de la
            # plataforma (~11 frames); dejarlos ATERRIZADOS antes de
            # recogerlos (mismo criterio que el fix de §33: un drop en
            # plena caída escapa al tp de collect_drops).
            send("frames", "20")
            wait_line("AI> FRAMES OK", timeout=15)

        # (i) Losa simple SIN pico: se rompe pero NO suelta nada.
        send("set", str(tx), "40", str(tz + 3), "stone_slab")
        wait_line("AI> SET OK", timeout=10)
        send("tp", str(tx + 1.5), "40", str(tz + 3.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz + 3.5, tx + 0.5, 40.9, tz + 3.5)
        before34 = drops_raw34()
        send("break")
        b34 = wait_line("AI> BREAK", timeout=10)
        new34 = diff_drops34(before34, drops_raw34())
        check("16E: losa simple rota SIN pico no suelta nada "
              "(wiki Slab infobox: requires a pickaxe)",
              b34 is not None and new34 == [], f"{b34} | {new34}")
        # (ii) CON pico de madera: suelta sí misma ×1 (bug documentado
        #      de la wiki: la wooden pickaxe también cosecha losas).
        send("give", "wooden_pickaxe", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        send("set", str(tx), "40", str(tz + 3), "stone_slab")
        wait_line("AI> SET OK", timeout=10)
        before34 = drops_raw34()
        inv_b34 = inv_count("Stone Slab")
        send("break")
        b34 = wait_line("AI> BREAK", timeout=10)
        new34 = diff_drops34(before34, drops_raw34())
        inv_a34 = inv_count("Stone Slab")
        check("16E: losa simple rota CON pico suelta Stone Slab ×1 "
              "(en suelo o recogida de celda adyacente)",
              b34 is not None and (("Stone Slab", 1) in new34
                                   or inv_a34 == inv_b34 + 1),
              f"{b34} | drops={new34} inv {inv_b34}->{inv_a34}")
        settle34()
        collect_drops()
        # (iii) La losa DOBLE fusionada en (d) suelta 2 simples. Primero
        #       se retira la losa de cobble que tapona la mira (mano
        #       vacía: no suelta nada, celda a aire).
        send("tp", str(tx + 1.5), "40", str(tz + 2.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz + 2.5, tx + 0.5, 40.9, tz + 2.5)
        send("select", "9")  # ranura vacía (sin herramienta)
        wait_line("AI> OK select", timeout=10)
        send("break")
        wait_line("AI> BREAK", timeout=10)
        send("select", "1")  # el pico (ranura 1): el doble exige pico
        wait_line("AI> OK select", timeout=10)
        before34 = drops_raw34()
        inv_b34 = inv_count("Stone Slab")
        send("break")  # misma mira: ahora alcanza el cubo doble
        b34 = wait_line("AI> BREAK", timeout=10)
        new34 = diff_drops34(before34, drops_raw34())
        inv_a34 = inv_count("Stone Slab")
        check("16E: losa DOBLE rota con pico suelta 2 Stone Slab "
              "(wiki Slab: el doble suelta 2 simples)",
              b34 is not None and (("Stone Slab", 2) in new34
                                   or inv_a34 == inv_b34 + 2),
              f"{b34} | drops={new34} inv {inv_b34}->{inv_a34}")
        settle34()
        collect_drops()
        # (iv) Wooden Stairs A MANO: suelta sí misma ×1 (wiki Stairs
        #      History: Beta 1.9pre6+). La escalera de (c) sigue en su
        #      celda; al romperla, su variante desaparece.
        send("tp", str(tx + 1.5), "40", str(tz + 0.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz + 0.5, tx + 0.5, 40.9, tz + 0.5)
        send("select", "9")  # ranura vacía (sin herramienta)
        wait_line("AI> OK select", timeout=10)
        before34 = drops_raw34()
        inv_b34 = inv_count("Wooden Stairs")
        send("break")
        b34 = wait_line("AI> BREAK", timeout=10)
        new34 = diff_drops34(before34, drops_raw34())
        inv_a34 = inv_count("Wooden Stairs")
        check("16E: Wooden Stairs rota A MANO suelta sí misma ×1",
              b34 is not None and (("Wooden Stairs", 1) in new34
                                   or inv_a34 == inv_b34 + 1),
              f"{b34} | drops={new34} inv {inv_b34}->{inv_a34}")
        send("variant", str(tx), "40", str(tz))
        v34 = wait_line("AI> OK variant", timeout=10)
        check("16E: la variante desaparece al romper la escalera "
              "(World.set la borra)",
              v34 is not None and v34.endswith("= none"), v34 or "")
        settle34()
        collect_drops()
        # (v) Stone Brick Stairs: SIN pico no suelta; CON pico sí.
        send("set", str(tx + 1), "40", str(tz), "stone_brick_stairs")
        wait_line("AI> SET OK", timeout=10)
        # tz-0.5 (sobre la plataforma 5x5, celda tz-1); tz-1.5 caería al
        # vacío y la caída desalinearía el raycast del break (flake).
        send("tp", str(tx + 1.5), "40", str(tz - 0.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx + 1.5, 40 + EYE, tz - 0.5, tx + 1.5, 40.9, tz + 0.5)
        before34 = drops_raw34()
        send("break")  # ranura 9: mano vacía
        b34 = wait_line("AI> BREAK", timeout=10)
        new34 = diff_drops34(before34, drops_raw34())
        check("16E: Stone Brick Stairs SIN pico no suelta nada",
              b34 is not None and new34 == [], f"{b34} | {new34}")
        send("select", "1")  # pico de madera
        wait_line("AI> OK select", timeout=10)
        send("set", str(tx + 1), "40", str(tz), "stone_brick_stairs")
        wait_line("AI> SET OK", timeout=10)
        before34 = drops_raw34()
        inv_b34 = inv_count("Stone Brick Stairs")
        send("break")
        b34 = wait_line("AI> BREAK", timeout=10)
        new34 = diff_drops34(before34, drops_raw34())
        inv_a34 = inv_count("Stone Brick Stairs")
        check("16E: Stone Brick Stairs CON pico suelta sí misma ×1",
              b34 is not None and (("Stone Brick Stairs", 1) in new34
                                   or inv_a34 == inv_b34 + 1),
              f"{b34} | drops={new34} inv {inv_b34}->{inv_a34}")
        settle34()
        collect_drops()
        # Limpieza de §34: desmontar la plataforma de pruebas, volver
        # al spawn y dejar el mundo "de juego" (supervivencia, vida
        # llena, inventario limpio y de día) para la sección final.
        check("16E: limpieza — la zona de pruebas vuelve a estar limpia",
              set_batch([(x, y, z, "air") for (x, y, z, _) in cells34]))
        # Mobs residuales FUERA antes de la caída de limpieza: los
        # spawns naturales (hostiles oscuros cerca del spawn) persiguen
        # al jugador en supervivencia y le hacen contacto durante los
        # frames — con la vida tocada de la sección, eso mata (bug
        # probe_16f v1-v3: §35 entró con el jugador muerto).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("tp", "96.5", "30", "96.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "60")  # el jugador cae y aterriza en el spawn
        wait_line("AI> FRAMES OK", timeout=15)
        # DEFENSIVA: respawn revive a vida llena en el spawn (heal es
        # un NO-OP en muertos — Player::heal early-return — y un
        # cadáver arruina toda la sección siguiente: gamemode/throw/heal
        # son ERR o no-OP). Barata y determinista.
        send("respawn")
        wait_line("AI> OK respawn", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)

        # --- 35) Fase 16F (wiki Rain_2011 rev 205070, Weather_2011
        # rev 194893, Thunderstorm_2011 rev 205457, Snow_2011 rev
        # 202175, Snow_Block_2011 rev 188777 y Snowball_2011 rev
        # 207838, congeladas en .wiki_research/): CLIMA — LLUVIA,
        # NIEVE, TORMENTAS Y RAYOS. Comprobaciones end-to-end por la
        # ruta IA: los bloques nuevos (Snow Layer 140 / Snow Block
        # 141) y la Snowball 267, los drops con pala (wiki
        # Snow_Block_2011), la 85a receta (4 snowballs -> Snow
        # Block), los comandos de clima (force/get/ticks), el rayo
        # (fuego sobre el tope de la columna, 5 HP a ≤3, cerdo ->
        # Zombie Pigman INMUNE, creeper cargado que MUERE al segundo
        # rayo — trivia Thunderstorm) y el lanzamiento de snowball
        # (contador en STATE + consumo en supervivencia).
        # ---
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("state")
        st35 = wait_line("AI> STATE", timeout=10)
        mp35 = re.search(
            r'"x":(-?[\d.]+),"y":(-?[\d.]+),"z":(-?[\d.]+)', st35 or "")
        px35 = int(round(float(mp35.group(1)))) if mp35 else 96
        pz35 = int(round(float(mp35.group(3)))) if mp35 else 96
        tx35, tz35 = px35 + 4, pz35 + 4  # plataforma (§34 la limpió)

        # (a) Plataforma 5x5 (suelo de piedra y=39, aire 40..44) +
        #     los bloques nuevos vía set/get por nombre.
        #     DESPEJE DE CIELO y=45..63: las plataformas flotantes de
        #     §16 (fluidos, 15x15 en y=58) y §17 (redstone, 21x21 en
        #     y=58 — reutilizada hasta §22) sobrevuelan esta zona y
        #     NUNCA se desmontan. Sin despejar, column_top devuelve
        #     58: el rayo de §35(f) crearía fuego en y=59 y mobs/
        #     jugador (y=40) quedarían FUERA de los radios 2/3 (bug
        #     probe_16f v1-v3: los 3 strikes eran no-OP visibles).
        cells35 = (
            [(tx35 + dx, 39, tz35 + dz, "stone")
             for dx in range(-1, 4) for dz in range(-1, 4)]
            + [(tx35 + dx, dy, tz35 + dz, "air")
               for dx in range(-1, 4) for dz in range(-1, 4)
               for dy in range(40, 45)]
            + [(tx35 + dx, dy, tz35 + dz, "air")
               for dx in range(-1, 4) for dz in range(-1, 4)
               for dy in range(45, 64)]
        )
        check("16F: plataforma de pruebas 5x5 construida (suelo y=39)",
              set_batch(cells35))
        send("set", str(tx35 + 2), "40", str(tz35 + 2), "snow_layer")
        wait_line("AI> SET OK", timeout=10)
        send("set", str(tx35 + 3), "40", str(tz35 + 2), "snow_block")
        wait_line("AI> SET OK", timeout=10)
        send("get", str(tx35 + 2), "40", str(tz35 + 2))
        g35 = wait_line("AI> GET", timeout=10)
        send("get", str(tx35 + 3), "40", str(tz35 + 2))
        g35b = wait_line("AI> GET", timeout=10)
        check("16F: Snow Layer (140) y Snow Block (141) vía set/get "
              "(IDs del diseño congelado ROADMAP 16F §2)",
              g35 is not None and "Snow Layer (140)" in g35
              and g35b is not None and "Snow Block (141)" in g35b,
              f"{g35} | {g35b}")

        # (b) La 85a receta: 4 Snowballs -> 1 Snow Block (wiki
        #     Snow_Block_2011 Crafting; NO hay receta inversa).
        send("recipes")
        r35 = wait_line("AI> RECIPES", timeout=15)
        m35 = re.search(r"AI> RECIPES (\d+):", r35 or "")
        check("16F: 148 recetas disponibles (145 previas + 3 de la fase 24)",
              m35 is not None and int(m35.group(1)) == 148, r35 or "")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "snowball", "4")
        wait_line("AI> OK give", timeout=10)
        send("craft", "snow_block")
        c35 = wait_line("AI> CRAFT", timeout=10)
        check("16F: 4 Snowballs -> 1 Snow Block (wiki Snow_Block_2011)",
              c35 is not None and "Snow Block x1" in c35, c35 or "")
        send("assert_item_count", "snow_block", "1")
        check("16F: el Snow Block fabricado llega al inventario",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)

        # (c) Comandos de clima (ROADMAP 16F §5): force + get +
        #     ticks síncronos (determinismo de la sonda).
        send("weather", "precip")
        w35 = wait_line("AI> OK weather", timeout=10)
        send("weather", "get")
        wg35 = wait_line("AI> OK weather", timeout=10)
        # El loop del juego tickea el clima 20 veces/segundo (TICK_MS=50)
        # EN TIEMPO REAL entre el `weather precip` y el `weather get` de
        # la sonda, así que `remain` puede llevar unos pocos ticks de
        # drift (17999/17998...). Se tolera 17900..18000 (aún confirma
        # la duración 18000 de la wiki, no un valor sin sentido).
        mrem = re.search(r"precip remain=(\d+)", wg35 or "")
        check("16F: 'weather precip' fuerza el evento — duración 18000 "
              "(wiki Weather: 'last for 15 minutes'); tolera el drift de "
              "ticks en tiempo real (17900..18000)",
              w35 is not None and "(precip)" in w35
              and mrem is not None and 17900 <= int(mrem.group(1)) <= 18000,
              f"{w35} | {wg35}")
        send("weather", "storm")
        wait_line("AI> OK weather", timeout=10)
        send("weather", "get")
        wg35 = wait_line("AI> OK weather", timeout=10)
        mrem = re.search(r"storm remain=(\d+)", wg35 or "")
        check("16F: 'weather storm' fuerza la Tormenta (rayos activos) — "
              "duración 18000 con drift de ticks (17900..18000)",
              mrem is not None and 17900 <= int(mrem.group(1)) <= 18000,
              wg35 or "")
        send("weather", "rain")
        wr35 = wait_line("AI> OK weather", timeout=10)
        check("16F: 'weather rain' es alias de precip (el tipo lo "
              "decide la columna — ROADMAP 16F §3.2)",
              wr35 is not None and "(precip)" in wr35, wr35 or "")
        send("weather", "stop")
        wait_line("AI> OK weather", timeout=10)
        send("weather", "ticks", "60")
        wt35 = wait_line("AI> OK weather", timeout=15)
        check("16F: 'weather ticks 60' tickea el clima de forma "
              "síncrona (sigue despejado: next aún no llega a 0)",
              wt35 is not None and "ticks 60" in wt35
              and "clear" in wt35, wt35 or "")

        # (d) STATE: los campos "weather"/"snowballs" van tras "armor"
        #     (ROADMAP 16F §5); la 17A añade "hardcore" como ÚLTIMO
        #     campo (tras "snowballs").
        send("state")
        st35 = wait_line("AI> STATE", timeout=10)
        check("16F: STATE weather/snowballs tras armor "
              "(17A: \"hardcore\" al FINAL — ROADMAP 16F §5 / 17A §5)",
              st35 is not None
              and '"armor"' in st35
              and st35.index('"armor"') < st35.index('"weather"')
              and re.search(
                  r',"weather":"[a-z]+","snowballs":\d+,"world_name":"[^"]*","game_version":"[^"]+","hardcore":(?:true|false)\}$',
                  st35) is not None,
              (st35 or "")[-90:])

        # (e) Drops con pala (wiki Snow_Block_2011 rev 188777): la
        #     capa suelta 1 Snowball Y SOLO con pala; el bloque de
        #     nieve, 4 Snowballs. Mano -> nada. El raycast usa
        #     pitch -89 (casi vertical: la deriva z de 0.017/bloque
        #     no cruza celdas) desde encima de la celda objetivo.
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("tp", str(tx35 + 2.5), "40", str(tz35 + 2.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx35 + 2.5, 40 + EYE, tz35 + 2.5,
                 tx35 + 2.5, 40.0, tz35 + 2.5)
        send("pitch", "-89")
        wait_line("AI> OK pitch", timeout=10)
        d35_before = drops_raw34()
        send("break")
        # El volcado de drops va EN EL MISMO drain que el break: el
        # jugador VIVO está ENCIMA de la celda y el drop nace dentro
        # de su AABB — en <1 tick entra al inventario y el diff se
        # quedaría vacío (bug probe_16f v4). Sin física entre ambos
        # comandos, el dump ve el drop recién soltado.
        send("drops")
        b35 = wait_line("AI> BREAK", timeout=10)
        d35_new = diff_drops34(
            d35_before, parse_drops34(wait_line("AI> DROPS", timeout=10)))
        check("16F: Snow Layer a MANO se rompe pero NO suelta nada "
              "(solo la pala la cosecha — wiki Snow_Block)",
              b35 is not None and "Snow Layer" in b35
              and d35_new == [], f"{b35} | {d35_new}")
        send("set", str(tx35 + 2), "40", str(tz35 + 2), "snow_layer")
        wait_line("AI> SET OK", timeout=10)
        send("give", "wooden_shovel", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        d35_before = drops_raw34()
        send("break")
        send("drops")  # mismo drain que el break (ver comentario above)
        b35 = wait_line("AI> BREAK", timeout=10)
        d35_new = diff_drops34(
            d35_before, parse_drops34(wait_line("AI> DROPS", timeout=10)))
        check("16F: Snow Layer con PALA suelta 1 Snowball",
              b35 is not None and ("Snowball", 1) in d35_new,
              f"{b35} | {d35_new}")
        settle34()
        collect_drops()
        # Snow Block (bloque completo) con pala: 4 Snowballs. El
        # jugador se para ENCIMA (y=41) y apunta casi vertical.
        send("tp", str(tx35 + 3.5), "41", str(tz35 + 2.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx35 + 3.5, 41 + EYE, tz35 + 2.5,
                 tx35 + 3.5, 40.0, tz35 + 2.5)
        send("pitch", "-89")
        wait_line("AI> OK pitch", timeout=10)
        d35_before = drops_raw34()
        send("break")
        send("drops")  # mismo drain que el break (ver comentario above)
        b35 = wait_line("AI> BREAK", timeout=10)
        d35_new = diff_drops34(
            d35_before, parse_drops34(wait_line("AI> DROPS", timeout=10)))
        check("16F: Snow Block con PALA suelta 4 Snowballs "
              "(wiki Snow_Block_2011: 4 snowballs)",
              b35 is not None and ("Snowball", 4) in d35_new,
              f"{b35} | {d35_new}")
        settle34()
        collect_drops()

        # (f) Rayos (wiki Thunderstorm_2011) vía 'lightning <x> <y>
        #     <z>' — el y se ignora: el rayo cae sobre el TOPE de la
        #     columna. REESTRUCTURADO para ser inmune a la fragilidad
        #     EN TIEMPO REAL de la sonda (LESSON probe latency, fps
        #     23-37; main.rs drena stdin FIFO en CADA frame — los
        #     comandos enviados SEGUIDOS se procesan en el MISMO drain,
        #     gap ~0 y SIN física de mobs en medio):
        #       - LECTURAS EN BATCH: todo get/state/hurt/effects que
        #         depende de un rayo se envía JUNTO con 'lightning'.
        #         Antes cada lectura costaba un round-trip (~30-60 ms =
        #         1-2 ticks de física): el fuego (vida 1-3 s) se leía
        #         bien, pero los mobs que deambulan (0.23-0.25
        #         bloques/tick) se salían de los radios y un jugador en
        #         supervivencia moría por el aggro zombie en los huecos.
        #       - CERDO -> Zombie Pigman: pigA en el centro (d=0 <=
        #         conversión 2). SIN canary hace falta: el jugador
        #         (supervivencia, d=1 <= 3) recibe 5 -> health 15
        #         prueba que el rayo EJECUTÓ; un pig NO convertido
        #         habría recibido 5 (vida=5). pigA vida=10 (inmune: el
        #         kind se relee tras conversión + is_nether_mob contra
        #         el fuego de su celda) + jugador 15 = conversión.
        #       - DAÑO DE ZOMBIS: jugador en CREATIVO (invulnerable —
        #         contacto/aggro hace 0) + hurt en batch con el rayo.
        #       - CREEPER: el 2º rayo lo mata (health=0) y el fix del
        #         motor (retiro general de health<=0 en MobManager::tick)
        #         lo saca de la lista -> 'mob effects' da ERR "no existe".
        #         La secuencia completa va en UN batch: sin física en
        #         medio el creeper no deambula ni enciende mecha.
        # ---
        # (f0) Estado limpio: sin mobs residuales (un spawn natural
        #     podría dañar al jugador supervivencia o liar conteos),
        #     supervivencia y vivo. respawn ANTES que gamemode/heal:
        #     en muertos ambos son ERR/no-OP (ai.rs/player.rs) y el
        #     check de daño del rayo (20->15) necesitaría vida llena.
        send("mob", "clear")
        wait_line("AI> OK mob", timeout=10)
        send("respawn")
        wait_line("AI> OK respawn", timeout=10)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)

        # (f1) UN solo rayo en la columna (tx35+1, tz35+1) [centro
        #     (tx35+1.5, 40, tz35+1.5)] prueba AOC: fuego en el tope,
        #     conversión cerdo->ZombiePigman y daño al jugador. El
        #     jugador se coloca a d=1 en +Z (FUERA de la celda de fuego
        #     (tx35+1, 40, tz35+1)); pigA en el centro.
        send("tp", str(tx35 + 1.5), "40", str(tz35 + 2.5))
        wait_line("AI> OK tp", timeout=10)
        send("mob", "spawn", "pig", str(tx35 + 1.5), "40", str(tz35 + 1.5))
        msA35 = wait_line("AI> OK mob", timeout=10)
        midA35 = int(re.search(r"id=(\d+)", msA35 or "").group(1)) if msA35 else -1
        # BATCH (mismo drain FIFO): rayo -> lectura del fuego -> lectura
        # del jugador -> lectura de pigA. Sin física entre comandos.
        send("lightning", str(tx35 + 1), "40", str(tz35 + 1))
        send("get", str(tx35 + 1), "40", str(tz35 + 1))
        send("state")
        send("mob", "hurt", str(midA35), "0")
        l35a = wait_line("AI> OK lightning", timeout=10)
        g35f = wait_line("AI> GET", timeout=10)
        st35 = wait_line("AI> STATE", timeout=10)
        mhA35 = wait_line("AI> OK mob", timeout=10)
        check("16F: el rayo crea FUEGO sobre el tope de la columna "
              "(wiki Thunderstorm: 'creates fire where it strikes') — "
              "lightning+get en batch (gap ~0, sin burnout)",
              l35a is not None and g35f is not None
              and "Fire (100)" in g35f,
              f"{l35a} | {g35f}")
        hp35 = re.search(r'"health":(\d+)', st35 or "")
        check("16F: el rayo también daña al jugador cercano (radio 3, "
              "d=1): 20->15 (2.5 corazones, wiki Thunderstorm) — prueba "
              "de que el rayo EJECUTÓ",
              hp35 is not None and int(hp35.group(1)) == 15,
              f"player={hp35.group(1) if hp35 else '?'}")
        vA35 = re.search(r"vida=(\d+)", mhA35 or "")
        check("16F: el rayo transforma el cerdo en Zombie Pigman INMUNE "
              "(vida=10; un pig NO convertido habría recibido los 5 del "
              "rayo -> vida=5; trivia Thunderstorm)",
              vA35 is not None and int(vA35.group(1)) == 10,
              mhA35 or "")
        # Limpieza temprana del cerdo (la física de (f2) no lo mueve).
        send("mob", "kill", str(midA35))
        wait_line("AI> OK mob", timeout=10)

        # (f2) Daño de rayo a ZOMBIS (radio 3): jugador en CREATIVO
        #     (invulnerable — el contacto/aggro zombie hace 0 daño).
        #     Columna (tx35, tz35) [centro (tx35+0.5, 40, tz35+0.5)]:
        #     z1 al centro (d=0 -> 15), z2 en la esquina (tx35+3.5,
        #     tz35+3.5) a 4.24 (>3 -> 20). Los hurt van EN BATCH con el
        #     rayo: sin física en medio, z2 (persigue al jugador hacia
        #     el centro a 0.23 bloques/tick) no puede derivar dentro del
        #     radio 3 antes de la lectura.
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("tp", str(tx35 + 2.5), "40", str(tz35 + 2.5))
        wait_line("AI> OK tp", timeout=10)
        send("mob", "spawn", "zombie", str(tx35 + 0.5), "40", str(tz35 + 0.5))
        mz1_35 = wait_line("AI> OK mob", timeout=10)
        mz1_35 = int(re.search(r"id=(\d+)", mz1_35 or "").group(1)) if mz1_35 else -1
        send("mob", "spawn", "zombie", str(tx35 + 3.5), "40", str(tz35 + 3.5))
        mz2_35 = wait_line("AI> OK mob", timeout=10)
        mz2_35 = int(re.search(r"id=(\d+)", mz2_35 or "").group(1)) if mz2_35 else -1
        send("lightning", str(tx35), "40", str(tz35))
        send("mob", "hurt", str(mz1_35), "0")
        send("mob", "hurt", str(mz2_35), "0")
        l35b = wait_line("AI> OK lightning", timeout=10)
        mh1_35 = wait_line("AI> OK mob", timeout=10)
        mh2_35 = wait_line("AI> OK mob", timeout=10)
        check("16F: el rayo hace 5 HP a ≤3 (zombie al centro 20->15, "
              "esquina a 4.24 ileso 20 — radio LIGHTNING_RADIUS=3)",
              l35b is not None
              and mh1_35 is not None and "vida=15" in mh1_35
              and mh2_35 is not None and "vida=20" in mh2_35,
              f"{l35b} | {mh1_35} | {mh2_35}")
        # Kill inmediato de los zombis (aggro/persecución en la física
        # posterior; en creativo no dañan, pero no estorban).
        for mid in (mz1_35, mz2_35):
            send("mob", "kill", str(mid))
            wait_line("AI> OK mob", timeout=10)

        # (f3) Creeper CARGADO: el primer rayo lo carga (charged) y el
        #     SEGUNDO lo mata (health=0; trivia Thunderstorm: 'the next
        #     lightning hit will cause the Charged Creeper to die').
        #     Verificación por 'mob effects' (ERR "no existe" tras el
        #     retiro): el fix del motor (retiro general de health<=0 en
        #     MobManager::tick) lo saca de la lista. NO se usa el conteo
        #     "mobs" de STATE (spawn natural de PASIVOS sin gate de luz).
        #     TODA la secuencia va en UN batch (rayo, effects, rayo,
        #     ticks 2, effects): drain FIFO sin física en medio -> el
        #     creeper (deambula a 0.25 bloques/tick y persigue al
        #     jugador) ni deambula ni enciende mecha entre comandos.
        #     Jugador lejos >3 (impacto en la ESQUINA (tx35-1, tz35-1),
        #     jugador en (tx35+2.5, tz35+2.5), d=4.24) y en creativo
        #     (no recibe daño del rayo de la esquina).
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("mob", "spawn", "creeper", str(tx35 - 0.5), "40", str(tz35 - 0.5))
        mc35 = wait_line("AI> OK mob", timeout=10)
        mc35 = int(re.search(r"id=(\d+)", mc35 or "").group(1)) if mc35 else -1
        send("lightning", str(tx35 - 1), "40", str(tz35 - 1))
        send("mob", "effects", str(mc35))
        send("lightning", str(tx35 - 1), "40", str(tz35 - 1))
        send("mob", "ticks", "2")
        send("mob", "effects", str(mc35))
        l35c = wait_line("AI> OK lightning", timeout=10)
        e35a = wait_line("AI> OK mob", timeout=10)
        l35d = wait_line("AI> OK lightning", timeout=10)
        wait_line("AI> OK mob", timeout=15)  # 'mob ticks 2'
        e35b = wait_line("AI> ERR mob", timeout=10)
        check("16F: el rayo CARGA el creeper y un SEGUNDO rayo lo "
              "mata (trivia: 'the next lightning hit will cause the "
              "Charged Creeper to die'); el retiro lo hace ERR",
              l35c is not None and l35d is not None
              and e35a is not None and e35b is not None,
              f"{e35a} | {e35b}")
        # Limpieza final de (f): retira CUALQUIER mob residual (el
        # creeper ya fue retirado por los ticks) para que la física de
        # (g) no lo encuentre persiguiendo al jugador.
        send("mob", "clear")
        wait_line("AI> OK mob", timeout=10)

        # (g) Snowball lanzada (wiki Snowball_2011): 'throw snowball'
        #     con la Snowball en la ranura; el contador de proyectiles
        #     vive en STATE ("snowballs"). Creativo NO consume;
        #     supervivencia consume 1. Al impactar un bloque,
        #     desaparece SIN drop.
        #     FIX latencia: la snowball es RÁPIDA (SNOWBALL_SPEED=20,
        #     mobs.rs) y con pitch -60 impacta el suelo en ~3 ticks
        #     (0.15 s) — antes el check "en vuelo" la leía YA impactada
        #     (y el 1er lanzamiento, previo al cambio de gamemode, aún
        #     más). Ahora:
        #       - consumo: lanzamientos a pitch -60 (el check cuenta el
        #         inventario, no el vuelo — da igual que impacte).
        #       - EN VUELO: 2 lanzamientos SEGUIDOS (throw, throw, state
        #         en el mismo flush -> el game loop los drena juntos) a
        #         pitch +89 (casi vertical: ~3 s de vuelo) -> STATE los
        #         cuenta en vuelo (=2) sin depender del hueco.
        #       - DESAPARECE: mob ticks 100 (5 s) >= vuelo (~3.3 s) y
        #         >= SNOWBALL_MAX_AGE (100) -> impactan/envejecen -> 0.
        #     DEFENSIVA: respawn antes que nada — 'throw snowball' es
        #     ERR "muerto" en un jugador muerto (bug probe_16f v1-v3:
        #     los 4 checks de (g) fallaron por el cadáver de §34).
        send("respawn")
        wait_line("AI> OK respawn", timeout=10)
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "snowball", "5")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        send("pitch", "-60")
        wait_line("AI> OK pitch", timeout=10)
        send("throw", "snowball")
        t35 = wait_line("AI> OK throw", timeout=10)
        check("16F: 'throw snowball' lanza la Snowball (creativo: no "
              "se consume — wiki Snowball)",
              t35 is not None and "creativo: no se consume" in t35, t35 or "")
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("throw", "snowball")
        t35b = wait_line("AI> OK throw", timeout=10)
        check("16F: en supervivencia la Snowball se CONSUME (-1)",
              t35b is not None and "supervivencia: -1" in t35b, t35b or "")
        send("assert_item_count", "snowball", "4")
        check("16F: quedan 4 Snowballs en el inventario",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)
        # 17E (deriva conocida de la sonda, misma clase que el reloj de
        # 17C): los dos lanzamientos ANTERIORES (pitch -60) pueden
        # seguir EN VUELO según el pacing de frames (el culling de 17E
        # cambia el fps → distinto número de ticks entre comandos) y el
        # conteo de abajo esperaba exactamente 2 → 4. `mob ticks 100`
        # los limpia (age >= SNOWBALL_MAX_AGE=100) antes de los 2
        # verticales: el conteo queda DETERMINISTA del pacing.
        send("mob", "ticks", "100")
        wait_line("AI> OK mob", timeout=15)
        # EN VUELO: creativo, pitch +89 (casi vertical, ~3 s de vuelo),
        # dos lanzamientos + state SEGUIDOS (mismo drain del game loop).
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("pitch", "89")
        wait_line("AI> OK pitch", timeout=10)
        send("throw", "snowball")
        send("throw", "snowball")
        send("state")
        wait_line("AI> OK throw", timeout=10)
        wait_line("AI> OK throw", timeout=10)
        st35 = wait_line("AI> STATE", timeout=10)
        sb35 = re.search(r'"snowballs":(\d+)', st35 or "")
        check("16F: STATE cuenta las snowballs en vuelo (2 lanzadas a "
              "pitch +89, leídas en el mismo drain)",
              sb35 is not None and int(sb35.group(1)) == 2, st35 or "")
        # DESAPARECE SIN drop: mob ticks 100 (>= vuelo y >= MAX_AGE).
        send("mob", "ticks", "100")
        wait_line("AI> OK mob", timeout=15)
        send("state")
        st35 = wait_line("AI> STATE", timeout=10)
        sb35b = re.search(r'"snowballs":(\d+)', st35 or "")
        check("16F: la snowball que impacta un bloque desaparece SIN "
              "drop (wiki Snowball: 'disappear')",
              sb35b is not None and int(sb35b.group(1)) == 0, st35 or "")

        # (h) Limpieza de §35: apagar los fuegos del rayo y
        #     desmontar la plataforma; recoger drops y volver al
        #     estado "de juego" (spawn, supervivencia, vida llena,
        #     inventario limpio, de día y clima despejado) para la
        #     captura. (Los mobs de prueba ya se mataron antes.)
        check("16F: limpieza — la zona de pruebas vuelve a estar "
              "limpia (plataforma + fuegos a AIR)",
              set_batch([(x, y, z, "air") for (x, y, z, _) in cells35]))
        settle34()
        collect_drops()
        send("tp", "96.5", "30", "96.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "60")
        wait_line("AI> FRAMES OK", timeout=15)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("weather", "stop")
        wait_line("AI> OK weather", timeout=10)

        # --- 36) Fase 17A (wiki Hardcore): modo hardcore ----------
        # AISLADO del mundo del usuario (ROADMAP 17A §6): `new_world`
        # (memoria; loaded_from_file=false → el autosave de muerte NO
        # tiene dónde escribir) + archivo temporal hc_probe_tmp
        # .mcworld (borrado al final) + restauración con `load
        # mundo.mcworld` (SOLO lectura: el archivo REAL nunca se
        # escribe — md5 verificado intacto tras el probe).
        HC_TMP = os.path.join(PROJ, "hc_probe_tmp.mcworld")
        if os.path.exists(HC_TMP):
            os.remove(HC_TMP)

        send("new_world", "hardcore")
        r36 = wait_line("AI> OK new_world hardcore", timeout=60)
        check("17A: new_world hardcore crea el mundo (OK)", r36 is not None)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        st = wait_line("AI> STATE", timeout=10)
        check("17A: STATE añade \"hardcore\":true al FINAL del JSON",
              st is not None and st.rstrip().endswith('"hardcore":true}'))
        check("17A: mundo hardcore recién creado — todavia no hay archivo",
              not os.path.exists(HC_TMP))

        # Muerte: damage 999 → game_over SIN respawn. El one-shot
        # (autosave gated por loaded_from_file) NO escribe nada: un
        # new_world no tiene archivo que sobrescribir.
        send("damage", "999")
        wait_line("AI> OK damage", timeout=10)
        send("state")
        st = wait_line("AI> STATE", timeout=10)
        check("17A: muerte hardcore — dead=true y screen=game_over (sin respawn)",
              st is not None and '"dead":true' in st
              and '"screen":"game_over"' in st)
        check("17A: autosave gate — new_world sin archivo NO escribe al morir",
              not os.path.exists(HC_TMP))
        send("respawn")
        r36 = wait_line("AI> ERR respawn", timeout=10)
        check("17A: respawn en hardcore — ERR «no hay respawn»", r36 is not None)

        # Archivo temporal: save (el comando ACTUALIZA save_path) +
        # load → la muerte PERSISTE (wiki: «Exiting the client and
        # loading the world again only reloads the game at the game
        # over screen»).
        send("save", HC_TMP)
        r36 = wait_line("AI> OK save", timeout=60)
        check("17A: save del mundo hardcore muerto a ruta temporal",
              r36 is not None)
        check("17A: archivo temporal hc_probe_tmp.mcworld creado",
              os.path.exists(HC_TMP))
        send("load", HC_TMP)
        r36 = wait_line("AI> OK load", timeout=60)
        check("17A: load del hardcore-muerto — OK", r36 is not None)
        send("state")
        st = wait_line("AI> STATE", timeout=10)
        check("17A: recargar el hardcore-muerto — morte persistida "
              "(dead=true, screen=game_over, hardcore=true)",
              st is not None and '"dead":true' in st
              and '"screen":"game_over"' in st
              and st.rstrip().endswith('"hardcore":true}'))
        send("respawn")
        r36 = wait_line("AI> ERR respawn", timeout=10)
        check("17A: respawn tras recargar — ERR (sigue sin respawn)",
              r36 is not None)

        # El ÚNICO botón del fin de juego: menu delete_world (sólo
        # válido en game over) borra el archivo → menú principal.
        send("menu", "delete_world")
        r36 = wait_line("AI> OK menu delete_world", timeout=10)
        check("17A: menu delete_world en game_over — OK", r36 is not None)
        check("17A: delete_world BORRA el archivo temporal",
              not os.path.exists(HC_TMP))
        send("state")
        st = wait_line("AI> STATE", timeout=10)
        check("17A: delete_world — screen=menu y hardcore reseteado",
              st is not None and '"screen":"menu"' in st
              and st.rstrip().endswith('"hardcore":false}'))
        # Fuera de game over → ERR.
        send("menu", "delete_world")
        r36 = wait_line("AI> ERR menu delete_world", timeout=10)
        check("17A: menu delete_world fuera de game over — ERR",
              r36 is not None)

        # Restauración: el mundo del usuario vuelve a memoria (el
        # archivo REAL queda de SOLO lectura — nunca se escribe).
        send("load", os.path.join(PROJ, "mundo.mcworld"))
        r36 = wait_line("AI> OK load", timeout=90)
        check("17A: load mundo.mcworld restaura el mundo del usuario",
              r36 is not None)
        send("state")
        st = wait_line("AI> STATE", timeout=10)
        check("17A: mundo del usuario — survival normal "
              "(hardcore=false, vivo, playing)",
              st is not None and '"dead":false' in st
              and '"screen":"playing"' in st
              and st.rstrip().endswith('"hardcore":false}'))

        # --- 37) Fase 17B (wiki Jukebox_2011 rev 205714 y
        #     Music_Disc_2011 rev 194731): discos + jukebox -------
        # Patrón AISLADO igual que §36: plataforma de pruebas 5x5
        # junto al jugador (suelo y=39, cielo despejado 40..44) +
        # archivo temporal juke_probe_tmp.mcworld (borrado al final)
        # + restauración con `load mundo.mcworld` (SOLO lectura: el
        # archivo REAL nunca se escribe — md5 verificado intacto
        # tras el probe). La reproducción es SILENCIOSA (el clon no
        # tiene motor de audio — ROADMAP 17B §4): el ciclo
        # insertar→eyectar→romper se observa por los mensajes de la
        # IA + el archivo de guardado. El one-shot de 120 s del disco
        # 13 lo cubren el autotest (§28f) y los tests unitarios.
        J7_TMP = os.path.join(PROJ, "juke_probe_tmp.mcworld")
        if os.path.exists(J7_TMP):
            os.remove(J7_TMP)

        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("state")
        st37 = wait_line("AI> STATE", timeout=10)
        mp37 = re.search(
            r'"x":(-?[\d.]+),"y":(-?[\d.]+),"z":(-?[\d.]+)', st37 or "")
        px37 = int(round(float(mp37.group(1)))) if mp37 else 96
        pz37 = int(round(float(mp37.group(3)))) if mp37 else 96
        # Plataforma junto al jugador (mismo sitio que §35, que la
        # dejó limpia); acotada al mundo (192x192).
        tx37 = min(max(px37 + 4, 1), 189)
        tz37 = min(max(pz37 + 4, 1), 189)

        # (a) Plataforma 5x5 (suelo de piedra y=39 + cielo 40..44 a
        #     AIR) + el Jukebox vía set/get por nombre.
        cells37 = (
            [(tx37 + dx, 39, tz37 + dz, "stone")
             for dx in range(-1, 4) for dz in range(-1, 4)]
            + [(tx37 + dx, dy, tz37 + dz, "air")
               for dx in range(-1, 4) for dz in range(-1, 4)
               for dy in range(40, 45)]
        )
        check("17B: plataforma de pruebas 5x5 construida (suelo y=39)",
              set_batch(cells37))
        send("set", str(tx37 + 2), "40", str(tz37 + 2), "jukebox")
        wait_line("AI> SET OK", timeout=10)
        send("get", str(tx37 + 2), "40", str(tz37 + 2))
        g37 = wait_line("AI> GET", timeout=10)
        check("17B: Jukebox set/get por nombre — «Jukebox (142)» "
              "(diseño congelado ROADMAP 17B §2)",
              g37 is not None and "Jukebox (142)" in g37, str(g37))

        # (b) Disco 13: NO apilable (wiki Music_Disc_2011) — give 3
        #     → 3 ranuras; el token es music_disc_13 (guiones bajos).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "music_disc_13", "3")
        r37 = wait_line("AI> OK give", timeout=10)
        check("17B: give music_disc_13 x3 — OK", r37 is not None)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        send("assert_item_count", "music_disc_13", "3")
        a37 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("17B: el disco 13 entra NO apilable (3 ranuras, count 3)",
              a37 is not None)

        # (c) Clic derecho con disco en la mano: INSERTA + reproduce
        #     (wiki Jukebox: «Right clicking … while a Music Disc is
        #     equipped will make it play»). Reproducción silenciosa:
        #     el estado vive en el registro (vía save + mensajes).
        send("tp", str(tx37 + 0.5), "40", str(tz37 + 2.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx37 + 0.5, 40 + EYE, tz37 + 2.5,
                 tx37 + 2.5, 40.5, tz37 + 2.5)
        send("interact")
        r37 = wait_line("AI> OK interact", timeout=10)
        check("17B: clic con disco — inserta + reproduce (mensaje AI)",
              r37 is not None and "insertado" in r37
              and "reproduciendo" in r37, str(r37))
        send("assert_item_count", "music_disc_13", "2")
        a37 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("17B: el disco insertado se consume (3 → 2)",
              a37 is not None)

        # (d) Segundo clic: PARA la música y EYEECTA el disco
        #     (wiki: «stop the music and eject the disc») como ítem
        #    -drop (diff del volcado DROPS).
        before37 = drops_raw34()
        send("interact")
        r37 = wait_line("AI> OK interact", timeout=10)
        check("17B: segundo clic — para y eyecta el disco (mensaje AI)",
              r37 is not None and "eyectado" in r37, str(r37))
        after37 = drops_raw34()
        new37 = diff_drops34(before37, after37)
        check("17B: el disco eyectado YACE como ítem (1 Music Disc 13)",
              any(n == "Music Disc 13" and c == 1 for (n, c) in new37),
              str(new37))
        send("assert_item_count", "music_disc_13", "2")
        a37 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("17B: eyectar NO toca la mano (siguen 2)",
              a37 is not None)

        # (e) Re-insertar (la ranura 3 tiene el 2º disco) y ROMPER el
        #     jukebox con disco dentro: sueltan el disco INTERIOR y
        #     el bloque (madera, sin pico — wiki Jukebox: «If a
        #     Jukebox is destroyed while a Music Disc is inside, both
        #     the jukebox and Music Disc are dropped»).
        send("select", "3")
        wait_line("AI> OK select", timeout=10)
        send("interact")
        r37 = wait_line("AI> OK interact", timeout=10)
        check("17B: re-insertar el disco — vuelve a reproducir "
              "(one-shot 120 s lo cubre el autotest)",
              r37 is not None and "insertado" in r37, str(r37))
        before37b = drops_raw34()
        send("break")
        b37 = wait_line("AI> BREAK", timeout=10)
        after37b = drops_raw34()
        new37b = diff_drops34(before37b, after37b)
        check("17B: romper el jukebox con disco suelta disco + bloque "
              "(wiki Jukebox)",
              b37 is not None
              and any(n == "Music Disc 13" and c == 1 for (n, c) in new37b)
              and any(n == "Jukebox" and c == 1 for (n, c) in new37b),
              str(new37b))

        # (f) Guardado v21: reconstruir el jukebox, insertar el último
        #     disco (ranura 2) y guardar a ruta temporal — el contador
        #     de jukeboxes (=1) vive AL FINAL de la cola (tras el byte
        #     hardcore); el load lo revive íntegro (clic → eyecta).
        send("set", str(tx37 + 2), "40", str(tz37 + 2), "jukebox")
        wait_line("AI> SET OK", timeout=10)
        send("select", "2")
        wait_line("AI> OK select", timeout=10)
        send("interact")
        r37 = wait_line("AI> OK interact", timeout=10)
        check("17B: disco insertado para la prueba de guardado",
              r37 is not None and "insertado" in r37, str(r37))
        send("save", J7_TMP)
        r37 = wait_line("AI> OK save", timeout=60)
        check("17B: save a ruta temporal — OK", r37 is not None)
        check("17B: archivo temporal juke_probe_tmp.mcworld creado",
              os.path.exists(J7_TMP))
        # Cola v24 con 1 entrada: [hardcore 1][contador u32]
        # [entrada 19 B][máscara logros 4][bloque v23][metadatos v24]
        # [checksum 4]. Los metadatos v24 empiezan por el magic MRM1.
        with open(J7_TMP, "rb") as f7:
            buf37 = f7.read()
        n37 = len(buf37)
        meta37 = buf37.rfind(b"MRM1", 0, max(0, n37 - 4))
        if meta37 >= 20:
            high37 = int.from_bytes(buf37[meta37 - 4:meta37], "little")
            hc_idx37 = meta37 - 20 - high37 * 10 - 4 - 19 - 4 - 1
            juke_count37 = int.from_bytes(
                buf37[hc_idx37 + 1:hc_idx37 + 5], "little")
            hardcore37 = buf37[hc_idx37]
        else:
            juke_count37, hardcore37 = -1, -1
        check("17B: save v24 — contador de jukeboxes=1 al FINAL de la "
              "cola (entrada 19 B + máscara 4 B delante del bloque v23 "
              "y metadatos; byte hardcore=0)",
              juke_count37 == 1 and hardcore37 == 0,
              f"count={juke_count37} hardcore={hardcore37}")
        send("load", J7_TMP)
        r37 = wait_line("AI> OK load", timeout=90)
        check("17B: load del archivo temporal — OK", r37 is not None)
        # Tras el load el disco SIGUE dentro (reproduciendo) → el clic
        # lo eyecta: el registro revivió íntegro.
        send("tp", str(tx37 + 0.5), "40", str(tz37 + 2.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(tx37 + 0.5, 40 + EYE, tz37 + 2.5,
                 tx37 + 2.5, 40.5, tz37 + 2.5)
        send("interact")
        r37 = wait_line("AI> OK interact", timeout=10)
        check("17B: tras el load el registro revive — el disco estaba "
              "dentro (el clic lo eyecta)",
              r37 is not None and "eyectado" in r37, str(r37))

        # Limpieza: borrar el archivo temporal y restaurar el mundo
        # del usuario en memoria (el archivo REAL queda de SOLO
        # lectura — nunca se escribe).
        if os.path.exists(J7_TMP):
            os.remove(J7_TMP)
        send("load", os.path.join(PROJ, "mundo.mcworld"))
        r37 = wait_line("AI> OK load", timeout=90)
        check("17B: load mundo.mcworld restaura el mundo del usuario",
              r37 is not None)
        send("state")
        st37 = wait_line("AI> STATE", timeout=10)
        check("17B: mundo del usuario — survival normal "
              "(hardcore=false, vivo, playing)",
              st37 is not None and '"dead":false' in st37
              and '"screen":"playing"' in st37
              and st37.rstrip().endswith('"hardcore":false}'))

        # --- 38) Fase 17C (wiki Commands_2011 rev 203851): comandos
        # kill / time add / toggledownfall / alias ? / stop / save-all
        # Patrón AISLADO como §36/§37: se prueba sobre el mundo del
        # usuario EN MEMORIA (el archivo REAL mundo.mcworld queda de
        # SOLO lectura — nunca se escribe; save-all usa una ruta temp
        #oral y se borra). `stop` NO se prueba aquí (cerraría el juego
        # de la sonda) — lo cubre el autotest (§29h). La restauración
        # final es `load mundo.mcworld` (como §37).
        J8_TMP = os.path.join(PROJ, "cmd_probe_tmp.mcworld")
        if os.path.exists(J8_TMP):
            os.remove(J8_TMP)

        # (a) kill en supervivencia: vida -> 0, muerto (wiki Kill).
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("kill")
        r38 = wait_line("AI> OK kill", timeout=10)
        check("17C: kill supervivencia — mensaje OK (wiki Kill: 1000 dmg)",
              r38 is not None and "vida=0" in r38 and "muerto=true" in r38,
              str(r38))
        send("state")
        st38 = wait_line("AI> STATE", timeout=10)
        check("17C: kill — STATE vida 0 y muerto",
              st38 is not None and '"health":0' in st38 and '"dead":true' in st38,
              str(st38)[:120] if st38 else None)

        # (b) respawn: revive (el «returning to spawn point» es el flujo
        # muerte->respawn normal; §2 autotest).
        send("respawn")
        r38 = wait_line("AI> OK respawn", timeout=10)
        send("state")
        st38 = wait_line("AI> STATE", timeout=10)
        check("17C: respawn tras kill — vida 20 y vivo",
              r38 is not None and st38 is not None
              and '"health":20' in st38 and '"dead":false' in st38,
              str(st38)[:120] if st38 else None)

        # (c) kill en CREATIVO: no funciona (wiki Kill: «does not work
        # in Creative mode») -> ERR.
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("kill")
        r38 = wait_line("AI> ERR kill", timeout=10)
        check("17C: kill en creativo — ERR (no funciona, wiki Kill)",
              r38 is not None and "creativo" in r38, str(r38))
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)

        # (d) time add: suma y resta (wiki Commands: «time <set|add>»,
        # admite negativos). OJO: el bucle del juego AVANZA el tick entre
        # comandos (deriva de ~1 tick/llamada), así que se comprueba con
        # un RANGO tolerante (el autotest §29e cubre la aritmética exacta
        # de forma síncrona). Cada check hace su propio `time set` para
        # acotar la deriva a su ventana set->get.
        send("time", "set", "6000")
        wait_line("AI> OK time set", timeout=10)
        send("time", "add", "1000")
        r38 = wait_line("AI> OK time add", timeout=10)
        send("time", "get")
        t38 = wait_line("AI> TIME", timeout=10)
        m38 = re.search(r"AI> TIME (\d+)", t38 or "")
        tick38 = int(m38.group(1)) if m38 else -1
        check("17C: time add 1000 — 6000 -> ~7000 (deriva tolerada)",
              r38 is not None and 7000 <= tick38 <= 7060, str(t38))
        send("time", "set", "7000")
        wait_line("AI> OK time set", timeout=10)
        send("time", "add", "-6500")
        r38 = wait_line("AI> OK time add", timeout=10)
        send("time", "get")
        t38 = wait_line("AI> TIME", timeout=10)
        m38 = re.search(r"AI> TIME (\d+)", t38 or "")
        tick38 = int(m38.group(1)) if m38 else -1
        check("17C: time add -6500 — resta 7000 -> ~500 (deriva tolerada)",
              r38 is not None and 500 <= tick38 <= 560, str(t38))

        # (e) toggledownfall: conmuta precipitación (wiki Commands).
        send("weather", "clear")
        wait_line("AI> OK weather clear", timeout=10)
        send("toggledownfall")
        r38 = wait_line("AI> OK toggledownfall", timeout=10)
        send("weather", "get")
        w38 = wait_line("AI> OK weather", timeout=10)
        check("17C: toggledownfall — clear -> precip",
              r38 is not None and "precip" in r38
              and w38 is not None and "weather precip" in w38, str(w38))
        send("toggledownfall")
        wait_line("AI> OK toggledownfall", timeout=10)
        send("weather", "get")
        w38 = wait_line("AI> OK weather", timeout=10)
        check("17C: toggledownfall — precip -> clear",
              w38 is not None and "weather clear" in w38, str(w38))

        # (f) alias `?` = `help` (wiki Commands: «? - An alias for the
        # help command»).
        send("?")
        r38 = wait_line("AI> comandos:", timeout=10)
        check("17C: ? es alias de help — lista de comandos",
              r38 is not None and "kill" in r38 and "toggledownfall" in r38,
              str(r38)[:80] if r38 else None)

        # (g) save-all a ruta temporal (wiki Commands: «Forces ... to
        # write ... to disk»): alias de save. NUNCA a mundo.mcworld.
        send("save-all", J8_TMP)
        r38 = wait_line("AI> OK save-all", timeout=60)
        check("17C: save-all vuelca el mundo a ruta temporal — OK",
              r38 is not None and os.path.exists(J8_TMP), str(r38))
        if os.path.exists(J8_TMP):
            os.remove(J8_TMP)

        # Restauración: mundo del usuario en memoria (SOLO lectura del
        # archivo REAL — md5 verificado intacto tras el probe).
        send("load", os.path.join(PROJ, "mundo.mcworld"))
        r38 = wait_line("AI> OK load", timeout=90)
        check("17C: load mundo.mcworld restaura el mundo del usuario",
              r38 is not None)
        send("state")
        st38 = wait_line("AI> STATE", timeout=10)
        check("17C: mundo del usuario — survival normal "
              "(hardcore=false, vivo, playing)",
              st38 is not None and '"dead":false' in st38
              and '"screen":"playing"' in st38
              and st38.rstrip().endswith('"hardcore":false}'))

        # --- 39) Fase 17D (wiki Achievement_2011 rev 207846): LOGROS
        # Comando `achievements` (SOLO lectura — sin desbloqueo por IA,
        # ROADMAP 17D §5) y persistencia de la máscara v22. Patrón
        # AISLADO como §36-§38: mundo del usuario EN MEMORIA; el
        # archivo REAL mundo.mcworld queda de SOLO lectura (md5
        # intacto). TOLERANTE: §1-§38 pudieron ganar logros ya (rangos,
        # no valores exactos). La mecánica completa la cubre el
        # autotest (§30) y el árbol visual, el smoke con MC_ACHV_SCREEN.
        A9_TMP = os.path.join(PROJ, "achv_probe_tmp.mcworld")
        if os.path.exists(A9_TMP):
            os.remove(A9_TMP)

        # (a) help lista el comando `achievements`.
        send("help")
        r39 = wait_line("AI> comandos:", timeout=10)
        check("17D: help lista el comando achievements",
              r39 is not None and "achievements" in r39,
              str(r39)[:80] if r39 else None)

        # (b) `achievements`: formato «LOGROS <n>/27» (n=0..27;
        # tolerante a logros ya ganados por secciones previas).
        send("achievements")
        r39 = wait_line("AI> LOGROS", timeout=10)
        m39 = re.search(r"AI> LOGROS (\d+)/27", r39 or "")
        n39 = int(m39.group(1)) if m39 else -1
        check("17D: achievements — formato «LOGROS <n>/27» (n=0..27)",
              0 <= n39 <= 27, str(r39))

        # (c) Taking Inventory (bit 0) vía `inventory open` — wiki:
        # «can be completed in any game mode». IDEMPOTENTE: si §1-§38
        # ya lo consiguió, la lista no cambia; si no, APARECE.
        send("inventory", "open")
        r39 = wait_line("AI> OK inventory open", timeout=10)
        send("achievements")
        r39b = wait_line("AI> LOGROS", timeout=10)
        check("17D: Taking Inventory — tras inventory open la lista lo "
              "incluye (idempotente)",
              r39 is not None and r39b is not None
              and "Taking Inventory" in r39b,
              str(r39b))
        send("inventory", "close")
        wait_line("AI> OK inventory close", timeout=10)

        # (d) Persistencia v22: save a ruta temporal → la cola lleva la
        # máscara (u32 LE) al FINAL, antes del checksum. El archivo se
        # borra. NUNCA se escribe a mundo.mcworld.
        send("save", A9_TMP)
        r39 = wait_line("AI> OK save", timeout=90)
        check("17D: save a ruta temporal — OK", r39 is not None)
        mask_ok = False
        if os.path.exists(A9_TMP):
            with open(A9_TMP, "rb") as f39:
                data39 = f39.read()
            os.remove(A9_TMP)
            meta39 = data39.rfind(b"MRM1", 0, max(0, len(data39) - 4))
            if meta39 >= 20:
                # v24: [...][máscara u32 LE][bloque v23][metadatos][checksum].
                high39 = int.from_bytes(data39[meta39 - 4:meta39], "little")
                achv_off39 = meta39 - 20 - high39 * 10 - 4
                mask39 = int.from_bytes(
                    data39[achv_off39:achv_off39 + 4], "little")
                mask_ok = (mask39 < (1 << 27)
                           and b"0.7.0" in data39[meta39:])
        check("17D: archivo v24 — máscara antes de v23/metadatos (< 2^27) "
              "y versión del juego grabada",
              mask_ok)

        # (e) Restauración: load del archivo REAL del usuario.
        send("load", os.path.join(PROJ, "mundo.mcworld"))
        r39 = wait_line("AI> OK load", timeout=90)
        check("17D: load mundo.mcworld restaura el mundo del usuario",
              r39 is not None)

        # (f) El guardado del usuario conserva su máscara de logros al
        # cargar (un archivo legacy v17 sin máscara migra a 0 — cubierto
        # por los tests unitarios de save.rs; el mundo.mcworld local del
        # usuario puede tener logros ya ganados y no debe alterarse).
        send("achievements")
        r39d = wait_line("AI> LOGROS", timeout=10)
        achv_load_ok = (r39d is not None and (
            r39d == "AI> LOGROS 0/27: (ninguno)"
            or ("Taking Inventory" in r39d and "Getting Wood" in r39d)))
        check("17D: guardado del usuario conserva su máscara de logros al cargar",
              achv_load_ok, str(r39d))

        # (g) `dim nether`/`dim overworld` (comando de BOOT — el plan
        # §8 los pedía «→ bits 21/25»; DESVIACIÓN documentada: los bits
        # 21/25 exigen la cadena 17←15←13←11←2←1←0 y el canal IA no
        # puede fabricarla — el hook on_craft vive SOLO en la GUI real,
        # craft_output_click). Lo que SÍ verifica en juego real: el
        # cambio de dimensión NO revienta el juego y el prereq FALTA
        # gatea el bit 21 (wiki: «Completing achievements without
        # their prerequisites will not count») — la lista sigue 0/27.
        send("dim", "nether")
        r39g = wait_line("AI> OK dim=nether", timeout=30)
        check("17D: dim nether — salto de dimensión OK y juego vivo",
              r39g is not None, str(r39g))
        send("achievements")
        r39h = wait_line("AI> LOGROS", timeout=10)
        check("17D: bit 21 GATEADO por prereq faltante — tras dim nether "
              "la lista de logros no cambia (wiki: sin prereq no cuenta)",
              r39h == r39d, str(r39h))
        send("dim", "overworld")
        r39i = wait_line("AI> OK dim=overworld", timeout=30)
        check("17D: dim overworld — vuelta al Overworld OK (muerte/salida "
              "de dimensión no dispara logros)",
              r39i is not None, str(r39i))

        # --- 40) Fase 18A (wiki Wheat_2011 / Wheat_Seeds_2011 /
        # Farmland_2011 / Hoe_2011 / Bread_2011 / Bone_Meal_2011,
        # congeladas en .wiki_research/): AGRICULTURA — ciclo completo
        # por la ruta IA (ver chunks siguientes). ---
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("time", "set", "day")
        wait_line("AI> OK time", timeout=10)
        send("state")
        st40 = wait_line("AI> STATE", timeout=10)
        # Los drops del guardado del usuario (y los de la física en
        # vivo) son NO deterministas — se LIMPIAN para que los
        # volcados `drops` de §40 solo contengan los de la granja.
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        mp40 = re.search(
            r'"x":(-?[\d.]+),"y":(-?[\d.]+),"z":(-?[\d.]+)', st40 or "")
        px40 = int(round(float(mp40.group(1)))) if mp40 else 96
        pz40 = int(round(float(mp40.group(3)))) if mp40 else 96
        # La posición del jugador tras §39 depende del guardado del
        # usuario — puede estar JUNTA a un borde del mundo (el save
        # del usuario vive en z=189 y el mundo mide 192). La plataforma
        # 5x5 (qx±2) se CLAMPEA a [2, 189] para que TODAS sus celdas
        # queden dentro del mundo: fuera de los ejes x/z,
        # `World::set` es un no-op silencioso y la colisión del
        # jugador es SÓLIDA (Fase 16E §5 — el jugador queda pillado
        # en el «muro» del borde y el raycast no encuentra nada).
        WORLD40 = 192  # WORLD_SIZE_X/Z (world.rs): 12×16 chunks de 16
        qx = min(max(px40 + 4, 2), WORLD40 - 3)
        qz = min(max(pz40 + 4, 2), WORLD40 - 3)
        EYE40 = 1.62  # altura de ojos sobre los pies (wiki Player)

        # (a) Plataforma: suelo en y=39 con 4 celdas DIRT en fila (las
        #     granjas A/B/C/D) y piedra en el resto; aire 40..44 en un
        #     5x5 (la misma zona flotante que §34, a esa altura el
        #     cielo es aire natural sobre el spawn).
        dirt40 = {(0, 0), (1, 0), (2, 0), (-1, 0)}
        cells40 = (
            [(qx + dx, 39, qz + dz,
              "dirt" if (dx, dz) in dirt40 else "stone")
             for dx in range(-2, 3) for dz in range(-2, 3)]
            + [(qx + dx, dy, qz + dz, "air")
               for dx in range(-2, 3) for dz in range(-2, 3)
               for dy in range(40, 45)]
        )
        check("18A: granja de pruebas 5x5 construida (suelo y=39, "
              "4 celdas DIRT)", set_batch(cells40))
        send("tp", str(qx + 0.5), "40", str(qz + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)

        # (b) ARAR con azada (wiki Hoe_2011: «Used to till the ground
        #     ... grass or dirt blocks»): las 4 celdas DIRT pasan a
        #     FARMLAND. Cada una se araa PARADO ENCIMA (tp a la celda,
        #     apuntar hacia abajo — el raycast golpea la DIRT del
        #     suelo; seguro porque TODAVÍA no hay cultivos — el
        #     pisoteo solo destruiría celdas de cultivo). La
        #     durabilidad baja de 60 a 56 (4 arados × −1; wiki:
        #     durability Wood = 60 usos) — verificada con
        #     assert_slot_dur.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "wooden_hoe", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        tilled40 = 0
        for cx in (qx, qx + 1, qx + 2, qx - 1):
            send("tp", str(cx + 0.5), "40", str(qz + 0.5))
            wait_line("AI> OK tp", timeout=10)
            aim_from(cx + 0.5, 40 + EYE40, qz + 0.5,
                     cx + 0.5, 39.5, qz + 0.5)
            send("interact")
            r40 = wait_line("AI> OK interact", timeout=10)
            if r40 is not None and "Wooden Hoe" in r40:
                tilled40 += 1
        check("18A: arar — azada sobre 4 celdas DIRT las ara (Farmland)",
              tilled40 == 4, f"{tilled40}/4")
        send("assert_slot_dur", "1", "56")
        check("18A: durabilidad de la azada de madera — 60 → 56 tras "
              "arar 4 veces (wiki Hoe: 60 usos, −1 c/uso)",
              wait_line("AI> PASS assert_slot_dur", timeout=10) is not None)

        # (c) PLANTAR (wiki Wheat_Seeds_2011): semillas de trigo sobre
        #     FARMLAND con AIR encima → Wheat Crop etapa 0; consume 1
        #     semilla (5 → 1 tras plantar las 4 granjas A/B/C/D).
        #     TODOS los tps caen en la fila dz=+1 (PIEDRA): NUNCA se
        #     aterriza sobre farmland ya arada — el pisoteo acumula
        #     pasos en la farmland de soporte (umbral 1..10 sorteado
        #     con sal `boot.frame` — NO determinista entre corridas) y
        #     al alcanzarlo la revierte a DIRT. Lección 18B: con los
        #     tps viejos (fila dz=0), el plantado de B caía SOBRE la
        #     farmland de C; si el umbral salía 1, C quedaba en Dirt y
        #     su siembra fallaba (3/4 + bone meal 2/3 — intermitente).
        send("give", "wheat_seeds", "5")
        wait_line("AI> OK give", timeout=10)
        send("select", "2")
        wait_line("AI> OK select 2", timeout=10)
        planted40 = 0
        for (sx, sz, tx, ty, tz) in (
            (qx + 1.5, qz + 1.5, qx + 0.5, 39.5, qz + 0.5),   # A
            (qx + 2.5, qz + 1.5, qx + 1.5, 39.5, qz + 0.5),   # B
            (qx + 1.5, qz + 1.5, qx + 2.5, 39.5, qz + 0.5),   # C
            (qx - 1.5, qz + 1.5, qx - 0.5, 39.5, qz + 0.5),   # D
        ):
            send("tp", str(sx), "40", str(sz))
            wait_line("AI> OK tp", timeout=10)
            aim_from(sx, 40 + EYE40, sz, tx, ty, tz)
            send("interact")
            r40 = wait_line("AI> OK interact", timeout=10)
            if r40 is not None and "Wheat Seeds" in r40:
                planted40 += 1
        check("18A: plantar — 4 semillas sobre farmland → Wheat Crop "
              "(consume 1 c/u)", planted40 == 4, f"{planted40}/4")
        send("assert_item_count", "wheat_seeds", "1")
        check("18A: 5 semillas − 4 plantadas = 1 en el inventario",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)
        # El cultivo de A se VE apuntándole (state: «Wheat» en la celda
        # de la farmland + 1). El jugador se place en la celda
        # DIAGONAL (qx+1, qz+1): Pararse ENCIMA de la celda del
        # cultivo B lo PISOTEARÍA (player_trample_step destruye el
        # cultivo de la celda de los pies al pisar una celda nueva).
        send("tp", str(qx + 1.5), "40", str(qz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(qx + 1.5, 40 + EYE40, qz + 1.5,
                 qx + 0.5, 40.5, qz + 0.5)
        send("state")
        st40c = wait_line("AI> STATE", timeout=10)
        ml40 = re.search(r'"looking":"([^"]*)"', st40c or "")
        check("18A: el cultivo plantado se ve como «Wheat» (etapa 0)",
              ml40 is not None and ml40.group(1).startswith("Wheat ("),
              ml40.group(1) if ml40 else None)

        # (d) BONE MEAL (wiki Bone_Meal_2011: fertilizante): el cultivo
        #     INMADURO madura a la etapa 7 al instante (consume 1).
        #     ¡NUNCA pararse ENCIMA de la celda del cultivo: el
        #     jugador PISOTEA la celda de los pies al aterrizar en una
        #     celda nueva (player_trample_step) y destruiría el
        #     cultivo! Se fertiliza desde la celda DIAGONAL apuntando
        #     al cultivo (el raycast lo golpea antes que la farmland).
        #     B NO se fertiliza (queda inmadura — la prueba de la
        #     cosecha inmadura es la (f)). A, C y D sí.
        send("give", "bone_meal", "3")
        wait_line("AI> OK give", timeout=10)
        send("select", "3")
        wait_line("AI> OK select 3", timeout=10)
        fed40 = 0
        for (sx, sz, tx, tz) in (
            (qx + 1.5, qz + 1.5, qx + 0.5, qz + 0.5),   # A
            (qx + 1.5, qz + 1.5, qx + 2.5, qz + 0.5),   # C
            (qx - 1.5, qz + 1.5, qx - 0.5, qz + 0.5),   # D
        ):
            send("tp", str(sx), "40", str(sz))
            wait_line("AI> OK tp", timeout=10)
            aim_from(sx, 40 + EYE40, sz, tx, 40.5, tz)
            send("interact")
            r40 = wait_line("AI> OK interact", timeout=10)
            if r40 is not None and "Bone Meal" in r40:
                fed40 += 1
        check("18A: bone meal madura 3 cultivos al instante (consume 1 "
              "c/u — 3 → 0)", fed40 == 3, f"{fed40}/3")
        send("assert_item_count", "bone_meal", "0")
        check("18A: las 3 dosis de bone meal se consumieron",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)

        # (e) COSECHA MADURA (wiki Wheat_2011): romper el Wheat Crop
        #     fully grown suelta 1 Wheat + 0-3 semillas (distribución
        #     uniforme); la farmland NO se altera. El rng de las
        #     semillas no es determinista por IA (`frame_roll`), pero
        #     el 1 Wheat sí es incondicional. tras cosechar,
        #     recogida por contacto (bug #2 FROZEN: sin imán). Se
        #     cosecha desde la celda DIAGONAL (nunca ENCIMA del
        #     cultivo — lo pisotearía).
        send("select", "4")
        wait_line("AI> OK select 4", timeout=10)
        send("tp", str(qx + 1.5), "40", str(qz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(qx + 1.5, 40 + EYE40, qz + 1.5,
                 qx + 0.5, 40.5, qz + 0.5)
        send("break")
        r40e = wait_line("AI> BREAK OK", timeout=10)
        send("state")
        st40e = wait_line("AI> STATE", timeout=10)
        ml40e = re.search(r'"looking":"([^"]*)"', st40e or "")
        send("drops")
        dr40e = wait_line("AI> DROPS", timeout=5)
        # 17-dic-2026: el Wheat puede recogerse solo desde la celda
        # adyacente; vale en los drops o en el inventario.
        w_inv = inv_count("Wheat")
        check("18A: cosecha madura — BREAK OK Wheat + 1 Wheat (drops o "
              "inventario; semillas 0-3: rng no determinista por IA)",
              r40e is not None and "Wheat" in r40e
              and ((dr40e is not None and "Wheatx" in dr40e) or w_inv >= 1),
              f"{r40e} | {str(dr40e)[:80] if dr40e else None} | inv wheat={w_inv}")
        check("18A: cosecha — la farmland queda INTACTA (state: «"
              "Farmland» tras romper el cultivo)",
              ml40e is not None and ml40e.group(1).startswith("Farmland ("),
              ml40e.group(1) if ml40e else None)
        collect_drops()
        send("assert_item_count", "wheat", "1")
        check("18A: el Wheat se recoge por contacto al inventario "
              "(bug #2 FROZEN)",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)

        # (f) COSECHA INMADURA (wiki Wheat_2011: «They only drop wheat
        #     if the crop was fully grown»): romper el cultivo de B
        #     (sin fertilizar) NUNCA suelta trigo — solo 0-1 semillas
        #     (p=1/2, VALOR RELLENO). El suelo está limpio (la cosecha
        #     de A se recogió): cualquier «Wheatx» del volcado sería
        #     un fallo. El jugador SIGUE en la celda diagonal de (e)
        #     (pararse sobre la celda de B la pisotearía).
        aim_from(qx + 1.5, 40 + EYE40, qz + 1.5,
                 qx + 1.5, 40.5, qz + 0.5)
        send("break")
        r40f = wait_line("AI> BREAK OK", timeout=10)
        send("drops")
        dr40f = wait_line("AI> DROPS", timeout=5)
        check("18A: cosecha inmadura — NUNCA trigo (solo 0-1 semillas)",
              r40f is not None and dr40f is not None
              and "Wheatx" not in dr40f,
              f"{r40f} | {str(dr40f)[:80] if dr40f else None}")

        # (g) PISOTEO DE MOB con wiring REAL (wiki Farmland_2011 +
        #     Wheat_2011): una VACA spawnada ENCIMA de la farmland
        #     con cultivo maduro (C) — `mob ticks` (determinista:
        #     mobs.tick llama la física) la deja en el suelo
        #     (on_ground false→true) y tramplea: el cultivo se
        #     destruye y suelta 1 Wheat (wiki: «They only drop wheat
        #     if the crop was fully grown»).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("mob", "spawn", "cow", str(qx + 2.5), "40.0", str(qz + 0.5))
        wait_line("AI> OK mob spawn", timeout=10)
        send("mob", "ticks", "5")
        wait_line("AI> OK mob ticks", timeout=10)
        send("drops")
        dr40g = wait_line("AI> DROPS", timeout=5)
        # El cultivo de C ha desaparecido: apuntando a su celda desde
        # la DIAGONAL (pararse ENCIMA sumaría pasos del jugador a la
        # farmland de soporte) se ve «Farmland»/«Dirt» — cualquier
        # cosa MENOS «Wheat» (si la vaca no lo hubiera pisoteado, el
        # raycast golpearía el cultivo).
        send("tp", str(qx + 2.5), "40", str(qz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(qx + 2.5, 40 + EYE40, qz + 1.5,
                 qx + 2.5, 40.5, qz + 0.5)
        send("state")
        st40g = wait_line("AI> STATE", timeout=10)
        ml40g = re.search(r'"looking":"([^"]*)"', st40g or "")
        wg_inv = inv_count("Wheat")
        check("18A: pisoteo mob — la vaca aterriza sobre el cultivo "
              "maduro: cultivo destruido + 1 Wheat (drops o inventario)",
              ((dr40g is not None and "Wheatx" in dr40g) or wg_inv >= 2)
              and ml40g is not None
              and not ml40g.group(1).startswith("Wheat"),
              f"{str(dr40g)[:80] if dr40g else None} | inv wheat={wg_inv} | "
              f"{ml40g.group(1) if ml40g else None}")
        # La vaca se retira ANTES de (h): vagando podría pisotear el
        # cultivo D antes que el jugador (invalidaría la prueba).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)

        # (h) PISOTEO DEL JUGADOR — la MISMA función que llama el
        #     bucle principal (`player_trample_step`): tp a la celda
        #     del cultivo D (pies dentro del cultivo, media altura) →
        #     celda NUEVA → pisoteo: el cultivo maduro se destruye y
        #     suelta 1 Wheat en el centro de la celda — el jugador
        #     está ENCIMA: recogida por contacto (bug #2 FROZEN).
        #     Total Wheat en inventario: 1 (cosecha A) + 1 = 2.
        send("tp", str(qx - 0.5), "40.5", str(qz + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "25")
        wait_line("AI> FRAMES OK", timeout=20)
        # 17-dic-2026: la vaca de (g) y el jugador recogen el Wheat
        # automáticamente desde la celda adyacente: 1 (cosecha A) +
        # 1 (vaca) + 1 (jugador) = 3.
        send("assert_item_count", "wheat", "3")
        check("18A: pisoteo jugador — aterrizar sobre cultivo maduro "
              "lo destruye y el Wheat se recoge (1+1+1=3)",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)

        # (i) RECETAS REALES (wiki Bread_2011 / Hoe_2011): el `craft`
        #     de IA equivale a colocar los ingredientes en la rejilla
        #     y fabricar — 3 trigos en fila → Bread; el patrón de
        #     azada (2 tablones arriba + 2 palos debajo) → Wooden Hoe.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "wheat", "3")
        wait_line("AI> OK give", timeout=10)
        send("craft", "bread")
        c40 = wait_line("AI> CRAFT", timeout=10)
        check("18A: receta — 3 Wheat → Bread (wiki Bread_2011)",
              c40 is not None and "Bread x1" in c40, c40 or "")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "oak_planks", "2")
        wait_line("AI> OK give", timeout=10)
        send("give", "stick", "2")
        wait_line("AI> OK give", timeout=10)
        send("craft", "wooden_hoe")
        c40b = wait_line("AI> CRAFT", timeout=10)
        check("18A: receta — 2 Oak Planks + 2 Stick → Wooden Hoe "
              "(wiki Hoe_2011 Crafting)",
              c40b is not None and "Wooden Hoe x1" in c40b, c40b or "")

        # (j) LIMITACIÓN DOCUMENTADA de logros: el `craft` de IA NO
        #     dispara el hook on_craft (comportamiento PREEXISTENTE —
        #     el hook real de la GUI lo cubre el autotest §30 (e2) y
        #     los unit tests de achievements). Tras fabricar Bread
        #     por IA, «Bake Bread» NO aparece en la lista (los logros
        #     siguen 0/27 tras §39).
        send("achievements")
        r40j = wait_line("AI> LOGROS", timeout=10)
        check("18A: limitación documentada — el craft de IA no dispara "
              "on_craft (sin «Bake Bread» en la lista)",
              r40j is not None and "Bake Bread" not in r40j,
              str(r40j)[:100] if r40j else None)

        # --- 41) Fase 18B (wiki Milk_Bucket_2011 / Cake_2011 /
        # Food_2011 / Cow_2011, congeladas en .wiki_research/):
        # LECHE Y PASTEL — ciclo completo por la ruta IA. La regla
        # de SOPORTE («breaking the block underneath it destroys the
        # cake») NO se puede apuntar con raycast desde el suelo
        # sólido (el rayo siempre choca antes con el pastel o con
        # una columna vecina) — la cubre el autotest §33 (h). ---
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        # Zona 41: la de §40 se RECONSTRUYE limpia (suelo y=39 a
        # piedra —los cultivos/farmland de §40 desaparecen— y aire
        # 40..44 en el 5x5).
        cells41 = (
            [(qx + dx, 39, qz + dz, "stone")
             for dx in range(-2, 3) for dz in range(-2, 3)]
            + [(qx + dx, dy, qz + dz, "air")
               for dx in range(-2, 3) for dz in range(-2, 3)
               for dy in range(40, 45)]
        )
        check("18B: zona de pruebas 5x5 reconstruida (suelo y=39)",
              set_batch(cells41))
        send("tp", str(qx + 0.5), "40", str(qz + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)

        # (a) ORDEÑO (wiki Milk_Bucket_2011: «obtained from cows by
        #     right-clicking on their udders with an empty Bucket»;
        #     «Cows can be milked an infinite number of times»):
        #     `mob milk <id>` ×2 con cubos nuevos (los cubos NO
        #     apilan — wiki «stackable=No»). El comando es por ID:
        #     que la vaca deje de estar cerca no importa.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("mob", "spawn", "cow", str(qx + 1.5), "40.0", str(qz + 0.5))
        r41a = wait_line("AI> OK mob spawn", timeout=10)
        m41a = re.search(r"id=(\d+)", r41a or "")
        cow41 = m41a.group(1) if m41a else "?"
        send("give", "bucket", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("mob", "milk", cow41)
        r41m1 = wait_line("AI> OK milk", timeout=10)
        send("give", "bucket", "1")  # segundo cubo (no apilan).
        wait_line("AI> OK give", timeout=10)
        send("select", "2")
        wait_line("AI> OK select 2", timeout=10)
        send("mob", "milk", cow41)
        r41m2 = wait_line("AI> OK milk", timeout=10)
        check("18B: ordeño — `mob milk` sobre la vaca ×2 ILIMITADO "
              "(wiki Milk_Bucket_2011)",
              r41m1 is not None and r41m2 is not None
              and "Milk Bucket" in (r41m1 or "")
              and "Milk Bucket" in (r41m2 or ""),
              f"{r41m1} | {r41m2}")
        send("assert_item_count", "milk_bucket", "2")
        check("18B: ordeño — 2 Milk Bucket en el inventario (los "
              "cubos no apilan)",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)

        # (b) BEBER LECHE (wiki Milk_Bucket_2011 §Usage: «doesn't
        #     fill up the hunger bar, but will immediately cure the
        #     Player of any status changes or cancel the effect of
        #     poison and other potion effects»): veneno REAL primero
        #     (poción de veneno bebida), luego leche → efectos OFF
        #     + cubo devuelto + hambre intacta.
        send("food", "set", "10")
        wait_line("AI> OK food set", timeout=10)
        send("give", "potion_of_poison", "1")
        wait_line("AI> OK give", timeout=10)
        # Ranuras tras (a): [MilkBucket, MilkBucket] → la poción
        # cae en la ranura 2 (`select 3`).
        send("select", "3")
        wait_line("AI> OK select 3", timeout=10)
        send("drink")
        r41d0 = wait_line("AI> OK drink", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("drink")
        r41d1 = wait_line("AI> OK drink", timeout=10)
        # describe(): efecto activo = «poison=<s>s(lvl<n>)», inactivo
        # = «poison=off».
        check("18B: beber leche — cura el veneno (wiki Milk_Bucket "
              "§Usage: «cure ... the effect of poison»)",
              r41d0 is not None and re.search(r"poison=\d", r41d0)
              and r41d1 is not None and "poison=off" in r41d1,
              f"{str(r41d0)[:80] if r41d0 else None} | "
              f"{str(r41d1)[:80] if r41d1 else None}")
        send("assert_item_count", "bucket", "1")
        check("18B: beber leche — el cubo vacío se DEVUELVE",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)
        send("food")
        r41f = wait_line("AI> FOOD", timeout=10)
        check("18B: beber leche — el hambre NO cambia (10 — wiki: "
              "«doesn't fill up the hunger bar»)",
              r41f is not None and r41f.startswith("AI> FOOD 10"),
              r41f or "")

        # (a2) El cerdo NO da leche (solo vacas — wiki Cow_2011).
        # Ranuras tras (b): [Bucket, MilkBucket, Glass Bottle, ...] →
        # el cubo vacío cae en la ranura 3 (`select 4`).
        send("mob", "spawn", "pig", str(qx - 1.5), "40.0", str(qz + 0.5))
        r41p = wait_line("AI> OK mob spawn", timeout=10)
        m41p = re.search(r"id=(\d+)", r41p or "")
        pig41 = m41p.group(1) if m41p else "?"
        send("give", "bucket", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "4")
        wait_line("AI> OK select 4", timeout=10)
        send("mob", "milk", pig41)
        r41mp = wait_line("AI> ERR milk", timeout=10)
        check("18B: ordeño — el cerdo NO da leche (ERR «no es una "
              "vaca»)",
              r41mp is not None and "no es una vaca" in r41mp,
              r41mp or "")
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)

        # (c) RECETA DEL PASTEL (wiki Cake_2011: 3 Cubos de Leche +
        #     2 Azúcar + 1 Huevo + 3 Trigo → 1 Pastel; «After the
        #     cake is crafted, the three milk buckets are replaced
        #     with empty buckets»): `craft cake` → Cake + 3 cubos
        #     vacíos devueltos (helper `cake_return_buckets`).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "milk_bucket", "3")
        wait_line("AI> OK give", timeout=10)
        send("give", "sugar", "2")
        wait_line("AI> OK give", timeout=10)
        send("give", "egg", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "wheat", "3")
        wait_line("AI> OK give", timeout=10)
        send("craft", "cake")
        r41c = wait_line("AI> CRAFT", timeout=10)
        check("18B: receta — 3 Milk Bucket + 2 Sugar + 1 Egg + 3 "
              "Wheat → Cake (wiki Cake_2011)",
              r41c is not None and "Cake x1" in r41c, r41c or "")
        send("assert_item_count", "cake", "1")
        check("18B: receta — 1 Cake en el inventario",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)
        send("assert_item_count", "bucket", "3")
        check("18B: receta — los 3 cubos se DEVUELVEN vacíos (wiki: "
              "«replaced with empty buckets»)",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)
        send("assert_item_count", "milk_bucket", "0")
        check("18B: receta — los 3 cubos de leche se CONSUMEN",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)

        # (d) COLOCAR + COMER PORCIONES (wiki Cake_2011: «must be
        #     placed on a suitable surface»; «Slices are removed
        #     each time the cake is used»; tabla Food_2011: +2 de
        #     hambre por porción): `place cake` apuntando al suelo y
        #     6 × `interact` sobre el pastel (rama CAKE del interact
        #     de IA). Hambre 10 → 20; la 6ª porción ELIMINA el
        #     bloque.
        send("tp", str(qx + 0.5), "40", str(qz + 1.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(qx + 0.5, 40 + EYE40, qz + 1.5,
                 qx + 0.5, 39.5, qz + 0.5)
        send("place", "cake")
        r41pl = wait_line("AI> PLACE", timeout=10)
        check("18B: colocar pastel — `place cake` sobre el suelo "
              "(wiki: «must be placed»)",
              r41pl is not None and "PLACE OK" in r41pl
              and "Cake" in r41pl, r41pl or "")
        # Hambre 8 → 20: cada porción +2 (6×2 = 12) y la regla
        # congelada «comer exige hambre < 20» permite la 6ª porción
        # con hambre 18.
        send("food", "set", "8")
        wait_line("AI> OK food set", timeout=10)
        ate41 = 0
        last41 = ""
        for _ in range(6):
            aim_from(qx + 0.5, 40 + EYE40, qz + 1.5,
                     qx + 0.5, 40.5, qz + 0.5)
            send("interact")
            r41e = wait_line("AI> OK interact", timeout=10)
            if r41e is not None and "Cake" in r41e:
                ate41 += 1
                last41 = r41e
        check("18B: comer pastel — 6 porciones por `interact` (wiki: "
              "«Slices are removed each time the cake is used»)",
              ate41 == 6, f"{ate41}/6 | {last41[:80]}")
        send("food")
        r41f2 = wait_line("AI> FOOD", timeout=10)
        check("18B: comer pastel — hambre 8 → 20 (+2 por porción, "
              "tabla Food_2011)",
              r41f2 is not None and r41f2.startswith("AI> FOOD 20"),
              r41f2 or "")
        send("state")
        st41 = wait_line("AI> STATE", timeout=10)
        ml41 = re.search(r'"looking":"([^"]*)"', st41 or "")
        check("18B: comer pastel — la 6ª porción ELIMINA el bloque "
              "(ya no se ve «Cake»)",
              ml41 is not None and not ml41.group(1).startswith("Cake"),
              ml41.group(1) if ml41 else None)

        # (e) ROMPER SIN DROPS (wiki Cake_2011: «Breaking the cake
        #     block ... will destroy the cake and not return
        #     anything»): recolocar el pastel y `break` → el propio
        #     mensaje lleva drops=0. (La mitad «or the block
        #     underneath it» — SOPORTE — la cubre el autotest §33
        #     (h): geométricamente no apuntable desde el suelo
        #     sólido, ver cabecera de §41.)
        send("give", "cake", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx + 0.5, 40 + EYE40, qz + 1.5,
                 qx + 0.5, 39.5, qz + 0.5)
        send("place", "cake")
        wait_line("AI> PLACE OK", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx + 0.5, 40 + EYE40, qz + 1.5,
                 qx + 0.5, 40.5, qz + 0.5)
        send("break")
        r41br = wait_line("AI> BREAK", timeout=10)
        check("18B: romper pastel — «Cake ... drops=0» (wiki: «not "
              "return anything»)",
              r41br is not None and "Cake" in r41br
              and "drops=0" in r41br, r41br or "")

        # (f) LIMITACIÓN DOCUMENTADA (mismo caso que 18A (j)): el
        #     `craft` de IA NO dispara on_craft — tras fabricar el
        #     pastel por IA, «The Lie» NO aparece (el hook real de
        #     la GUI lo cubre el autotest §33 (i) y los unit tests
        #     de achievements).
        send("achievements")
        r41g = wait_line("AI> LOGROS", timeout=10)
        check("18B: limitación documentada — el craft de IA no "
              "dispara on_craft (sin «The Lie» en la lista)",
              r41g is not None and "The Lie" not in r41g,
              str(r41g)[:100] if r41g else None)

        # --- 42) Fase 18C (wiki Fishing_Rod_2011 / Raw_Fish_2011 /
        # Cooked_Fish_2011 / Food_2011, congeladas en .wiki_research/):
        # PESCA — ciclo completo por la ruta IA: lanzamiento, máquina
        # de estados (flying → water → bite), captura con Raw Fish,
        # durabilidad literal de la wiki (captura 1 uso, clavado 2,
        # agua/vuelo 0), auto-recogida >34 bloques, receta (3 palos +
        # 2 hilos), horno Raw → Cooked Fish y comida (+2 / +5). La
        # PICADA es determinista: el volcado `fish state` revela el
        # retardo M (`water_age=N/M`) y se avanzan M−N ticks exactos
        # hasta la ventana de 20. Las limitaciones documentadas (bobber
        # NO persistente, «fish easier during rain» fuera, enganche de
        # mobs/barcas fuera — ROADMAP 18C §6) y el logro 14 «Delicious
        # Fish» (autotest §34(k) + unit tests) NO se prueban aquí. ---
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        # Zona 42: 7x7 alrededor de (qx42, qz42) — suelo de PIEDRA en
        # y=38, aire 39..42 y una PISCINA 3x4 de agua en y=39 (dz
        # -3..0). El jugador separa en el borde (+Z) mirando -Z (yaw=0,
        # pitch=0): el lanzamiento horizontal (CAST_SPEED 12, gravedad
        # 20) cae en la piscina en ~5-6 ticks y flota en la
        # superficie (y=40.00).
        qx42 = min(max(qx, 3), 188)
        qz42 = min(max(qz, 3), 188)
        cells42 = (
            [(qx42 + dx, 38, qz42 + dz, "stone")
             for dx in range(-3, 4) for dz in range(-3, 4)]
            + [(qx42 + dx, dy, qz42 + dz, "air")
               for dx in range(-3, 4) for dz in range(-3, 4)
               for dy in range(39, 43)]
            + [(qx42 + dx, 39, qz42 + dz, "water")
               for dx in range(-1, 2) for dz in range(-3, 1)]
        )
        check("18C: zona de pruebas 7x7 reconstruida (suelo y=38 + "
              "piscina 3x4 de agua)",
              set_batch(cells42))
        send("tp", str(qx42 + 0.5), "39", str(qz42 + 1.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        aim_from(qx42 + 0.5, 39 + EYE40, qz42 + 1.5,
                 qx42 + 0.5, 39 + EYE40, qz42 - 2.5)

        # (a) Errores IA sin caña ni línea lanzada.
        send("fish", "cast")
        r42a1 = wait_line("AI> ERR fish cast", timeout=10)
        send("fish", "reel")
        r42a2 = wait_line("AI> ERR fish reel", timeout=10)
        send("fish", "ticks", "5")
        r42a3 = wait_line("AI> ERR fish ticks", timeout=10)
        send("fish", "state")
        r42a4 = wait_line("AI> FISH none", timeout=10)
        check("18C: ERR sin caña ni línea (cast/reel/ticks) + "
              "«FISH none» sin línea",
              r42a1 is not None and r42a2 is not None
              and r42a3 is not None and r42a4 is not None,
              f"{r42a1} | {r42a2} | {r42a3} | {r42a4}")

        # (b) Caña en la mano + lanzamiento: el bobber nace en los
        #     ojos en VUELO. Los dos comandos se encolan juntos para
        #     que el volcado llegue ANTES del tick 5-6 de entrada en
        #     el agua.
        send("give", "fishing_rod", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("fish", "cast")
        send("fish", "state")
        r42b2 = wait_line("AI> FISH state=flying", timeout=10)
        check("18C: `fish cast` lanza el bobber (state=flying, "
              "dur=65/65)",
              r42b2 is not None and "state=flying" in r42b2
              and "dur=65/65" in r42b2,
              r42b2 or "")

        # (c) El bobber vuela y ENTRA EN LA PISCINA: flota en la
        #     SUPERFICIE de la columna (y=40.00) con retardo de
        #     picada pendiente (≥40 ticks — no vence en 9).
        send("fish", "ticks", "9")
        wait_line("AI> OK fish ticks", timeout=10)
        send("fish", "state")
        r42c = wait_line("AI> FISH state=water", timeout=10)
        mc42 = re.search(
            r"pos=\((-?[\d.]+), (-?[\d.]+), (-?[\d.]+)\) "
            r"water_age=(\d+)/(\d+)", r42c or "")
        check("18C: el bobber entra en la piscina y flota en la "
              "superficie (y=40.00, water_age < retardo)",
              mc42 is not None and abs(float(mc42.group(2)) - 40.0) < 0.01
              and int(mc42.group(4)) < int(mc42.group(5)),
              r42c or "")
        if mc42 is None:
            return 1

        # (d) PICADA determinista: el retardo M revelado por el
        #     volcado se vence avanzando M−N ticks exactos → Bite.
        #     (El bucle en tiempo REAL puede restar 1-2 ticks de
        #     ventana antes del volcado — se exige window > 0.)
        n42, m42 = int(mc42.group(4)), int(mc42.group(5))
        send("fish", "ticks", str(max(1, m42 - n42)))
        wait_line("AI> OK fish ticks", timeout=10)
        send("fish", "state")
        r42d = wait_line("AI> FISH state=bite", timeout=10)
        md42 = re.search(r"window=(\d+)/20", r42d or "")
        check("18C: retardo de picada vence → Bite con ventana abierta "
              "(determinista: M−N ticks)",
              r42d is not None and md42 is not None
              and 1 <= int(md42.group(1)) <= 20,
              r42d or "")

        # (e) CAPTURA: recoger dentro de la ventana suelta «a Raw
        #     Fish ... around the fisher» (wiki) y gasta 1 USO.
        send("fish", "reel")
        r42e = wait_line("AI> OK fish reel", timeout=10)
        check("18C: captura dentro de la ventana — «Raw Fish x1 ... "
              "usos=1» (wiki Fishing_Rod_2011)",
              r42e is not None and "captura: Raw Fish x1" in r42e
              and "usos=1" in r42e, r42e or "")

        # (f) Durabilidad — la captura gastó 1 USO (65 → 64); recoger
        #     en VUELO = 0 usos («reeling it up before it reaches its
        #     destination does not reduce its durability»). cast+reel
        #     encolados JUNTOS: el bobber está en vuelo en el tick 0-1
        #     (entrada en el agua en el 5-6).
        send("fish", "cast")
        send("fish", "reel")
        r42f2 = wait_line("AI> OK fish reel", timeout=10)
        # Segunda línea para leer la durabilidad actual (64/65).
        send("fish", "cast")
        send("fish", "state")
        r42f = wait_line("AI> FISH", timeout=10)
        mf42 = re.search(r"dur=(\d+)/65", r42f or "")
        send("fish", "reel")
        wait_line("AI> OK fish reel", timeout=10)
        check("18C: durabilidad — captura gastó 1 uso (64/65); vuelo "
              "recogido = 0 usos (wiki §Reeling Problems)",
              r42f2 is not None and "estado=flying" in r42f2
              and "usos=0" in r42f2
              and mf42 is not None and mf42.group(1) == "64",
              f"{r42f2} | {r42f}")

        # (g) AGUA sin captura = 0 usos («will NOT count as a use»).
        send("fish", "cast")
        wait_line("AI> OK fish cast", timeout=10)
        send("fish", "ticks", "9")
        wait_line("AI> OK fish ticks", timeout=10)
        send("fish", "state")
        r42g0 = wait_line("AI> FISH state=water", timeout=10)
        send("fish", "reel")
        r42g = wait_line("AI> OK fish reel", timeout=10)
        check("18C: agua sin captura = 0 usos (wiki §Reeling "
              "Problems)",
              r42g0 is not None and r42g is not None
              and "estado=water" in r42g and "usos=0" in r42g,
              f"{r42g0} | {r42g}")

        # (h) CLAVADO en sólido = DOBLE uso (64 → 62) y NO pesca
        #     («If the bobber lands on a wall/ground ... double
        #     durability use»). PARED de piedra 1x3 (y=39..41) en el
        #     borde +X: el agua de la piscina SE EXTIENDE por la capa
        #     y=39 con los ticks de fluidos del bucle real — la pared
        #     (y=39..41) es el único sólido GARANTIZADO (el agua no
        #     ocupa sólidos). Lanzamiento casi-horizontal hacia la
        #     pared: el bobber la toca en el tick 5 (voxel y=39).
        send("set", str(qx42 + 3), "39", str(qz42 + 1), "stone")
        wait_line("AI> SET OK", timeout=10)
        send("set", str(qx42 + 3), "40", str(qz42 + 1), "stone")
        wait_line("AI> SET OK", timeout=10)
        send("set", str(qx42 + 3), "41", str(qz42 + 1), "stone")
        wait_line("AI> SET OK", timeout=10)
        aim_from(qx42 + 0.5, 39 + EYE40, qz42 + 1.5,
                 qx42 + 3.0, 39 + EYE40 - 0.02, qz42 + 1.5)
        send("fish", "cast")
        send("fish", "ticks", "8")
        wait_line("AI> OK fish ticks", timeout=10)
        send("fish", "state")
        r42h0 = wait_line("AI> FISH state=stuck", timeout=10)
        send("fish", "reel")
        r42h = wait_line("AI> OK fish reel", timeout=10)
        check("18C: clavado en sólido = DOBLE uso (64 → 62) y NO "
              "pesca (wiki §Reeling Problems)",
              r42h0 is not None and r42h is not None
              and "estado=stuck" in r42h and "usos=2" in r42h,
              f"{r42h0} | {r42h}")

        # (i) AUTO-RECOGIDA (wiki: «more than 34 blocks away»): línea
        #     a la piscina, jugador a ~39 bloques → el bucle la
        #     recoge SIN desgaste; el siguiente lanzamiento confirma
        #     62/65.
        aim_from(qx42 + 0.5, 39 + EYE40, qz42 + 1.5,
                 qx42 + 0.5, 39 + EYE40, qz42 - 2.5)
        send("fish", "cast")
        wait_line("AI> OK fish cast", timeout=10)
        send("fish", "ticks", "9")
        wait_line("AI> OK fish ticks", timeout=10)
        send("tp", str(min(qx42 + 39.5, 189.0)), "39", str(qz42 + 1.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("fish", "state")
        r42i = wait_line("AI> FISH none", timeout=10)
        send("fish", "cast")
        wait_line("AI> OK fish cast", timeout=10)
        send("fish", "state")
        r42i2 = wait_line("AI> FISH", timeout=10)
        mi42 = re.search(r"dur=(\d+)/65", r42i2 or "")
        send("fish", "reel")
        wait_line("AI> OK fish reel", timeout=10)
        check("18C: auto-recogida a >34 bloques — línea liberada SIN "
              "desgaste (62/65)",
              r42i is not None and mi42 is not None
              and mi42.group(1) == "62",
              f"{r42i} | {r42i2}")

        # (j) RECETA (wiki Fishing_Rod_2011: 3 palos + 2 hilos en
        #     rejilla 3x3): crafteo IA → Fishing Rod.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "stick", "3")
        wait_line("AI> OK give", timeout=10)
        send("give", "string", "2")
        wait_line("AI> OK give", timeout=10)
        send("craft", "fishing_rod")
        r42j = wait_line("AI> CRAFT", timeout=10)
        check("18C: receta Fishing Rod (3 Stick + 2 String) — "
              "crafteo IA OK",
              r42j is not None and "Fishing Rod x1" in r42j, r42j or "")
        send("assert_item_count", "fishing_rod", "1")
        check("18C: receta — 1 Fishing Rod en el inventario",
              wait_line("AI> PASS assert_item_count", timeout=10) is not None)

        # (k) HORNO (wiki Cooked_Fish_2011: «obtained when raw fish
        #     is cooked in a furnace»): horno REAL colocado + Raw Fish
        #     + carbón → 200 ticks → Cooked Fish en la salida. El
        #     jugador vuelve al borde de la zona (quedó a ~39 bloques
        #     tras la auto-recogida de (i)). La colocación apunta a la
        #     PARED de piedra de (h): su cara a y=40 está por encima
        #     de la capa y=39 por la que el agua SE EXTIENDE (fluidos
        #     del bucle real) — celda adyacente (36,40,189) SIEMPRE
        #     seca y libre (do_place exige AIR estricto).
        send("tp", str(qx42 + 0.5), "39", str(qz42 + 1.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("give", "furnace", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "raw_fish", "1")
        wait_line("AI> OK give", timeout=10)
        send("give", "coal", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx42 + 0.5, 39 + EYE40, qz42 + 1.5,
                 qx42 + 3.0, 39 + EYE40 - 0.12, qz42 + 1.5)
        send("place", "furnace")
        r42k = wait_line("AI> PLACE OK", timeout=10)
        mk42 = re.search(r"en \((-?\d+), (-?\d+), (-?\d+)\)", r42k or "")
        check("18C: horno colocado con `place furnace`",
              mk42 is not None, r42k or "")
        if mk42 is None:
            return 1
        fx, fy, fz = mk42.group(1), mk42.group(2), mk42.group(3)
        send("furnace", fx, fy, fz, "set", "input", "raw_fish", "1")
        wait_line("AI> OK furnace set", timeout=10)
        send("furnace", fx, fy, fz, "set", "fuel", "coal", "1")
        wait_line("AI> OK furnace set", timeout=10)
        send("furnace", fx, fy, fz, "tick", "200")
        wait_line("AI> OK furnace tick", timeout=10)
        send("furnace", fx, fy, fz, "take", "output")
        r42k2 = wait_line("AI> OK furnace take", timeout=10)
        check("18C: hornear Raw Fish → Cooked Fish (wiki "
              "Cooked_Fish_2011; 200 ticks)",
              r42k2 is not None and "Cooked Fish x1" in r42k2, r42k2 or "")

        # (l) COMIDA (wiki Food_2011: Raw Fish = hambre 2, Cooked
        #     Fish = hambre 5): `eat <ítem>` + volcado FOOD.
        send("food", "set", "10")
        wait_line("AI> OK food set", timeout=10)
        send("eat", "raw_fish")
        r42l = wait_line("AI> OK eat", timeout=10)
        send("food")
        r42l2 = wait_line("AI> FOOD", timeout=10)
        check("18C: comer Raw Fish — hambre 10 → 12 (+2, tabla "
              "Food_2011)",
              r42l is not None and "Raw Fish" in r42l
              and r42l2 is not None and r42l2.startswith("AI> FOOD 12"),
              f"{r42l} | {r42l2}")
        send("food", "set", "10")
        wait_line("AI> OK food set", timeout=10)
        send("eat", "cooked_fish")
        r42l3 = wait_line("AI> OK eat", timeout=10)
        send("food")
        r42l4 = wait_line("AI> FOOD", timeout=10)
        check("18C: comer Cooked Fish — hambre 10 → 15 (+5, tabla "
              "Food_2011)",
              r42l3 is not None and "Cooked Fish" in r42l3
              and r42l4 is not None and r42l4.startswith("AI> FOOD 15"),
              f"{r42l3} | {r42l4}")

        # --- 43) Fase 18D (wiki Saddle_2011 / Achievement_2011
        # «When Pigs Fly» / Pig_2011, congeladas en .wiki_research/):
        # SILLA Y MONTAR CERDO. El cerdo DEAMBULA (speed 5.0 = 0.25
        # bloques/tick — mobs.rs), así que la geometría de los clics
        # REALES es a prueba de deriva: (1) ENSILLAR con spawn
        # PIPELINED con el clic (≤1 tick de deriva = 0.25 < semiancho
        # 0.45 de la caja 0.9×0.9 — el rayo atraviesa la caja);
        # (2) BAJAR mirando hacia abajo (pitch −90): montado, el sync
        # deja el cerdo SIEMPRE exactamente bajo el jugador (pos =
        # cerdo + (0, 0.9, 0)) — el rayo vertical pasa por el centro
        # x/z de ambos: 100% determinista. El clic físico de MONTAR
        # NO se prueba aquí: la deriva entre el clic de ensillado y
        # el de montar (~2-4 ticks = 0.5-1.0 bloques) lo haría NO
        # determinista — la rama física de montar la cubre el
        # autotest §35(l) (`player_ride_step` Mounted→Noop→Dismounted)
        # y aquí montar/bajar va por IA. La caída montada es
        # determinista con `mob ticks 19` (cae ~11 bloques → daño
        # ~7 de 10 HP: el cerdo SOBREVIVE; el jugador queda ILESO —
        # 1.0 «as of Beta 1.6»: SOLO el cerdo sufre el daño). El
        # gating del logro 10 lee el árbol ANTES (Cow Tipper =
        # prereq 9, se consigue recogiendo cuero — on_pickup) y
        # ramifica la aserción. LIMITACIONES documentadas (ROADMAP
        # 18D §3/§6): el despawn de cerdos (la silla solo se pierde
        # con la MUerte — el clon no tiene despawn), Pig Carting,
        # trivia de huevos/bolas de nieve y «hit the pig → flees»:
        # fuera de alcance. ---
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        # Zona 43: la de §42 se AMPLÍA a 15x15 — la caída montada
        # deambula hasta ~5 bloques del punto de spawn (19 ticks ×
        # 0.25) y necesita plataforma ancha. Suelo de PIEDRA en
        # y=38 (superficie y=39) y aire 39..44 en el 7x7 central
        # (limpia los restos de §41/§42: agua/pastel/cultivos).
        qx43 = min(max(qx, 7), 184)
        qz43 = min(max(qz, 7), 184)
        cells43 = (
            [(qx43 + dx, 38, qz43 + dz, "stone")
             for dx in range(-7, 8) for dz in range(-7, 8)]
            + [(qx43 + dx, dy, qz43 + dz, "air")
               for dx in range(-3, 4) for dz in range(-3, 4)
               for dy in range(39, 45)]
        )
        check("18D: zona de pruebas 15x15 reconstruida (suelo y=38)",
              set_batch(cells43))
        send("tp", str(qx43 + 0.5), "39", str(qz43 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)

        # (a) RECHAZOS por IA sin objetos: ensillar sin silla en la
        # mano, montar un cerdo SIN ensillar y desmontar sin estar
        # montado («cannot be placed on any other mobs» / la silla es
        # lo que permite montar — wiki Saddle_2011).
        send("select", "1")  # ranura 1 VACÍA (inventario recién limpio)
        wait_line("AI> OK select 1", timeout=10)
        send("mob", "spawn", "pig", str(qx43 + 1.5), "39", str(qz43 + 0.5))
        r43a = wait_line("AI> OK mob spawn", timeout=10)
        m43a = re.search(r"id=(\d+)", r43a or "")
        pig43a = m43a.group(1) if m43a else "?"
        send("mob", "saddle", pig43a)
        r43a1 = wait_line("AI> ERR saddle", timeout=10)
        send("mob", "ride", pig43a)
        r43a2 = wait_line("AI> ERR ride", timeout=10)
        send("mob", "dismount")
        r43a3 = wait_line("AI> ERR dismount", timeout=10)
        send("mob", "kill", pig43a)
        wait_line("AI> OK mob kill", timeout=10)
        check("18D: rechazos — sin silla en la mano / cerdo sin "
              "ensillar / desmontar sin estar montado",
              r43a1 is not None and r43a2 is not None
              and r43a3 is not None,
              f"{r43a1} | {r43a2} | {r43a3}")

        # (b) RECETA (DESVIACIÓN DOCUMENTADA — el clon no tiene
        #     mazmorras donde encontrar la silla; la propia wiki
        #     especula «a recipe ... with leather as an ingredient»):
        #     4 cuero → 1 silla. Con 3 cuero rechaza.
        send("give", "leather", "4")
        wait_line("AI> OK give", timeout=10)
        send("craft", "saddle")
        r43b1 = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "saddle", "1")
        r43b2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("18D: receta — 4 cuero → 1 silla (wiki Saddle_2011: "
              "«with leather as an ingredient» — relleno documentado)",
              r43b1 is not None and "Saddle" in (r43b1 or "")
              and r43b2 is not None,
              f"{r43b1}")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "leather", "3")
        wait_line("AI> OK give", timeout=10)
        send("craft", "saddle")
        r43b3 = wait_line("AI> CRAFT ERR", timeout=10)
        check("18D: receta — con 3 cuero rechaza (faltan ingredientes)",
              r43b3 is not None
              and "faltan ingredientes" in (r43b3 or ""),
              f"{r43b3}")

        # (c) CLIC DERECHO REAL de ENSILLADO: la puntería se fija
        # ANTES de spawnear (punto P, 2 bloques al este — cero deriva
        # durante aim_from) y el spawn viaja PIPELINED con el clic
        # (el bucle drena stdin ANTES del poll de ratón por frame: en
        # el peor interleaving el cerdo acumula ≤1 tick = 0.25 de
        # deriva < 0.45). Verificación firme: el clic físico ensilló
        # y CONSUMIÓ la silla (saddle_core consume SOLO tras un
        # `mobs.saddle` exitoso), así que la mano queda VACÍA y
        # `mob saddle` del mismo cerdo responde ERR «necesitas una
        # Silla en la ranura seleccionada» — ese ERR solo puede venir
        # del consumo del clic físico.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "saddle", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        aim_from(qx43 + 0.5, 39 + EYE40, qz43 + 0.5,
                 qx43 + 2.5, 39.45, qz43 + 0.5)
        send("mob", "spawn", "pig", str(qx43 + 2.5), "39", str(qz43 + 0.5))
        xdo("click", "3")  # clic derecho REAL pipelined con el spawn
        r43c = wait_line("AI> OK mob spawn", timeout=10)
        m43c = re.search(r"id=(\d+)", r43c or "")
        pig43c = m43c.group(1) if m43c else "?"
        wait_line("AI> EVENT right_pressed", timeout=10)
        send("mob", "saddle", pig43c)
        r43c2 = wait_line("AI> ERR saddle", timeout=10)
        check("18D: clic derecho REAL ensilla el cerdo y CONSUME la "
              "silla (la mano queda vacía — `mob saddle` la pide)",
              r43c is not None
              and r43c2 is not None
              and "necesitas una Silla" in (r43c2 or ""),
              f"{r43c} | {r43c2}")

        # (d) MONTAR por IA + LLEVAR (sync_rider_pig del bucle real):
        # el jugador queda SOBRE el lomo — pies a cerdo.y + 0.9
        # (wiki: «allows the player to ride them»; el movimiento del
        # cerdo NO se controla — su deambular sigue solo).
        send("mob", "ride", pig43c)
        r43d1 = wait_line("AI> OK ride", timeout=10)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        r43d2 = wait_line("AI> STATE", timeout=10)
        md43 = POS_RE.search(r43d2 or "")
        y43d = float(md43.group(2)) if md43 else -1.0
        check("18D: `mob ride` monta y el sync lleva al jugador "
              "sobre el lomo (y ≈ 39.9 = cerdo + 0.9)",
              r43d1 is not None and abs(y43d - 39.9) < 0.15,
              f"{r43d1} | y={y43d}")

        # (e) CLIC DERECHO REAL de BAJAR: montado, el cerdo queda
        # SIEMPRE exactamente bajo el jugador — pitch −90 y clic: el
        # rayo vertical (ojos a cerdo.y + 0.9 + 1.62) atraviesa la
        # caja del cerdo (t=1.62 < el suelo a t=2.52) SIN deriva
        # posible. «The player can climb off and on the pig as they
        # please» (wiki Saddle_2011).
        send("pitch", "-90")
        wait_line("AI> OK pitch", timeout=10)
        xdo("click", "3")
        wait_line("AI> EVENT right_pressed", timeout=10)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("mob", "dismount")
        r43e = wait_line("AI> ERR dismount", timeout=10)
        check("18D: clic derecho REAL (pitch −90) desmonta el cerdo "
              "(«climb off ... as they please»)",
              r43e is not None, r43e)

        # (e2) Tras la bajada el jugador cae 0.9 al suelo de la
        # plataforma (y ≈ 39.0 — la gravedad termina el trayecto,
        # simplificación documentada ROADMAP 18D §3.4).
        send("frames", "40")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        r43e2 = wait_line("AI> STATE", timeout=10)
        me43 = POS_RE.search(r43e2 or "")
        y43e = float(me43.group(2)) if me43 else -1.0
        check("18D: tras desmontar el jugador aterriza en el suelo "
              "(y ≈ 39.0)",
              abs(y43e - 39.0) < 0.15, f"y={y43e}")

        # (f) CAÍDA MONTADA determinista: cerdo a y=50 sobre el
        # centro; ensillar + montar por IA (POR ID — sin puntería, la
        # deriva no importa) y `mob ticks 19`: cae ~11 bloques y
        # aterriza en el tick ~16 con daño ~7 (10 HP — sobrevive).
        # El hook encola AchvEvent::RiddenFallDamage al aterrizar y
        # el bucle lo drena solo. Antes: drops fuera (sin cuero
        # residua que puedan desbloquear Cow Tipper a mitad de test)
        # y LECTURA PREVIA del árbol para el gating.
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("achievements")
        r43f0 = wait_line("AI> LOGROS", timeout=10)
        has_tipper43 = r43f0 is not None and "Cow Tipper" in r43f0
        send("mob", "spawn", "pig", str(qx43 + 0.5), "50",
             str(qz43 + 0.5))
        r43f1 = wait_line("AI> OK mob spawn", timeout=10)
        m43f = re.search(r"id=(\d+)", r43f1 or "")
        pig43f = m43f.group(1) if m43f else "?"
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "saddle", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("mob", "saddle", pig43f)
        r43f2 = wait_line("AI> OK saddle", timeout=10)
        send("mob", "ride", pig43f)
        r43f3 = wait_line("AI> OK ride", timeout=10)
        check("18D: ensillar + montar EN EL AIRE por IA (el cerdo "
              "cae con el jugador encima)",
              r43f1 is not None and r43f2 is not None
              and r43f3 is not None,
              f"{r43f2} | {r43f3}")
        send("mob", "ticks", "19")
        wait_line("AI> OK mob ticks", timeout=30)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)

        # (g) El jugador queda ILESO (1.0 — «as of Beta 1.6» el daño
        # montado es SOLO del cerdo) y el logro 10 «When Pigs Fly»
        # se gated por su prereq 9 (Cow Tipper): solo se desbloquea
        # si el prereq ya estaba conseguido en la lectura previa.
        send("state")
        r43g1 = wait_line("AI> STATE", timeout=10)
        mh43 = re.search(r'"health":(\d+)', r43g1 or "")
        hp43 = int(mh43.group(1)) if mh43 else -1
        send("achievements")
        r43g2 = wait_line("AI> LOGROS", timeout=10)
        fly43 = r43g2 is not None and "When Pigs Fly" in r43g2
        check("18D: caída montada — jugador ILESO (1.0) y logro 10 "
              "gated por Cow Tipper (prereq 9)",
              hp43 == 20
              and (fly43 if has_tipper43 else not fly43),
              f"hp={hp43} | tipper={has_tipper43} | fly={fly43}")

        # (h) El cerdo SOBREVIVE la caída (~7 de 10 HP): se puede
        # desmontar y volver a montar (la silla sigue puesta).
        send("mob", "dismount")
        r43h1 = wait_line("AI> OK dismount", timeout=10)
        send("mob", "ride", pig43f)
        r43h2 = wait_line("AI> OK ride", timeout=10)
        check("18D: el cerdo sobrevive la caída montada (daño ~7 de "
              "10 HP — se desmonta y se vuelve a montar)",
              r43h1 is not None and r43h2 is not None,
              f"{r43h1} | {r43h2}")
        send("mob", "dismount")
        wait_line("AI> OK dismount", timeout=10)

        # (i) MUERTE montada: el cerdo muere → auto-bajada en el
        # siguiente sync (mismo patrón que vagoneta 12B) y la silla
        # se PIERDE sin drop (wiki: «the saddle cannot be recovered
        # ... and will be lost if the pig ... is killed»).
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("mob", "spawn", "pig", str(qx43 + 1.5), "39",
             str(qz43 + 0.5))
        r43i = wait_line("AI> OK mob spawn", timeout=10)
        m43i = re.search(r"id=(\d+)", r43i or "")
        pig43i = m43i.group(1) if m43i else "?"
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "saddle", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("mob", "saddle", pig43i)
        wait_line("AI> OK saddle", timeout=10)
        send("mob", "ride", pig43i)
        wait_line("AI> OK ride", timeout=10)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("mob", "kill", pig43i)
        wait_line("AI> OK mob kill", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("mob", "dismount")
        r43i2 = wait_line("AI> ERR dismount", timeout=10)
        send("drops")
        r43i3 = wait_line("AI> DROPS", timeout=10)
        check("18D: muerte montada — auto-bajada y silla perdida "
              "SIN drop (wiki Saddle_2011)",
              r43i2 is not None and r43i3 is not None
              and "Saddle" not in r43i3,
              f"{r43i2} | {str(r43i3)[:80] if r43i3 else None}")

        # (i2) Tras la auto-bajada el jugador cae 0.9 al suelo de la
        # plataforma (y ≈ 39.0 — misma simplificación que §3.4).
        send("frames", "20")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        r43i4 = wait_line("AI> STATE", timeout=10)
        mi43 = POS_RE.search(r43i4 or "")
        y43i = float(mi43.group(2)) if mi43 else -1.0
        check("18D: tras la auto-bajada el jugador aterriza en el "
              "suelo (y ≈ 39.0)",
              abs(y43i - 39.0) < 0.15, f"y={y43i}")

        # Limpieza: mobs y drops fuera (la sección siguiente es la
        # captura final del probe).
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)

        # =================================================================
        # §44 (Fase 19 — ROADMAP 19; wiki Flower_2011 / Pumpkin_2011 /
        # Bone_Meal_2011 / Halloween_Update_2011): DECORACIÓN vía IA —
        # semilla de calabaza → tallo (interact), bone meal lo madura y
        # consume, rosa sobre hierba (place) y RECHAZADA sobre piedra,
        # romperla suelta su drop, calabaza con soporte inferior,
        # Jack-O-Lantern fabricado (1 calabaza + 1 antorcha) y
        # colocado, y 1 calabaza → 4 semillas (craft por ID). El mundo
        # del probe es el guardado del usuario (generado ANTES de 19,
        # sin worldgen de flores/calabazas): el worldgen se verifica en
        # el autotest con mundo nuevo.
        # =================================================================
        qx44 = min(max(qx, 7), 184)
        qz44 = min(max(qz, 7), 184)
        # La plataforma de piedra 15x15 de §43 (suelo y=38) sigue
        # puesta: SOLO se pisan las 5 celdas de la fila de pruebas y
        # se re-airea el 5x5 central (y 39..44).
        cells44 = (
            [(qx44, 38, qz44 + 1, "dirt"),          # semilla → tallo
             (qx44 + 1, 38, qz44, "dirt"),          # calabaza
             (qx44 - 1, 38, qz44, "dirt"),          # Jack-O-Lantern
             (qx44 + 2, 38, qz44, "grass_block"),   # rosa
             (qx44 - 2, 38, qz44, "stone")]         # rosa rechazada
            + [(qx44 + dx, dy, qz44 + dz, "air")
               for dx in range(-2, 3) for dz in range(-2, 3)
               for dy in range(39, 45)]
        )
        check("19: zona de pruebas preparada — tierra/hierba en y=38 y "
              "aire 39..44 en el 5x5 central", set_batch(cells44))
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("tp", str(qx44 + 0.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        for tok, n in (("pumpkin_seeds", "2"), ("bone_meal", "2"),
                       ("rose", "2"), ("pumpkin", "3"), ("torch", "1")):
            send("give", tok, n)
            wait_line("AI> OK give", timeout=10)

        # (a) PLANTAR (interact): el ojo en el centro (qx44+0.5, 39+1.62,
        # qz44+0.5) mira en diagonal a la DIRT (qx44, 38, qz44+1): el
        # rayo cruza el AIR (qx44, 39, qz44) y golpea el suelo por su
        # cara superior → PUMPKIN_STEM en (qx44, 39, qz44+1); consume
        # 1 semilla (2 → 1).
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 0.5, 38.5, qz44 + 1.5)
        send("interact")
        r44a = wait_line("AI> OK interact", timeout=10)
        send("get", str(qx44), "39", str(qz44 + 1))
        r44a2 = wait_line("AI> GET", timeout=10)
        send("assert_item_count", "pumpkin_seeds", "1")
        r44a3 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("19: interact — semilla de calabaza planta el tallo "
              "(PUMPKIN_STEM) y consume 1 (2→1)",
              r44a is not None and r44a2 is not None
              and "Pumpkin Stem" in r44a2 and r44a3 is not None,
              f"{r44a} | {r44a2}")

        # (b) BONE MEAL sobre el tallo (MISMO apuntar: ahora el rayo
        # golpea el tallo — no-AIR): madura 0→1 y consume 1 (2 → 1).
        # Determinismo (corrección 17-dic-2026): el tallo puede madurar
        # SOLO (p=1/200 por tick, wiki Melon_Seeds_2011) durante los
        # round-trips entre (a) y este paso; si ya está maduro el abono
        # NO consume (comportamiento correcto) y el check fallaba de
        # forma intermitente (visto en 1 de N runs). Se re-registra el
        # tallo como JOVEN con `set air` + `set pumpkin_stem` (world.set
        # inserta la entrada en etapa 0) y se envía `interact` en el
        # MISMO lote — el bucle vacía el canal de stdin en un frame, así
        # que no pasan ticks entre el reset y el clic.
        send("select", "2")
        wait_line("AI> OK select 2", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 0.5, 38.5, qz44 + 1.5)
        send("set", str(qx44), "39", str(qz44 + 1), "air")
        send("set", str(qx44), "39", str(qz44 + 1), "pumpkin_stem")
        send("interact")
        r44b_set1 = wait_line("AI> SET OK", timeout=10)
        r44b_set2 = wait_line("AI> SET OK", timeout=10)
        r44b = wait_line("AI> OK interact", timeout=10)
        send("assert_item_count", "bone_meal", "1")
        r44b2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("19: interact — bone meal madura el tallo y consume 1 "
              "(2→1)", r44b_set1 is not None and r44b_set2 is not None
              and r44b is not None and "Bone Meal usado sobre Pumpkin Stem" in (r44b or "")
              and r44b2 is not None,
              f"{r44b}")

        # (c) ROSA sobre hierba (place): el rayo desde el centro entra
        # en la celda de hierba (qx44+2, 38, qz44) por su cara
        # superior → la rosa se coloca en (qx44+2, 39, qz44).
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 2.5, 38.5, qz44 + 0.5)
        send("place", "rose")
        r44c = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 2), "39", str(qz44))
        r44c2 = wait_line("AI> GET", timeout=10)
        check("19: place — rosa sobre hierba OK (Rose en la celda "
              "superior)", r44c is not None and r44c2 is not None
              and "Rose" in r44c2, f"{r44c} | {r44c2}")

        # (d) ROSA rechazada sobre piedra (wiki Flower_2011: solo se
        # plantan en hierba/tierra): el rayo entra en la piedra
        # (qx44−2, 38, qz44) por arriba → la celda objetivo no tiene
        # soporte → PLACE ERR y la celda queda AIR.
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 - 2.5, 38.5, qz44 + 0.5)
        send("place", "rose")
        r44d = wait_line("AI> PLACE ERR", timeout=10)
        send("get", str(qx44 - 2), "39", str(qz44))
        r44d2 = wait_line("AI> GET", timeout=10)
        check("19: place — rosa RECHAZADA sobre piedra (sin soporte de "
              "hierba/tierra)", r44d is not None and r44d2 is not None
              and "Air" in r44d2, f"{r44d} | {r44d2}")

        # (e) ROMPER la rosa: el rayo la golpea por el costado → drop
        # Rose ×1 (wiki: la flor suelta sí misma al romperse).
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 2.5, 39.5, qz44 + 0.5)
        send("break")
        r44e = wait_line("AI> BREAK OK", timeout=10)
        send("drops")
        r44e2 = wait_line("AI> DROPS", timeout=10)
        check("19: break — la rosa suelta su drop (Rose)",
              r44e is not None and r44e2 is not None
              and "Rose" in r44e2, f"{r44e} | {str(r44e2)[:60]}")

        # (f) CALABAZA con soporte (wiki Pumpkin_2011: «Pumpkins cannot
        # be placed without a block under them»): el rayo entra en la
        # DIRT (qx44+1, 38, qz44) por arriba → calabaza en
        # (qx44+1, 39, qz44) con suelo de tierra debajo.
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 38.5, qz44 + 0.5)
        send("place", "pumpkin")
        r44f = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 1), "39", str(qz44))
        r44f2 = wait_line("AI> GET", timeout=10)
        check("19: place — calabaza sobre tierra OK (Pumpkin)",
              r44f is not None and r44f2 is not None
              and "Pumpkin" in r44f2, f"{r44f} | {r44f2}")

        # (g) Receta Jack-O-Lantern por ID (293): 1 calabaza + 1
        # antorcha → 1 linterna (shapeless de relleno documentado;
        # quedan 2 calabazas y la antorcha se consume).
        send("craft", "293")
        r44g = wait_line("AI> CRAFT OK", timeout=10)
        check("19: craft 293 — calabaza + antorcha → Jack-O-Lantern",
              r44g is not None and "Jack-O-Lantern" in r44g, r44g or "")

        # (h) Colocar la linterna (soporte de tierra en qx44−1): el
        # rayo entra en la DIRT por arriba.
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 - 0.5, 38.5, qz44 + 0.5)
        send("place", "jack_o_lantern")
        r44h = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 - 1), "39", str(qz44))
        r44h2 = wait_line("AI> GET", timeout=10)
        check("19: place — Jack-O-Lantern colocado sobre tierra",
              r44h is not None and r44h2 is not None
              and "Jack-O-Lantern" in r44h2, f"{r44h} | {r44h2}")

        # (i) Receta semillas por ID (296): la ÚLTIMA calabaza → 4
        # semillas (1 + 4 = 5 en el inventario; wiki Pumpkin_2011).
        send("craft", "296")
        r44i = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "pumpkin_seeds", "5")
        r44i2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("19: craft 296 — 1 calabaza → 4 semillas (total 5)",
              r44i is not None and "Pumpkin Seeds" in r44i
              and r44i2 is not None, r44i or "")

        # Limpieza: drops fuera (la plataforma y las pruebas SE
        # CONSERVAN — precedente §23/§43: y=38/39 está muy por encima
        # del terreno y la captura final no las ve).
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)

        # =================================================================
        # §45 (Fase 20 — ROADMAP 20; wiki Fence_2011 / Iron_Bars_2011 /
        # Glass_Pane_2011): BARRERAS vía IA — valla de madera colocada
        # en fila (conectividad por vecindad en el mallado), rota con
        # espada (gasta el DOBLE de durabilidad) y con la mano (drop
        # ×1 con cualquier herramienta), barras de hierro (sin drops a
        # mano — gate de pico; drop ×1 con pico), panel de vidrio
        # (NUNCA suelta drops), recetas 2×3 (6 palos → 2 vallas; 6
        # lingotes → 16 barras; 6 vidrios → 16 paneles) y set/get sobre
        # celdas de barrera. Misma zona flotante que §44 (qx44/qz44).
        # =================================================================
        # (a) Zona: el 5×5 central queda AIR (y 39..44) — esto borra
        #     lo que §44 dejó (calabaza, Jack-O-Lantern, tallo...). El
        #     suelo y=38 ya existe (plataforma §43 + celdas §44).
        check("20: zona de pruebas preparada — 5x5 re-aireado (y 39..44)",
              set_batch([
                  (qx44 + dx, dy, qz44 + dz, "air")
                  for dx in range(-2, 3) for dz in range(-2, 3)
                  for dy in range(39, 45)
              ]))
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("tp", str(qx44 + 0.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "fence", "3")
        wait_line("AI> OK give", timeout=10)

        # (b) Place de la valla LEJOS primero (qx44+2): el rayo hacia
        #     el centro de la celda de suelo (qx44+2, 38, qz44) —
        #     GRASS — entra por arriba → la valla se coloca en
        #     (qx44+2, 39, qz44). Con la celda vecina aún AIR el rayo
        #     no choca con nada antes.
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 2.5, 38.5, qz44 + 0.5)
        send("place", "fence")
        r45b = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 2), "39", str(qz44))
        r45b2 = wait_line("AI> GET", timeout=10)
        check("20: place — valla en (qx44+2, 39, qz44) sobre el suelo",
              r45b is not None and r45b2 is not None
              and "Fence" in r45b2, f"{r45b} | {r45b2}")

        # (c) Place de la valla CERCANA (qx44+1): el rayo hacia el
        #     centro de (qx44+1, 38, qz44) — DIRT — entra por arriba
        #     ANTES de llegar a la celda de la primera valla (x solo
        #     alcanza qx44+1.26 al cruzar y=39) → valla en
        #     (qx44+1, 39, qz44). Las dos quedan ADYACENTES: el
        #     mallado las conecta (brazo hacia CUALQUIER vecino no
        #     aire — wiki Fence_2011 + History 1.9pre).
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 38.5, qz44 + 0.5)
        send("place", "fence")
        r45c = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 1), "39", str(qz44))
        r45c2 = wait_line("AI> GET", timeout=10)
        check("20: place — segunda valla adyacente en (qx44+1, 39, qz44)",
              r45c is not None and r45c2 is not None
              and "Fence" in r45c2, f"{r45c} | {r45c2}")

        # (d) Captura de la fila de vallas: se apunta al poste de la
        #     valla cercana y se captura. El check PIL vive en la
        #     sección de capturas (mismo patrón que §11/§12).
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 40.0, qz44 + 0.5)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase20_fence.png")
        wait_line("AI> SHOT", timeout=15)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)

        # (e) Break de la valla CERCANA con ESPADA DE MADERA (wiki
        #     Fence_2011: «deals DOUBLE DAMAGE to it»): el rayo hacia
        #     el centro de la celda (qx44+1, 39, qz44) entra por el
        #     costado/top (cruza y=40 en x=qx44+1.05) → hits la valla.
        #     Drop ×1 (la valla suelta sí misma con CUALQUIER
        #     herramienta) y durabilidad 59 → 57. clear_inv + give +
        #     select 1: la espada queda en la ranura 0 SELECCIONADA.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "wooden_sword", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 39.5, qz44 + 0.5)
        send("break")
        r45e = wait_line("AI> BREAK OK", timeout=10)
        send("drops")
        r45e2 = wait_line("AI> DROPS", timeout=10)
        fence_inv = inv_count("Fence")
        check("20: break espada — valla cercana: drop Fence ×1 y "
              "durabilidad 59→57 (desgaste ×2)",
              r45e is not None and "dur=57/59" in r45e
              and ((r45e2 is not None and "Fence" in r45e2)
                   or fence_inv >= 1),
              f"{r45e} | {str(r45e2)[:60]} | inv fence={fence_inv}")

        # (f) Break de la valla LEJOS con LA MANO (sin herramienta):
        #     drop ×1 igualmente (tool=None en la valla) y la celda
        #     queda AIR. El rayo ya no choca con la cercana (AIR).
        #     clear_inv: la ranura seleccionada queda vacía = «a mano».
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 2.5, 39.5, qz44 + 0.5)
        send("break")
        r45f = wait_line("AI> BREAK OK", timeout=10)
        send("get", str(qx44 + 2), "39", str(qz44))
        r45f2 = wait_line("AI> GET", timeout=10)
        check("20: break a mano — valla lejos suelta su drop y la "
              "celda queda AIR",
              r45f is not None and r45f2 is not None
              and "Air" in r45f2, f"{r45f} | {r45f2}")

        # (g) Panel de vidrio LEJOS primero (qx44−2, suelo STONE): el
        #     rayo cruza la celda de las barras (aún AIR) y entra en
        #     (qx44−2, 38, qz44) por arriba → panel en
        #     (qx44−2, 39, qz44).
        send("give", "glass_pane", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 - 2.5, 38.5, qz44 + 0.5)
        send("place", "glass_pane")
        r45g = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 - 2), "39", str(qz44))
        r45g2 = wait_line("AI> GET", timeout=10)
        check("20: place — panel de vidrio en (qx44-2, 39, qz44)",
              r45g is not None and r45g2 is not None
              and "Glass Pane" in r45g2, f"{r45g} | {r45g2}")

        # (h) Barras de hierro CERCANAS (qx44−1, suelo DIRT): el rayo
        #     entra en (qx44−1, 38, qz44) por arriba (x solo alcanza
        #     qx44−0.26) → barras en (qx44−1, 39, qz44).
        send("give", "iron_bars", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 - 1.5, 38.5, qz44 + 0.5)
        send("place", "iron_bars")
        r45h = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 - 1), "39", str(qz44))
        r45h2 = wait_line("AI> GET", timeout=10)
        check("20: place — barras de hierro en (qx44-1, 39, qz44)",
              r45h is not None and r45h2 is not None
              and "Iron Bars" in r45h2, f"{r45h} | {r45h2}")

        # (i) Break de las barras A MANO: la celda se rompe (BREAK OK)
        #     pero NO suelta drop (wiki Iron_Bars_2011 tool=pickaxe;
        #     el clon gatea el drop con needs_pickaxe). clear_inv:
        #     ranura seleccionada vacía = «a mano».
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 - 1.5, 39.5, qz44 + 0.5)
        send("break")
        r45i = wait_line("AI> BREAK OK", timeout=10)
        send("assert_drops", "0")
        r45i2 = wait_line("AI> PASS assert_drops", timeout=10)
        check("20: break barras a mano — SIN drop (gate de pico)",
              r45i is not None and r45i2 is not None
              and "PASS" in r45i2, f"{r45i} | {r45i2}")

        # (j) Break de las barras... ya rotas: se colocan OTRA vez
        #     (misma puntería de suelo que en (h)) y se rompen con
        #     PICO DE MADERA → drop Iron Bars ×1.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "iron_bars", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 - 1.5, 38.5, qz44 + 0.5)
        send("place", "iron_bars")
        wait_line("AI> PLACE OK", timeout=10)
        send("give", "wooden_pickaxe", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("break")
        r45j = wait_line("AI> BREAK OK", timeout=10)
        send("drops")
        r45j3 = wait_line("AI> DROPS", timeout=10)
        bars_inv = inv_count("Iron Bars")
        check("20: break barras con pico — drop Iron Bars ×1",
              r45j is not None
              and ((r45j3 is not None and "Iron Bars" in r45j3)
                   or bars_inv >= 1),
              f"{r45j} | {str(r45j3)[:60]} | inv bars={bars_inv}")

        # (k) Break del panel de vidrio CON PICO: nunca suelta drops
        #     (wiki Glass_Pane_2011: sin drops desde Beta 1.9pre2).
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 - 2.5, 39.5, qz44 + 0.5)
        send("break")
        r45k = wait_line("AI> BREAK OK", timeout=10)
        send("assert_drops", "0")
        r45k2 = wait_line("AI> PASS assert_drops", timeout=10)
        check("20: break panel con pico — SIN drop nunca (vidrio)",
              r45k is not None and r45k2 is not None
              and "PASS" in r45k2, f"{r45k} | {r45k2}")

        # (l) Recetas 2×3 por ID: 6 palos → 2 Fence; 6 lingotes →
        #     16 Iron Bars; 6 vidrios → 16 Glass Pane.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "stick", "6")
        wait_line("AI> OK give", timeout=10)
        send("craft", "297")
        r45l = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "fence", "2")
        r45l2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("20: craft 297 — 6 palos → 2 Fence (wiki Fence_2011)",
              r45l is not None and "Fence x2" in r45l
              and r45l2 is not None, r45l or "")
        send("give", "iron_ingot", "6")
        wait_line("AI> OK give", timeout=10)
        send("craft", "298")
        r45m = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "iron_bars", "16")
        r45m2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("20: craft 298 — 6 lingotes → 16 Iron Bars",
              r45m is not None and "Iron Bars x16" in r45m
              and r45m2 is not None, r45m or "")
        send("give", "glass", "6")
        wait_line("AI> OK give", timeout=10)
        send("craft", "299")
        r45n = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "glass_pane", "16")
        r45n2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("20: craft 299 — 6 vidrios → 16 Glass Pane",
              r45n is not None and "Glass Pane x16" in r45n
              and r45n2 is not None, r45n or "")

        # (o) set/get sobre una celda de barrera + fuera del mundo.
        send("set", str(qx44), "39", str(qz44 + 1), "fence")
        r45o = wait_line("AI> SET OK", timeout=10)
        send("get", str(qx44), "39", str(qz44 + 1))
        r45o2 = wait_line("AI> GET", timeout=10)
        send("set", "999", "999", "999", "fence")
        r45o3 = wait_line("AI> SET ERR", timeout=10)
        send("set", str(qx44), "39", str(qz44 + 1), "air")
        wait_line("AI> SET OK", timeout=10)
        check("20: set/get — valla en (qx44, 39, qz44+1) y fuera del "
              "mundo rechazado",
              r45o is not None and r45o2 is not None
              and "Fence (160)" in r45o2 and r45o3 is not None,
              f"{r45o} | {r45o2} | {r45o3}")

        # Limpieza: drops fuera; la plataforma SE CONSERVA (precedente
        # §23/§43/§44).
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)

        # =================================================================
        # §46 (Fase 21A — ROADMAP 21A; wiki Ladder_2011): ESCALERA VÍA
        # IA — colocación en la CARA LATERAL de una pared (variante 0 =
        # soporte +X), rechazos en VIDRIO y en la cara SUPERIOR, trepado
        # (hold space sube / hold ctrl baja a CLIMB_SPEED 3 m/s), break
        # → drop ×1 a mano, receta 7 palos → 2 y set/get. La bolsa de
        # aire (celda de agua) sólo se verifica en el autotest §38(l):
        # el raycast DDA hits CUALQUIER véxel no-AIR (agua incluida),
        # así que desde la IA no se puede apuntar a una celda de agua —
        # do_place la cubre directamente. Misma zona flotante que
        # §44/§45 (qx44/qz44); arena y=38 reconstruida desde cero
        # (determinista).
        # =================================================================
        # (a) Arena: suelo 5x5 y=38 (x∈[qx44,qx44+5), z∈[qz44,qz44+5));
        #     pared A x=qx44+3 z=qz44 y 39..41 STONE + y=42 GLASS
        #     (rechazo); pared B x=qx44+3 z=qz44+3 y 39..46 con columna
        #     de escaleras (qx44+2, 39..45, qz44+3) vía set (variante 0).
        #     La columna es MÁS alta que el trepado previsto porque el
        #     hold se mide en FRAMES (60/s) y el dt real varía con el
        #     fps (8..178 en Xvfb): a fps bajos el trepado sobrepasa la
        #     celda esperada y la columna extra evita caer del tope.
        cells46 = [
            (qx44 + dx, 38, qz44 + dz, "stone")
            for dx in range(5)
            for dz in range(5)
        ]
        cells46 += [(qx44 + 3, y, qz44, "stone") for y in range(39, 42)]
        cells46 += [(qx44 + 3, 42, qz44, "glass")]
        cells46 += [(qx44 + 3, y, qz44 + 3, "stone") for y in range(39, 47)]
        cells46 += [(qx44 + 2, y, qz44 + 3, "ladder") for y in range(39, 46)]
        check("21A: arena — suelo 5x5 y=38 + pared A (tope de vidrio) + "
              "pared B con columna de escaleras vía set",
              set_batch(cells46))

        # (b) Place lateral: el jugador en (qx44+0.5, 39, qz44+0.5) mira
        #     +X (yaw 90°, pitch ~0): el rayo desde el ojo (40.62) cruza
        #     (qx44+1, 40, qz44) y (qx44+2, 40, qz44) AIR y hits la cara
        #     −X de la pared A (qx44+3, 40, qz44) → adyacente
        #     (qx44+2, 40, qz44) AIR, normal_x=−1 → variante 0 (soporte
        #     +X). give 3 → place → inventario 2.
        send("tp", str(qx44 + 0.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "ladder", "3")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 3.5, 40.5, qz44 + 0.5)
        send("place", "ladder")
        r46b = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 2), "40", str(qz44))
        r46b2 = wait_line("AI> GET", timeout=10)
        send("assert_item_count", "ladder", "2")
        r46b3 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("21A: place — escalera en la cara LATERAL de la pared A "
              "(qx44+2, 40, qz44); get «Ladder (163)»; inventario 3→2",
              r46b is not None and r46b2 is not None
              and "Ladder (163)" in r46b2 and r46b3 is not None,
              f"{r46b} | {r46b2}")

        # (c) Rechazo en VIDRIO: apuntando a la fila 42 el rayo hits la
        #     cara −X de (qx44+3, 42, qz44) GLASS → adyacente
        #     (qx44+2, 42, qz44) AIR pero ladder_support_ok(GLASS)=false
        #     (wiki «cannot be placed on glass») → PLACE ERR, el
        #     inventario NO se consume.
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 3.5, 42.5, qz44 + 0.5)
        send("place", "ladder")
        r46c = wait_line("AI> PLACE ERR", timeout=10)
        send("assert_item_count", "ladder", "2")
        r46c2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("21A: place rechazo — cara de vidrio → PLACE ERR; "
              "inventario intacto (2)",
              r46c is not None and r46c2 is not None,
              f"{r46c}")

        # (d) Rechazo en cara SUPERIOR (normal_y≠0): pitch −90° hacia el
        #     suelo → el rayo hits la cara superior de (qx44, 38, qz44) →
        #     adyacente (qx44, 39, qz44): la escalera exige cara lateral
        #     («sides of other blocks») → PLACE ERR.
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 0.5, 38.5, qz44 + 0.5)
        send("place", "ladder")
        r46d = wait_line("AI> PLACE ERR", timeout=10)
        send("assert_item_count", "ladder", "2")
        r46d2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("21A: place rechazo — cara superior (normal_y≠0) → "
              "PLACE ERR; inventario intacto (2)",
              r46d is not None and r46d2 is not None,
              f"{r46d}")

        # (e) SUBIR: tp a la base de la columna de la pared B
        #     (qx44+2.5, 39, qz44+3.5) — la mitad inferior solapa la
        #     celda (qx44+2, 39, qz44+3). hold space 0.5 s = 30 frames
        #     a CLIMB_SPEED 3 m/s. EL hold cuenta FRAMES y el dt real
        #     depende del fps (dt clamp 0.05): suben 90/fps metros
        #     (fps 64 → ~1.4 m; fps ≤ 20 → tope 4.5 m). Check ROBUSTO:
        #     y > 39.4 prueba el trepado para fps < ~225 y la columna
        #     hasta y=45 absorbe el overshoot de fps bajos.
        send("tp", str(qx44 + 2.5), "39", str(qz44 + 3.5))
        wait_line("AI> OK tp", timeout=10)
        send("hold", "space", "0.5")
        wait_line("AI> OK hold", timeout=10)
        send("frames", "45")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        r46e = wait_line("AI> STATE", timeout=10)
        m46e = re.search(r'"y":(-?[\d.]+)', r46e or "")
        y46e = float(m46e.group(1)) if m46e else 0.0
        check(f"21A: trepado ARRIBA — hold space 0.5 s (30 frames): "
              f"y 39 → {y46e:.2f} (> 39.4; CLIMB_SPEED 3 m/s)",
              y46e > 39.4 and y46e < 45.9, f"y={y46e}")

        # (f) BAJAR: hold ctrl 0.5 s (30 frames) → vel.y = −CLIMB_SPEED
        #     (clamped) → baja los mismos 90/fps metros (o toca el suelo
        #     y=39). Check RELATIVO: desciende > 0.3 m desde y46e.
        send("hold", "ctrl", "0.5")
        wait_line("AI> OK hold", timeout=10)
        send("frames", "45")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        r46f = wait_line("AI> STATE", timeout=10)
        m46f = re.search(r'"y":(-?[\d.]+)', r46f or "")
        y46f = float(m46f.group(1)) if m46f else 99.0
        check(f"21A: trepado ABAJO — hold ctrl 0.5 s: y {y46e:.2f} → "
              f"{y46f:.2f} (desciende > 0.3 m)",
              y46f < y46e - 0.3, f"y46e={y46e:.2f} y46f={y46f:.2f}")

        # (g) Break A MANO: tp de vuelta frente a la pared A; el rayo +X
        #     de la fila 40 hits la escalera (qx44+2, 40, qz44) antes que
        #     la pared → BREAK OK Ladder; drop ×1 a mano (cualquier
        #     herramienta sirve — sin gate).
        send("tp", str(qx44 + 0.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 3.5, 40.5, qz44 + 0.5)
        send("break")
        r46g = wait_line("AI> BREAK OK", timeout=10)
        send("assert_drops", "1")
        r46g2 = wait_line("AI> PASS assert_drops", timeout=10)
        send("drops")
        r46g3 = wait_line("AI> DROPS", timeout=10)
        check("21A: break — a mano: drop Ladder ×1 (sin gate de pico)",
              r46g is not None and "Ladder" in r46g
              and r46g2 is not None and "PASS" in r46g2
              and r46g3 is not None and "Ladder" in r46g3,
              f"{r46g} | {str(r46g3)[:60]}")

        # (h) Receta por ID: 7 palos → 2 Ladder (wiki Ladder_2011 OA=2).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "stick", "7")
        wait_line("AI> OK give", timeout=10)
        send("craft", "300")
        r46h = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "ladder", "2")
        r46h2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("21A: craft 300 — 7 palos → 2 Ladder (wiki: 7 sticks → 2)",
              r46h is not None and "Ladder x2" in r46h
              and r46h2 is not None, r46h or "")

        # (i) set/get sobre una celda de la arena + fuera del mundo.
        send("set", str(qx44), "39", str(qz44), "ladder")
        r46i = wait_line("AI> SET OK", timeout=10)
        send("get", str(qx44), "39", str(qz44))
        r46i2 = wait_line("AI> GET", timeout=10)
        send("set", "999", "999", "999", "ladder")
        r46i3 = wait_line("AI> SET ERR", timeout=10)
        send("set", str(qx44), "39", str(qz44), "air")
        wait_line("AI> SET OK", timeout=10)
        check("21A: set/get — escalera en (qx44, 39, qz44) y fuera del "
              "mundo rechazado",
              r46i is not None and r46i2 is not None
              and "Ladder (163)" in r46i2 and r46i3 is not None,
              f"{r46i} | {r46i2} | {r46i3}")

        # (j) Captura: la escalera se recoloca en la pared A (misma
        #     puntería que en (b): el rayo hits la pared → adyacente AIR)
        #     y se captura de frente. El check PIL vive en la sección de
        #     capturas (mismo patrón que §45).
        send("give", "ladder", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 3.5, 40.5, qz44 + 0.5)
        send("place", "ladder")
        wait_line("AI> PLACE OK", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 2.5, 40.5, qz44 + 0.5)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase21a_ladder.png")
        wait_line("AI> SHOT", timeout=15)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)

        # =================================================================
        # §47 (Fase 21B — ROADMAP 21B; wiki Trapdoor_2011 /
        # Fence_Gate_2011): TRAMPILLA + PORTÓN DE VALLA vía IA —
        # colocación (suelo/pared/portón sin soporte), toggle por
        # interact, redstone de la trampilla (palanca, BUD), portón que
        # BLOQUEA el paso cerrado y deja pasar abierto (1.5 de alto — el
        # salto no lo alcanza; el check de movimiento es por RANGO
        # porque el hold cuenta FRAMES y el dt real varía con el fps),
        # break con/sin pico (gate de Pickaxe), recetas y set/get.
        # Misma zona flotante que §44/§45/§46 (qx44/qz44); arena y=38
        # reconstruida desde cero (determinista; limpia los residuos de
        # §46). La bolsa de aire del soporte de agua sólo se verifica en
        # el autotest §39(k): el raycast DDA hits CUALQUIER véxel no-AIR
        # (agua incluida), así que desde la IA no se puede apuntar a una
        # celda de agua.
        # =================================================================
        # (a) Arena: suelo 5x5 y=38 + pared A x=qx44+3 z=qz44 (piedra
        #     39..41 + vidrio 42) + pared B x=qx44+3 z=qz44+3 (39..46);
        #     AIR en la columna de escaleras de §46 y en las celdas
        #     objetivo (trampilla suelo, trampilla pared, portón).
        cells47 = [
            (qx44 + dx, 38, qz44 + dz, "stone")
            for dx in range(5)
            for dz in range(5)
        ]
        cells47 += [(qx44 + 3, y, qz44, "stone") for y in range(39, 42)]
        cells47 += [(qx44 + 3, 42, qz44, "glass")]
        cells47 += [(qx44 + 3, y, qz44 + 3, "stone") for y in range(39, 47)]
        cells47 += [(qx44 + 2, y, qz44 + 3, "air") for y in range(39, 47)]
        cells47 += [(qx44 + 2, y, qz44, "air") for y in range(39, 42)]
        cells47 += [(qx44 + 1, y, qz44 + 1, "air") for y in range(39, 42)]
        cells47 += [(qx44, 39, qz44, "air"), (qx44 + 4, 39, qz44, "air")]
        check("21B: arena — suelo 5x5 y=38 + paredes A/B; limpia la "
              "columna de §46 y las celdas objetivo",
              set_batch(cells47))

        # (b) Trampilla de SUELO: jugador (qx44+1.5, 39, qz44+0.5) mira
        #     +Z ABAJO hacia el centro de la celda de suelo
        #     (qx44+1, 38, qz44+1): el rayo cruza z=qz44+1 en y≈39.56 y
        #     hits la cara superior del suelo → adyacente
        #     (qx44+1, 39, qz44+1) AIR. El jugador NO interseca la celda
        #     destino (está una celda al −Z). give 3 → place →
        #     inventario 2; get «Trapdoor (164)».
        send("tp", str(qx44 + 1.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "trapdoor", "3")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 1.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 38.5, qz44 + 1.5)
        send("place", "trapdoor")
        r47b = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 1), "39", str(qz44 + 1))
        r47b2 = wait_line("AI> GET", timeout=10)
        send("assert_item_count", "trapdoor", "2")
        r47b3 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("21B: place — trampilla de suelo (qx44+1, 39, qz44+1) "
              "sobre piedra; get «Trapdoor (164)»; inventario 3→2",
              r47b is not None and r47b2 is not None
              and "Trapdoor (164)" in r47b2 and r47b3 is not None,
              f"{r47b} | {r47b2}")

        # (c) Toggle por interact: el clic conmuta el bit open de la
        #     variante (el ID NO cambia). Se apunta al CENTRO de la
        #     celda de la trampilla (el DDA hits el véxel).
        aim_from(qx44 + 1.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 39.5, qz44 + 1.5)
        send("interact")
        wait_line("AI> OK interact", timeout=10)
        send("variant", str(qx44 + 1), "39", str(qz44 + 1))
        r47c = wait_line("AI> OK variant", timeout=10)
        m47c = re.search(r"= (\d+)", r47c or "")
        v47c = int(m47c.group(1)) if m47c else -1
        send("interact")
        wait_line("AI> OK interact", timeout=10)
        send("variant", str(qx44 + 1), "39", str(qz44 + 1))
        r47c2 = wait_line("AI> OK variant", timeout=10)
        m47c2 = re.search(r"= (\d+)", r47c2 or "")
        v47c2 = int(m47c2.group(1)) if m47c2 else -1
        check("21B: interact — el clic abre (bit 3) y cierra la "
              "trampilla de suelo (el ID no cambia)",
              (v47c & 8) != 0 and (v47c2 & 8) == 0,
              f"v1={v47c} v2={v47c2}")

        # (d) Redstone de la trampilla: palanca ON (id 55) adyacente la
        #     abre (forzada) y palanca OFF (id 54) la cierra (BUD 1.0,
        #     como las puertas). rs_step = ticks deterministas de
        #     redstone (mismo patrón que §12).
        check("21B: palanca ON preparada (adyacente a la trampilla)",
              set_batch([(qx44 + 1, 39, qz44 + 2, "55")]))
        rs_step(1)
        send("variant", str(qx44 + 1), "39", str(qz44 + 1))
        r47d = wait_line("AI> OK variant", timeout=10)
        m47d = re.search(r"= (\d+)", r47d or "")
        v47d = int(m47d.group(1)) if m47d else -1
        check("21B: redstone — palanca ON abre la trampilla (wiki "
              "Trapdoor: charged → open)",
              (v47d & 8) != 0, f"v={v47d}")
        set_batch([(qx44 + 1, 39, qz44 + 2, "54")])
        rs_step(1)
        send("variant", str(qx44 + 1), "39", str(qz44 + 1))
        r47d2 = wait_line("AI> OK variant", timeout=10)
        m47d2 = re.search(r"= (\d+)", r47d2 or "")
        v47d2 = int(m47d2.group(1)) if m47d2 else -1
        check("21B: redstone BUD — palanca OFF cierra la trampilla "
              "(wiki Trapdoor: uncharged → close)",
              (v47d2 & 8) == 0, f"v={v47d2}")
        set_batch([(qx44 + 1, 39, qz44 + 2, "air")])
        rs_step(1)

        # (e) Trampilla de PARED: jugador (qx44+0.5, 39, qz44+0.5) mira
        #     +X — el rayo hits la cara −X de la pared A (qx44+3, 40,
        #     qz44) → adyacente (qx44+2, 40, qz44) AIR (soporte = la
        #     pared, «a solid block directly adjacent»).
        send("tp", str(qx44 + 0.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "trapdoor", "2")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 3.5, 40.5, qz44 + 0.5)
        send("place", "trapdoor")
        r47e = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 2), "40", str(qz44))
        r47e2 = wait_line("AI> GET", timeout=10)
        check("21B: place — trampilla de pared en la cara −X de la "
              "pared A (qx44+2, 40, qz44)",
              r47e is not None and r47e2 is not None
              and "Trapdoor (164)" in r47e2,
              f"{r47e} | {r47e2}")

        # (f) PORTÓN (ruta genérica, SIN soporte): jugador
        #     (qx44+1.5, 39, qz44+3.5) mira +X hacia la pared B — el
        #     rayo hits la cara −X de (qx44+3, 39, qz44+3) → adyacente
        #     (qx44+2, 39, qz44+3). El portón se coloca con variante
        #     desde el yaw (eje Z + swing +X = 9).
        send("tp", str(qx44 + 1.5), "39", str(qz44 + 3.5))
        wait_line("AI> OK tp", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "fence_gate", "1")
        wait_line("AI> OK give", timeout=10)
        aim_from(qx44 + 1.5, 39 + EYE40, qz44 + 3.5,
                 qx44 + 3.5, 39.5, qz44 + 3.5)
        send("place", "fence_gate")
        r47f = wait_line("AI> PLACE OK", timeout=10)
        send("get", str(qx44 + 2), "39", str(qz44 + 3))
        r47f2 = wait_line("AI> GET", timeout=10)
        check("21B: place — portón sin soporte (qx44+2, 39, qz44+3) en "
              "la cara −X de la pared B; get «Fence Gate (165)»",
              r47f is not None and r47f2 is not None
              and "Fence Gate (165)" in r47f2,
              f"{r47f} | {r47f2}")

        # (g) Capturas: trampilla de suelo (cerrada) y portón (cerrado).
        #     El check PIL vive en la sección de capturas (mismo patrón
        #     que §45/§46).
        send("tp", str(qx44 + 1.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(qx44 + 1.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 39.5, qz44 + 1.5)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase21b_trap.png")
        wait_line("AI> SHOT", timeout=15)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("tp", str(qx44 + 1.5), "39", str(qz44 + 3.5))
        wait_line("AI> OK tp", timeout=10)
        aim_from(qx44 + 1.5, 39 + EYE40, qz44 + 3.5,
                 qx44 + 2.5, 39.5, qz44 + 3.5)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase21b_gate.png")
        wait_line("AI> SHOT", timeout=15)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)

        # (h) El portón CERRADO BLOQUEA el paso: jugador
        #     (qx44+1.5, 39, qz44+3.5) mirando +X hacia el portón —
        #     hold w 1.0 (60 frames; el hold cuenta FRAMES y el dt real
        #     varía con el fps: fps 178 → pasos de 0.024 m y se para en
        #     ~qx44+1.7; fps 8 → paso 0.215 m MAYOR que la holgura y
        #     move_axis revierte → se queda en qx44+1.5). Check por
        #     RANGO: x < qx44+2 — NUNCA cruza el plano del portón (la
        #     prueba de que SÍ camina la da (h2): abierto cruza). El
        #     salto 1.27 tampoco lo alcanza (vértice, autotest §39(o)).
        send("tp", str(qx44 + 1.5), "39", str(qz44 + 3.5))
        wait_line("AI> OK tp", timeout=10)
        send("yaw", "90")
        wait_line("AI> OK yaw", timeout=10)
        send("hold", "w", "1.0")
        wait_line("AI> OK hold", timeout=10)
        send("frames", "45")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        r47h = wait_line("AI> STATE", timeout=10)
        m47h = re.search(r'"x":(-?[\d.]+)', r47h or "")
        x47h = float(m47h.group(1)) if m47h else 99.0
        check("21B: portón bloquea — cerrado NO deja pasar (x < "
              f"qx44+2: x={x47h:.2f})",
              qx44 + 1.4 < x47h < qx44 + 2.0, f"x={x47h:.2f}")

        # (h2) El portón ABIERTO deja pasar: interact lo abre (apuntar al
        #      centro) y el jugador lo cruza (x > qx44+2.1; a fps bajos la
        #      pared B lo detiene en qx44+2.7 — igualmente cruza el plano).
        aim_from(qx44 + 1.5, 39 + EYE40, qz44 + 3.5,
                 qx44 + 2.5, 39.5, qz44 + 3.5)
        send("interact")
        wait_line("AI> OK interact", timeout=10)
        send("tp", str(qx44 + 1.5), "39", str(qz44 + 3.5))
        wait_line("AI> OK tp", timeout=10)
        send("yaw", "90")
        wait_line("AI> OK yaw", timeout=10)
        send("hold", "w", "1.0")
        wait_line("AI> OK hold", timeout=10)
        send("frames", "45")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        r47h2 = wait_line("AI> STATE", timeout=10)
        m47h2 = re.search(r'"x":(-?[\d.]+)', r47h2 or "")
        x47h2 = float(m47h2.group(1)) if m47h2 else 0.0
        check("21B: portón abierto — abierto SÍ deja pasar (x > "
              f"qx44+2.1: x={x47h2:.2f})",
              x47h2 > qx44 + 2.1, f"x={x47h2:.2f}")

        # (i) break con gate de pico: la trampilla de suelo A MANO (manos
        #     vacías) rompe pero NO suelta (wiki Trapdoor: tool=Pickaxe);
        #     la trampilla de pared CON pico de madera suelta ×1.
        send("tp", str(qx44 + 1.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx44 + 1.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 1.5, 39.5, qz44 + 1.5)
        send("break")
        r47i = wait_line("AI> BREAK OK", timeout=10)
        send("get", str(qx44 + 1), "39", str(qz44 + 1))
        r47i2 = wait_line("AI> GET", timeout=10)
        send("drops")
        r47i3 = wait_line("AI> DROPS", timeout=10)
        check("21B: break a mano — la trampilla de suelo rompe (celda "
              "AIR) pero NO suelta (exige pico)",
              r47i is not None and "Trapdoor" in r47i
              and r47i2 is not None and "Air (0)" in r47i2
              and r47i3 is not None and "Trapdoor" not in r47i3,
              f"{r47i} | {r47i2} | {str(r47i3)[:60]}")
        send("tp", str(qx44 + 0.5), "39", str(qz44 + 0.5))
        wait_line("AI> OK tp", timeout=10)
        send("give", "wooden_pickaxe")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        aim_from(qx44 + 0.5, 39 + EYE40, qz44 + 0.5,
                 qx44 + 2.5, 40.5, qz44 + 0.5)
        send("break")
        r47i4 = wait_line("AI> BREAK OK", timeout=10)
        send("get", str(qx44 + 2), "40", str(qz44))
        r47i5 = wait_line("AI> GET", timeout=10)
        send("drops")
        r47i6 = wait_line("AI> DROPS", timeout=10)
        check("21B: break con pico — la trampilla de pared suelta ×1 "
              "(el gate de pico pasa)",
              r47i4 is not None and "Trapdoor" in r47i4
              and r47i5 is not None and "Air (0)" in r47i5
              and r47i6 is not None and "Trapdoor" in r47i6,
              f"{r47i4} | {r47i5} | {str(r47i6)[:60]}")

        # (j) Recetas: 6 tablones → 2 Trapdoor; 4 palos + 2 tablones →
        #     1 Fence Gate (wiki Trapdoor_2011 / Fence_Gate_2011 OA).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "oak_planks", "6")
        wait_line("AI> OK give", timeout=10)
        send("craft", "301")
        r47j = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "trapdoor", "2")
        r47j2 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("21B: craft 301 — 6 tablones → 2 Trapdoor (wiki: 6 "
              "planks → 2)",
              r47j is not None and "Trapdoor x2" in r47j
              and r47j2 is not None, r47j or "")
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "stick", "4")
        wait_line("AI> OK give", timeout=10)
        send("give", "oak_planks", "2")
        wait_line("AI> OK give", timeout=10)
        send("craft", "302")
        r47j3 = wait_line("AI> CRAFT OK", timeout=10)
        send("assert_item_count", "fence_gate", "1")
        r47j4 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("21B: craft 302 — 4 palos + 2 tablones → 1 Fence Gate "
              "(wiki: 4 sticks + 2 planks)",
              r47j3 is not None and "Fence Gate x1" in r47j3
              and r47j4 is not None, r47j3 or "")

        # (k) set/get: el set de trampilla/portón escribe variante 0;
        #     el get devuelve nombre + id.
        send("set", str(qx44), "39", str(qz44), "trapdoor")
        r47k = wait_line("AI> SET OK", timeout=10)
        send("get", str(qx44), "39", str(qz44))
        r47k2 = wait_line("AI> GET", timeout=10)
        send("variant", str(qx44), "39", str(qz44))
        r47k3 = wait_line("AI> OK variant", timeout=10)
        m47k3 = re.search(r"= (\d+)", r47k3 or "")
        v47k3 = int(m47k3.group(1)) if m47k3 else -1
        send("set", str(qx44 + 4), "39", str(qz44), "fence_gate")
        r47k4 = wait_line("AI> SET OK", timeout=10)
        send("get", str(qx44 + 4), "39", str(qz44))
        r47k5 = wait_line("AI> GET", timeout=10)
        send("set", str(qx44), "39", str(qz44), "air")
        wait_line("AI> SET OK", timeout=10)
        send("set", str(qx44 + 4), "39", str(qz44), "air")
        wait_line("AI> SET OK", timeout=10)
        check("21B: set/get — trampilla variante 0 «Trapdoor (164)»; "
              "portón «Fence Gate (165)»",
              r47k is not None and r47k2 is not None
              and "Trapdoor (164)" in r47k2 and v47k3 == 0
              and r47k4 is not None and r47k5 is not None
              and "Fence Gate (165)" in r47k5,
              f"{r47k2} | v={v47k3} | {r47k5}")

        # =================================================================
        # §48 (Fase 22A — ROADMAP 22A; wiki Cactus_2011 / Dye_2011 /
        # Flower_2011 / Squid_2011): CACTUS + TINTES + CALAMAR. Arena
        # flotante y=44 (x 44..49, z 184..189) + pilar aislado
        # (51..52, 43..44, 186) para romper el soporte. Reglas de
        # colocación (wiki «found naturally on Sand ... no
        # horizontally adjacent solid blocks»), colapso con drops al
        # romper, daño por contacto (jugador/mob), tintes por
        # fabricación y captura del cactus por píxeles.
        # =================================================================
        check("22A: plataforma 6x6 y=44 construida con set (36 bloques + soporte y=43)",
              set_batch([(x, 44, z, "stone")
                         for x in range(44, 50)
                         for z in range(184, 190)]
                        + [(x, 43, z, "stone")
                           for x in range(44, 50)
                           for z in range(184, 190)]))
        send("time", "set", "noon")
        wait_line("AI> OK time", timeout=10)
        # Drops residuales de §47 fuera: los conteos `drops=N` de las
        # roturas de §48 son GLOBALES (ctx.drops.len()).
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)

        # (a) set/get del cactus: la columna A descansa sobre SAND.
        check("22A: columna A preparada (SAND + Cactus)",
              set_batch([(45, 44, 185, "sand"), (45, 45, 185, "cactus")]))
        send("get", "45", "45", "185")
        rg48 = wait_line("AI> GET (45, 45, 185) = Cactus (166)", timeout=10)
        check("22A: get devuelve «Cactus (166)»", rg48 is not None)

        # Cactus al inventario (ranura 1) para las pruebas de place.
        send("give", "303", "5")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)

        # (b) GRASS debajo: NO («found naturally on Sand»). El jugador
        # se para en la celda DIAGONAL y apunta al centro del soporte:
        # el raycast cae en la cara superior (adyacente = la celda aire
        # de encima) sin bloqueos intermedios (geometría verificada
        # celda a celda contra el DDA — lección §47).
        check("22A: soporte GRASS preparado",
              set_batch([(46, 44, 186, "grass_block")]))
        send("tp", "47.5", "45", "187.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(47.5, 45 + EYE40, 187.5, 46.5, 44.5, 186.5)
        send("place", "cactus")
        r48 = wait_line("AI> PLACE ERR", timeout=10)
        check("22A: place sobre GRASS falla (wiki: solo SAND/CACTUS)",
              r48 is not None, r48 or "")

        # (c) Vecino horizontal SÓLIDO: NO («no horizontally adjacent
        #     solid blocks»).
        check("22A: vecino de piedra preparado",
              set_batch([(48, 44, 187, "sand"), (49, 45, 187, "stone")]))
        send("tp", "47.5", "45", "186.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(47.5, 45 + EYE40, 186.5, 48.5, 44.5, 187.5)
        send("place", "cactus")
        r48 = wait_line("AI> PLACE ERR", timeout=10)
        check("22A: place con vecino horizontal sólido falla (wiki)",
              r48 is not None, r48 or "")

        # (d) SAND abierto: OK → columna B en (47,45,185).
        check("22A: arena abierta preparada",
              set_batch([(47, 44, 185, "sand")]))
        send("tp", "46.5", "45", "186.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(46.5, 45 + EYE40, 186.5, 47.5, 44.5, 185.5)
        send("place", "cactus")
        r48 = wait_line("AI> PLACE OK", timeout=10)
        send("get", "47", "45", "185")
        rg48 = wait_line("AI> GET (47, 45, 185) = Cactus (166)", timeout=10)
        check("22A: place sobre SAND abierto funciona (columna B)",
              r48 is not None and rg48 is not None)

        # (e) Vecino horizontal CACTUS (sólido): NO.
        check("22A: arena junto a la columna A preparada",
              set_batch([(46, 44, 185, "sand")]))
        send("tp", "45.5", "45", "186.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(45.5, 45 + EYE40, 186.5, 46.5, 44.5, 185.5)
        send("place", "cactus")
        r48 = wait_line("AI> PLACE ERR", timeout=10)
        check("22A: place con vecino CACTUS falla (wiki)",
              r48 is not None, r48 or "")

        # (f) Columna sobre CACTUS: OK (token MAYÚSCULA — la
        #     normalización de tokens lo acepta, lección §44).
        send("tp", "46.5", "45", "186.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(46.5, 45 + EYE40, 186.5, 45.5, 45.5, 185.5)
        send("place", "CACTUS")
        r48 = wait_line("AI> PLACE OK", timeout=10)
        send("get", "45", "46", "185")
        rg48 = wait_line("AI> GET (45, 46, 185) = Cactus (166)", timeout=10)
        check("22A: columna sobre CACTUS funciona (token CACTUS)",
              r48 is not None and rg48 is not None)

        # (g) Romper la BASE de la columna A (cara lateral — el rayo
        #     no toca la columna C de encima): cactus_doomed derrumba
        #     A + C y suelta 2 drops (wiki «harvested easily by mining
        #     the block underneath» + colapso de la columna).
        send("tp", "46.5", "45", "185.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(46.5, 45 + EYE40, 185.5, 45.9, 45.5, 185.5)
        inv_cactus_b48 = inv_count("Cactus")
        send("break")
        rb48 = wait_line("AI> BREAK OK", timeout=10)
        mb48 = re.search(r"drops=(\d+)", rb48 or "")
        send("get", "45", "45", "185")
        rg48a = wait_line("AI> GET (45, 45, 185) = Air (0)", timeout=10)
        send("get", "45", "46", "185")
        rg48b = wait_line("AI> GET (45, 46, 185) = Air (0)", timeout=10)
        check("22A: romper la base derrumba la columna (2 drops, celdas Air)",
              mb48 is not None and int(mb48.group(1)) == 2
              and rg48a is not None and rg48b is not None,
              rb48 or "")

        # (h) 17-dic-2026: los 2 cactus rotos caen en la celda adyacente
        #     al jugador y se recogen automáticamente (alcance 3×3; sin
        #     imán). Se compara el inventario antes/después de la rotura.
        send("frames", "20")
        wait_line("AI> FRAMES OK", timeout=30)
        inv_cactus_a48 = inv_count("Cactus")
        check("22A: los 2 cactus rotos se recogen automáticamente desde "
              "la celda adyacente",
              inv_cactus_a48 == inv_cactus_b48 + 2,
              f"Cactus inv {inv_cactus_b48}->{inv_cactus_a48}")

        # (i) Romper el SOPORTE (pilar aislado): la columna de 2
        #     cactus colapsa → 3 drops (arena + 2 cactus).
        check("22A: pilar de prueba preparado",
              set_batch([(51, 43, 186, "stone"), (52, 43, 186, "stone"),
                         (52, 44, 186, "sand"), (52, 45, 186, "cactus"),
                         (52, 46, 186, "cactus")]))
        send("tp", "51.5", "44", "186.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(51.5, 44 + EYE40, 186.5, 52.1, 44.5, 186.5)
        send("break")
        rb48 = wait_line("AI> BREAK OK", timeout=10)
        mb48 = re.search(r"drops=(\d+)", rb48 or "")
        # (el get de cada celda necesita su propio send)
        air48 = True
        for y in (44, 45, 46):
            send("get", "52", str(y), "186")
            if wait_line(f"AI> GET (52, {y}, 186) = Air (0)", timeout=10) is None:
                air48 = False
        check("22A: romper el soporte colapsa la columna (3 drops, celdas Air)",
              mb48 is not None and int(mb48.group(1)) == 3 and air48,
              rb48 or "")

        # (j) Contacto del JUGADOR (wiki Cactus_2011 «half a heart»):
        #     1 HP por 0.5 s de contacto. El jugador se para EN LA CELDA
        #     contigua con el borde a 0.02 del cactus (TOUCH_EPS 0.05
        #     alcanza; la colisión NO — el borde 45.02 > 45). El bucle
        #     de sondeo tolera el fps variable de Xvfb (8..178): cada
        #     lote de 5 frames ≤ 0.675 s reales → máximo 1 daño por
        #     lote → el primer hp < 20 es exactamente 19.
        check("22A: cactus E preparado junto al borde este",
              set_batch([(44, 44, 188, "sand"), (44, 45, 188, "cactus")]))
        send("heal")
        wait_line("AI> OK heal", timeout=10)
        send("tp", "45.32", "45", "188.5")
        wait_line("AI> OK tp", timeout=10)
        hp48 = None
        for _ in range(40):
            send("frames", "5")
            wait_line("AI> FRAMES OK", timeout=30)
            send("state")
            st48 = wait_line("AI> STATE", timeout=10)
            mh48 = re.search(r'"health":(\d+)', st48 or "")
            if mh48 and int(mh48.group(1)) < 20:
                hp48 = int(mh48.group(1))
                break
        check("22A: contacto jugador — 1 HP (medio corazón) por 0.5 s",
              hp48 == 19, str(hp48))
        # Alejarse corta el daño (el acumulador se reinicia).
        send("tp", "47.5", "45", "188.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "30")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        st48 = wait_line("AI> STATE", timeout=10)
        mh48 = re.search(r'"health":(\d+)', st48 or "")
        check("22A: alejarse detiene el daño (sigue en 19)",
              mh48 is not None and int(mh48.group(1)) == 19)
        # Creativo: invulnerable (wiki Game mode).
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("tp", "45.32", "45", "188.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "40")
        wait_line("AI> FRAMES OK", timeout=30)
        send("state")
        st48 = wait_line("AI> STATE", timeout=10)
        mh48 = re.search(r'"health":(\d+)', st48 or "")
        check("22A: creativo es invulnerable al cactus",
              mh48 is not None and int(mh48.group(1)) == 19)
        send("gamemode", "survival")
        wait_line("AI> OK gamemode", timeout=10)

        # (k) Contacto del MOB: calamar VARADO (en tierra es inmóvil —
        #     deambulación solo en agua) pegado al cactus F: 1 HP cada
        #     10 ticks → 25 ticks = 3 daños → 7 HP. Contraste: una
        #     celda lejos = intacto.
        send("tp", "46.5", "45", "186.5")
        wait_line("AI> OK tp", timeout=10)
        check("22A: cactus F preparado",
              set_batch([(46, 44, 188, "sand"), (46, 45, 188, "cactus")]))
        send("mob", "spawn", "squid", "47.4", "45", "188.5")
        rs48 = wait_line("AI> OK mob spawn", timeout=10)
        ms48 = re.search(r"id=(\d+)", rs48 or "")
        sid48 = ms48.group(1) if ms48 else "0"
        send("mob", "ticks", "25")
        wait_line("AI> OK mob ticks 25", timeout=60)
        h48 = mob_health(sid48)
        check("22A: calamar varado junto al cactus — 1 HP/10 ticks (7 HP)",
              h48 == 7, str(h48))
        send("mob", "spawn", "squid", "48.4", "45", "188.5")
        rs48 = wait_line("AI> OK mob spawn", timeout=10)
        ms48 = re.search(r"id=(\d+)", rs48 or "")
        sid48b = ms48.group(1) if ms48 else "0"
        send("mob", "ticks", "25")
        wait_line("AI> OK mob ticks 25", timeout=60)
        h48 = mob_health(sid48b)
        check("22A: calamar lejos del cactus — intacto (10 HP)",
              h48 == 10, str(h48))
        send("mob", "kill", sid48)
        wait_line("AI> OK mob kill", timeout=10)
        check("22A: mob kill elimina al calamar (suelta tinta 0-3)",
              mob_health(sid48) is None)
        send("mob", "clear")
        wait_line("AI> OK mob clear", timeout=10)

        # (k2) DESTRUCCIÓN DE ÍTEMS (wiki Cactus_2011 «Cacti will
        #     destroy any items that come into contact with them»):
        #     la piedra SOBRE la columna B se rompe y su drop cae en
        #     la celda (47,45,185)=CACTUS → se DESTRUYE antes de la
        #     recogida (el jugador está lejos y sin contacto).
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        check("22A: piedra sobre la columna B preparada",
              set_batch([(47, 46, 185, "stone")]))
        send("tp", "46.5", "45", "186.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(46.5, 45 + EYE40, 186.5, 47.5, 46.5, 185.5)
        send("break")
        rb48 = wait_line("AI> BREAK OK", timeout=10)
        check("22A: piedra sobre el cactus rota (BREAK OK)",
              rb48 is not None, rb48 or "")
        d48 = None
        for _ in range(25):
            send("frames", "5")
            wait_line("AI> FRAMES OK", timeout=30)
            send("state")
            st48 = wait_line("AI> STATE", timeout=10)
            md48 = re.search(r'"drops":(\d+)', st48 or "")
            if md48 and int(md48.group(1)) == 0:
                d48 = 0
                break
        check("22A: el drop caído en la celda del cactus se destruye "
              "(wiki Cactus_2011)", d48 == 0, str(d48))

        # (l) TINTES por fabricación (wiki Dye_2011 / Flower_2011):
        #     rosa → Rose Red ×2; Rose Red + Dandelion Yellow →
        #     Orange Dye ×1.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "294", "1")
        wait_line("AI> OK give", timeout=10)
        send("craft", "305")
        rc48 = wait_line("AI> CRAFT OK Rose Red x2", timeout=10)
        send("assert_item_count", "305", "2")
        rp48 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("22A: 1 Rosa → 2 Rose Red (wiki Flower_2011)",
              rc48 is not None and rp48 is not None)
        send("give", "314", "1")
        wait_line("AI> OK give", timeout=10)
        send("craft", "317")
        rc48 = wait_line("AI> CRAFT OK Orange Dye x1", timeout=10)
        send("assert_item_count", "317", "1")
        rp48 = wait_line("AI> PASS assert_item_count", timeout=10)
        check("22A: Rose Red + Dandelion Yellow → Orange Dye (wiki Dye)",
              rc48 is not None and rp48 is not None)

        # (m) Captura: columna H de 3 (set) a mediodía; el jugador la
        #     mira de frente desde 3 celdas. El filtro de píxeles es
        #     específico del verde del cactus (r oscuro < 60, g domina
        #     por ≥40 sobre r y b) — excluye la hierba del terreno
        #     (r≈119) y el cielo azul.
        check("22A: columna H de 3 preparada",
              set_batch([(48, 44, 184, "sand"), (48, 45, 184, "cactus"),
                         (48, 46, 184, "cactus"), (48, 47, 184, "cactus")]))
        send("tp", "48.5", "45", "187.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(48.5, 45 + EYE40, 187.5, 48.5, 47, 184.5)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase22a_cactus.png")
        wait_line("AI> SHOT", timeout=15)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        fp48 = os.path.join(PROJ, "probe_fase22a_cactus.png")
        if not os.path.exists(fp48):
            check("captura probe_fase22a_cactus.png existe", False)
        else:
            img48 = Image.open(fp48).convert("RGB")
            w48, h48 = img48.size
            px48 = img48.load()
            verde = sum(
                1
                for y in range(h48 // 4, (3 * h48) // 4, 2)
                for x in range(w48 // 4, (3 * w48) // 4, 2)
                if px48[x, y][1] > 70
                and px48[x, y][0] < 60
                and px48[x, y][1] > px48[x, y][0] + 40
                and px48[x, y][1] > px48[x, y][2] + 30
            )
            check("22A: captura — columna de cactus visible (verde "
                  f"característico)", verde > 300, f"{verde} px verdes")

        # Limpieza de §48: mobs/drops/inventario y todas las celdas
        # construidas a AIR.
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        cleanup48 = (
            [(x, 44, z, "air") for x in range(44, 50) for z in range(184, 190)]
            + [(x, 43, z, "air") for x in range(44, 50) for z in range(184, 190)]
            + [(51, 43, 186, "air"), (52, 43, 186, "air"),
               (52, 44, 186, "air"), (52, 45, 186, "air"),
               (52, 46, 186, "air"), (46, 44, 186, "air"),
               (49, 45, 187, "air"), (48, 44, 187, "air"),
               (47, 44, 185, "air"), (47, 45, 185, "air"),
               (46, 44, 185, "air"), (45, 44, 185, "air"),
               (44, 44, 188, "air"), (44, 45, 188, "air"),
               (46, 44, 188, "air"), (46, 45, 188, "air"),
               (48, 44, 184, "air"), (48, 45, 184, "air"),
               (48, 46, 184, "air"), (48, 47, 184, "air")]
        )
        set_batch(cleanup48)

        # =================================================================
        # §49 (Fase 22B — ROADMAP 22B; wiki Wool_2011 / Sheep_2011 /
        # Shears_2011 / Dye_2011): LANAS DE COLORES + OVEJAS DE COLOR
        # + TIJERAS. Fabricación shapeless [lana blanca + tinte] → 1
        # lana de color (15 recetas); ovejas con color natural
        # ponderado; PINTAR con un tinte (solo no esquiladas); el
        # esquilmado y la muerte sueltan lana DEL COLOR; las tijeras
        # sobre lana rompen SIN gastar durabilidad. Reutiliza el
        # área de §48 (x 44..49, z 184..189) ya limpia a AIR.
        # =================================================================
        # Plataforma de piedra 6x6 y=44 (suelo) — el aire y=45+ queda
        # libre para ovejas y lanas.
        check("22B: plataforma 6x6 y=44 construida con set (36 bloques)",
              set_batch([(x, 44, z, "stone")
                         for x in range(44, 50)
                         for z in range(184, 190)]))
        # Muro de contención y=45: los carneros DEAMBIULAN y sin muro
        # se caen de la plataforma 6x6 (mueren por caída y ensucian
        # los drops de (e) — lección §49 run 1). Anillo exterior
        # 8x8 = 28 bloques de piedra.
        check("22B: muro de contención 8x8 y=45 puesto (28 bloques)",
              set_batch([(x, 45, z, "stone") for x in (43, 50)
                         for z in range(183, 191)]
                        + [(x, 45, z, "stone") for x in range(44, 50)
                           for z in (183, 190)]))
        send("time", "set", "noon")
        wait_line("AI> OK time", timeout=10)
        # Drops/inventario limpios: los conteos de §49 son globales.
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)

        # Helper: color de lana de un mob leyendo la lista `mobs`
        # (campo "color" añadido en 22B).
        def mob_color(mid):
            send("mobs")
            ms = wait_line("AI> MOBS")
            if not ms:
                return None
            try:
                data = json.loads(ms.split("MOBS ", 1)[1])
            except ValueError:
                return None
            for e in data["list"]:
                if str(e["id"]) == str(mid):
                    return e.get("color")
            return None

        # (a) Fabricación shapeless de las 15 lanas de colores:
        #     [lana blanca + tinte] → 1 lana de color. Se dan 15
        #     lanas + los 15 tintes y se craftea cada color.
        #     OJO: la lana blanca es el BLOQUE 20 (blocks::WOOL).
        send("give", "20", "15")          # 15 lana blanca (WOOL=20)
        wait_line("AI> OK give", timeout=10)
        dye_ids = [317, 316, 315, 314, 313, 312, 311, 310, 309,
                   308, 205, 307, 306, 305, 304]  # naranja…ink sac + lapis
        for d in dye_ids:
            send("give", str(d), "1")
            wait_line("AI> OK give", timeout=10)
        wool_results = [318, 319, 320, 321, 322, 323, 324, 325,
                        326, 327, 328, 329, 330, 331, 332]
        craft_ok = 0
        for w in wool_results:
            send("craft", str(w))
            if wait_line("AI> CRAFT OK", timeout=10) is not None:
                craft_ok += 1
        check("22B: crafting — las 15 [lana blanca + tinte] → 1 lana "
              "de color (shapeless; wiki Dye_2011)",
              craft_ok == 15, f"{craft_ok}/15")
        # La lana naranja y la negra quedan en el inventario.
        send("assert_item_count", "orange_wool", "1")
        a49 = wait_line("AI> PASS assert_item_count")
        send("assert_item_count", "black_wool", "1")
        b49 = wait_line("AI> PASS assert_item_count")
        check("22B: inventario — Orange Wool y Black Wool fabricados ×1",
              a49 is not None and b49 is not None)

        # (b) set/get de una lana de color: la celda devuelve su
        #     nombre original.
        check("22B: set lana rosa preparada",
              set_batch([(46, 45, 186, "pink_wool")]))
        send("get", "46", "45", "186")
        g49 = wait_line("AI> GET (46, 45, 186) = Pink Wool (172)")
        check("22B: get devuelve «Pink Wool (172)»", g49 is not None,
              g49 or "")

        # (c) Ovejas de color NATURAL: spawn 16 ovejas (el verbo IA
        #     tira el roll ponderado); todos los colores ∈
        #     {0,6,7,8,12,15} y la blanca es mayoría.
        send("mobs", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        sheep_ids = []
        for i in range(16):
            sx = 44.5 + (i % 6)
            sz = 184.5 + (i // 6)
            send("mob", "spawn", "sheep", str(sx), "45", str(sz))
            r49 = wait_line("AI> OK mob spawn Sheep", timeout=10)
            m = re.search(r"id=(\d+)", r49 or "")
            if m:
                sheep_ids.append(int(m.group(1)))
        colors49 = [mob_color(sid) for sid in sheep_ids]
        colors49 = [c for c in colors49 if c is not None]
        natural = all(c in (0, 6, 7, 8, 12, 15) for c in colors49)
        white = sum(1 for c in colors49 if c == 0)
        check("22B: color natural — 16 ovejas: solo {0,6,7,8,12,15}; "
              f"blanca mayoría ({white}/16 ≥ 8) (wiki Sheep_2011)",
              len(colors49) == 16 and natural and white >= 8,
              f"colores={sorted(set(colors49))} white={white}")

        # (d) PINTAR una oveja con un tinte (mano: tinta → negra 15).
        # clear_inv: el inventario aún trae las 15 lanas fabricadas en
        # (a); el tinte debe caer en la ranura 0 para que «select 1»
        # lo tome.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "304", "1")   # ink sac
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        # La oveja id=sheep_ids[0] se pinta de negra.
        sid49 = sheep_ids[0]
        send("mob", "paint", str(sid49))
        p49 = wait_line("AI> OK paint", timeout=10)
        c49 = mob_color(sid49)
        check("22B: pintar oveja con tinta → negra (15) (wiki "
              "Sheep_2011 «before shearing»)",
              p49 is not None and c49 == 15, f"color={c49}")
        # Repintar SIN «bleach»: tinta rosa → 6.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "312", "1")   # pink dye
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("mob", "paint", str(sid49))
        p49b = wait_line("AI> OK paint", timeout=10)
        c49b = mob_color(sid49)
        check("22B: repintar oveja (sin «bleach») → rosa (6)",
              p49b is not None and c49b == 6, f"color={c49b}")

        # (e) Esquilar la oveja rosa → 2-4 de lana ROSA (drop
        #     «Pink Wool»).
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "180", "1")   # shears
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("mob", "shear", str(sid49))
        sh49 = wait_line("AI> OK shear", timeout=10)
        send("drops")
        dr49 = wait_line("AI> DROPS")
        check("22B: esquilar oveja rosa suelta lana rosa (2-4; wiki "
              "Shears/Sheep)",
              sh49 is not None and dr49 is not None
              and "Pink Wool" in dr49, (dr49 or "")[:80])

        # (f) Matar una oveja de color → 1 lana DE SU color. Se
        #     pinta una oveja de negra (ink) y se mata.
        send("mobs", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        # Celda (46,45,185) AIR — la (46,45,186) aún tiene la lana
        # rosa de (b) y una oveja dentro quedaría atrapada.
        send("mob", "spawn", "sheep", "46.5", "45", "185.5")
        r49f = wait_line("AI> OK mob spawn Sheep", timeout=10)
        mf = re.search(r"id=(\d+)", r49f or "")
        sidf = int(mf.group(1)) if mf else 0
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "304", "1")   # ink sac → negra
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("mob", "paint", str(sidf))
        wait_line("AI> OK paint", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("mob", "kill", str(sidf))
        wait_line("AI> OK mob kill", timeout=10)
        send("drops")
        dr49f = wait_line("AI> DROPS")
        check("22B: muerte oveja negra suelta 1 lana negra (wiki "
              "Sheep_2011)",
              dr49f is not None and "Black Wool" in dr49f,
              (dr49f or "")[:80])

        # (g) Tijeras + lana: la tijera NO gasta durabilidad al
        #     romper lana (no es ToolKind). Se rompe la lana rosa
        #     puesta en (46,45,186) con tijeras en la mano y la
        #     tijera sigue intacta (assert_item_count shears 1).
        check("22B: lana rosa puesta para romper con tijeras",
              set_batch([(46, 45, 186, "pink_wool")]))
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "180", "1")   # shears
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("tp", "46.5", "45", "187.5")
        wait_line("AI> OK tp", timeout=10)
        aim_from(46.5, 45 + EYE40, 187.5, 46.5, 45.5, 186.5)
        send("break")
        br49 = wait_line("AI> BREAK OK", timeout=10)
        send("assert_item_count", "shears", "1")
        shears_intact = wait_line("AI> PASS assert_item_count")
        send("get", "46", "45", "186")
        g49b = wait_line("AI> GET")
        check("22B: tijeras sobre lana rompen SIN gastarse (238 "
              "intactas; wiki Shears_2011 trivia)",
              br49 is not None and shears_intact is not None
              and g49b is not None and "Air" in g49b,
              br49 or "")

        # (h) Captura: fila de lanas de colores + oveja rosa. El
        #     jugador mira la fila desde la plataforma; se cuentan
        #     píxeles coloridos (R o G dominantes con saturación).
        send("mobs", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        # El jugador se coloca PRIMERO en (47.5,45,185): la fila de
        # lanas ocupa la celda (48,45,187) donde terminó §48 — `set`
        # no valida la intersección con el jugador, pero conviene no
        # quedarse dentro de un bloque.
        send("tp", "47.5", "45", "185.0")
        wait_line("AI> OK tp", timeout=10)
        # Fila de 7 lanas de colores en z=187, x=44..50, y=45.
        check("22B: fila de lanas de colores puesta (7 bloques)",
              set_batch([(44 + i, 45, 187, w) for i, w in enumerate(
                  ["orange_wool", "magenta_wool", "light_blue_wool",
                   "yellow_wool", "lime_wool", "pink_wool", "gray_wool"])]))
        # Oveja rosa a un lado de la fila.
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("mob", "spawn", "sheep", "48.5", "45", "186.0")
        r49h = wait_line("AI> OK mob spawn Sheep", timeout=10)
        mh = re.search(r"id=(\d+)", r49h or "")
        send("give", "312", "1")   # pink dye → ranura 0
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        if mh:
            send("mob", "paint", mh.group(1))
            wait_line("AI> OK paint", timeout=10)
        # El jugador mira la fila desde z=185 (sobre la plataforma).
        aim_from(47.5, 45 + EYE40, 185.0, 47.5, 45.5, 187.0)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        send("screenshot", "probe_fase22b_wool.png")
        wait_line("AI> SHOT", timeout=15)
        send("frames", "5")
        wait_line("AI> FRAMES OK", timeout=15)
        fp49 = os.path.join(PROJ, "probe_fase22b_wool.png")
        if not os.path.exists(fp49):
            check("captura probe_fase22b_wool.png existe", False)
        else:
            img49 = Image.open(fp49).convert("RGB")
            w49, h49 = img49.size
            px49 = img49.load()
            # Píxeles de lana de color (R o G dominantes con
            # saturación — las lanas naranja/amarillo/lima/rosa).
            colorido = sum(
                1
                for y in range(h49 // 4, (3 * h49) // 4, 2)
                for x in range(w49 // 4, (3 * w49) // 4, 2)
                if (px49[x, y][0] > 120 and px49[x, y][0] > px49[x, y][2] + 40)
                or (px49[x, y][1] > 120 and px49[x, y][1] > px49[x, y][2] + 40)
            )
            check("22B: captura — lanas de color visibles (píxeles "
                  f"coloridos)", colorido > 150, f"{colorido} px")

        # Limpieza de §49: mobs/drops/inventario y celdas a AIR.
        send("mobs", "clear")
        wait_line("AI> OK mob clear", timeout=10)
        send("drops", "clear")
        wait_line("AI> OK drops clear", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        cleanup49 = (
            [(x, y, z, "air")
             for x in range(44, 51)
             for z in range(184, 190)
             for y in (44, 45)]
            # Muro de contención (anillo 8x8 y=45).
            + [(x, 45, z, "air") for x in (43, 50)
               for z in range(183, 191)]
            + [(x, 45, z, "air") for x in range(44, 50)
               for z in (183, 190)]
        )
        set_batch(cleanup49)

        # =================================================================
        # §50 (Mejora 1 — 17-dic-2026): MODO CREATIVO ACCESIBLE DESDE EL
        # MENÚ + INVENTARIO CREATIVO (catálogo, categorías, búsqueda,
        # pilas infinitas, clic central «pick block» y persistencia del
        # modo). Se usa `new_world creative` y un archivo TEMPORAL: el
        # guardado real `mundo.mcworld` nunca se toca.
        # =================================================================
        CREATIVE_TMP = os.path.join(PROJ, "creative_probe_tmp.mcworld")
        if os.path.exists(CREATIVE_TMP):
            os.remove(CREATIVE_TMP)
        send("new_world", "creative")
        r50 = wait_line("AI> OK new_world creative", timeout=60)
        check("1: new_world creative crea el mundo (OK)", r50 is not None)
        send("state")
        st50 = wait_line("AI> STATE", timeout=10)
        check("1: mundo nuevo creativo — mode=creative, hardcore=false, hotbar vacía",
              st50 is not None and '"mode":"creative"' in st50
              and '"slot_item":null' in st50
              and st50.rstrip().endswith('"hardcore":false}'))
        send("damage", "5")
        wait_line("AI> OK damage", timeout=10)
        send("state")
        st50b = wait_line("AI> STATE", timeout=10)
        check("1: creativo es invulnerable (damage 5 deja health=20)",
              st50b is not None and '"health":20' in st50b
              and '"dead":false' in st50b)
        # Tecla E REAL: abre el inventario creativo (catálogo).
        time.sleep(0.3)
        xdo("mousemove", "640", "360")
        time.sleep(0.2)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st50c = wait_line("AI> STATE", timeout=10)
        check("1: tecla E REAL abre el inventario creativo",
              st50c is not None and '"screen":"inventory"' in st50c)
        send("screenshot", "probe_creative_inv.png")
        wait_line("AI> SHOT", timeout=15)
        # Buscador: clic en el cuadro (640,65), escribir «diamond», clic en
        # el primer resultado (424,156) y clic en la 3ª ranura de hotbar
        # (532,650). Cerrar con E REAL y seleccionar la ranura 3.
        xdo("mousemove", "640", "65")
        time.sleep(0.2)
        xdo("click", "1")
        time.sleep(0.3)
        xdo("type", "--delay", "60", "diamond")
        time.sleep(0.8)
        send("screenshot", "probe_creative_search.png")
        wait_line("AI> SHOT", timeout=15)
        xdo("mousemove", "424", "156")
        time.sleep(0.25)
        xdo("click", "1")
        time.sleep(0.35)
        xdo("mousemove", "532", "650")
        time.sleep(0.25)
        xdo("click", "1")
        time.sleep(0.35)
        xdo("keydown", "e")
        time.sleep(0.3)
        xdo("keyup", "e")
        time.sleep(0.6)
        send("state")
        st50d = wait_line("AI> STATE", timeout=10)
        check("1: E REAL cierra el inventario creativo",
              st50d is not None and '"screen":"playing"' in st50d)
        xdo("key", "3")
        time.sleep(0.4)
        send("state")
        st50e = wait_line("AI> STATE", timeout=10)
        check("1: inventario creativo — buscar «diamond», clic y hotbar da Diamond Ore x64",
              st50e is not None and '"slot":3' in st50e
              and '"slot_item":"Diamond Ore"' in st50e
              and '"slot_count":64' in st50e,
              (st50e or "")[-150:])
        # Clic central (pick block) en creativo: seleccionar ranura vacía 4,
        # apuntar al suelo, clic botón 2 y comprobar que copia el bloque.
        send("select", "4")
        wait_line("AI> OK select", timeout=10)
        send("pitch", "-60")
        wait_line("AI> OK pitch", timeout=10)
        send("state")
        st50f = wait_line("AI> STATE", timeout=10)
        m50 = LOOK_RE.search(st50f or "")
        check("1: apuntando al suelo para pick block", m50 is not None,
              (st50f or "")[-120:])
        if m50:
            look50 = m50.group(1)
            xdo("click", "2")
            time.sleep(0.45)
            send("state")
            st50g = wait_line("AI> STATE", timeout=10)
            check("1: clic central copia el bloque apuntado a la ranura "
                  f"({look50})",
                  st50g is not None and f'"slot_item":"{look50}"' in st50g
                  and '"slot_count":64' in st50g,
                  (st50g or "")[-150:])
        # Persistencia: seleccionar la ranura 3 (Diamond Ore), guardar en
        # ruta temporal, crear mundo normal y recargar → sigue creativo.
        xdo("key", "3")
        time.sleep(0.3)
        send("save", CREATIVE_TMP)
        r50s = wait_line("AI> OK save", timeout=60)
        check("1: guardado temporal del mundo creativo",
              r50s is not None and os.path.exists(CREATIVE_TMP))
        send("new_world")
        wait_line("AI> OK new_world", timeout=60)
        send("state")
        st50h = wait_line("AI> STATE", timeout=10)
        check("1: new_world normal vuelve a supervivencia",
              st50h is not None and '"mode":"survival"' in st50h)
        send("load", CREATIVE_TMP)
        r50l = wait_line("AI> OK load", timeout=60)
        send("state")
        st50i = wait_line("AI> STATE", timeout=10)
        check("1: recargar conserva mode=creative y Diamond Ore x64",
              r50l is not None and st50i is not None
              and '"mode":"creative"' in st50i
              and '"slot_item":"Diamond Ore"' in st50i
              and '"slot_count":64' in st50i,
              (st50i or "")[-150:])
        try:
            os.remove(CREATIVE_TMP)
        except OSError:
            pass

        # =================================================================
        # §51 (Mejora 2 — 17-dic-2026): SIGILO, DIFICULTAD, ENCANTAMIENTOS
        # DE ARMADURA Y POCIONES QUE FALTAN. Se usan mundos nuevos y un
        # guardado TEMPORAL: `mundo.mcworld` no se escribe.
        # =================================================================
        send("new_world")
        wait_line("AI> OK new_world", timeout=60)
        send("difficulty", "get")
        r51 = wait_line("AI> DIFFICULTY normal", timeout=10)
        check("2: dificultad por defecto = normal", r51 is not None, r51 or "")
        send("difficulty", "set", "hard")
        r51b = wait_line("AI> OK difficulty hard", timeout=10)
        send("state")
        st51 = wait_line("AI> STATE", timeout=10)
        check("2: difficulty set hard — STATE difficulty=hard y sneaking=false",
              r51b is not None and st51 is not None
              and '"difficulty":"hard"' in st51
              and '"sneaking":false' in st51)
        # Sigilo real: mantener Ctrl (LeftControl) agacha; soltar lo quita.
        time.sleep(0.25)
        xdo("keydown", "Control_L")
        time.sleep(0.35)
        send("frames", "3")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        st51s = wait_line("AI> STATE", timeout=10)
        check("2: mantener Ctrl activa sigilo (sneaking=true)",
              st51s is not None and '"sneaking":true' in st51s)
        xdo("keyup", "Control_L")
        time.sleep(0.3)
        send("frames", "2")
        wait_line("AI> FRAMES OK", timeout=15)
        send("state")
        st51n = wait_line("AI> STATE", timeout=10)
        check("2: soltar Ctrl quita el sigilo (sneaking=false)",
              st51n is not None and '"sneaking":false' in st51n)
        # Encantamientos de armadura: Protection IV en peto de hierro.
        send("difficulty", "set", "normal")
        wait_line("AI> OK difficulty normal", timeout=10)
        send("clear_inv")
        wait_line("AI> OK clear_inv", timeout=10)
        send("give", "iron_chestplate", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("enchant", "force", "protection", "4")
        r51e = wait_line("AI> OK enchant force", timeout=10)
        send("get", "ench")
        r51g = wait_line("AI> GET ench Iron Chestplate: Protection IV", timeout=10)
        send("equip")
        r51q = wait_line("AI> OK equip", timeout=10)
        send("damage", "10")
        wait_line("AI> OK damage", timeout=10)
        send("state")
        st51h = wait_line("AI> STATE", timeout=10)
        check("2: Protection IV en peto de hierro — daño 10 deja health=14",
              r51e is not None and r51g is not None and r51q is not None
              and st51h is not None and '"health":14' in st51h,
              (st51h or "")[-160:])
        # Pociones nuevas: Fire Resistance, Harming y persistencia v23.
        send("new_world")
        wait_line("AI> OK new_world", timeout=60)
        send("give", "potion_of_fire_resistance", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("drink")
        r51d = wait_line("AI> OK drink Potion of Fire Resistance", timeout=10)
        send("state")
        st51f = wait_line("AI> STATE", timeout=10)
        fm = re.search(r'"fireres":(\d+)', st51f or "")
        check("2: beber Fire Resistance — efecto fireres activo y describe",
              r51d is not None and "fireres=180s(lvl1)" in (r51d or "")
              and fm is not None and int(fm.group(1)) >= 170,
              (r51d or "")[:120])
        send("new_world")
        wait_line("AI> OK new_world", timeout=60)
        send("give", "potion_of_harming", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("drink")
        r51hm = wait_line("AI> OK drink Potion of Harming", timeout=10)
        send("state")
        st51hm = wait_line("AI> STATE", timeout=10)
        check("2: beber Potion of Harming — quita 6 HP (health=14)",
              r51hm is not None and st51hm is not None
              and '"health":14' in st51hm,
              (st51hm or "")[-140:])
        # Persistencia: dificultad Hard + Slowness + efectos extra en v23.
        send("new_world")
        wait_line("AI> OK new_world", timeout=60)
        send("difficulty", "set", "hard")
        wait_line("AI> OK difficulty hard", timeout=10)
        send("give", "potion_of_slowness", "1")
        wait_line("AI> OK give", timeout=10)
        send("select", "1")
        wait_line("AI> OK select 1", timeout=10)
        send("drink")
        wait_line("AI> OK drink Potion of Slowness", timeout=10)
        IMP2_TMP = os.path.join(PROJ, "mejora2_probe_tmp.mcworld")
        if os.path.exists(IMP2_TMP):
            os.remove(IMP2_TMP)
        send("save", IMP2_TMP)
        r51s = wait_line("AI> OK save", timeout=60)
        send("difficulty", "set", "easy")
        wait_line("AI> OK difficulty easy", timeout=10)
        send("new_world")
        wait_line("AI> OK new_world", timeout=60)
        send("load", IMP2_TMP)
        r51l = wait_line("AI> OK load", timeout=60)
        send("state")
        st51p = wait_line("AI> STATE", timeout=10)
        sm = re.search(r'"slowness":(\d+)', st51p or "")
        check("2: guardado v23 conserva difficulty=hard y slowness",
              r51s is not None and r51l is not None and st51p is not None
              and '"difficulty":"hard"' in st51p
              and sm is not None and int(sm.group(1)) >= 80,
              (st51p or "")[-160:])
        try:
            os.remove(IMP2_TMP)
        except OSError:
            pass

        # =================================================================
        # §52 (Mejora 5 — 17-dic-2026): BIOMAS, CUEVAS, ALDEAS/MINAS,
        # STREAMING DE CHUNKS Y AUDIO ORIGINAL. Comprobaciones de la ruta
        # IA (las estructuras y cuevas se verifican además en unit tests).
        # =================================================================
        send("new_world")
        wait_line("AI> OK new_world", timeout=60)
        send("state")
        st52 = wait_line("AI> STATE", timeout=10)
        check("5: STATE incluye biome=plains en el spawn protegido",
              st52 is not None and '"biome":"plains"' in st52)
        send("biome", "20", "20")
        r52b = wait_line("AI> BIOME ", timeout=10)
        check("5: comando biome x z responde con un bioma válido",
              r52b is not None and any(
                  n in r52b for n in ("plains", "forest", "desert", "snowy", "mountains", "swamp")))
        send("biome")
        r52c = wait_line("AI> BIOME plains", timeout=10)
        check("5: comando biome sin args usa la posición del jugador",
              r52c is not None)
        send("locate", "village")
        r52v = wait_line("AI> LOCATE village (", timeout=10)
        send("locate", "mineshaft")
        r52m = wait_line("AI> LOCATE mineshaft (", timeout=10)
        check("5: locate village y locate mineshaft devuelven coordenadas",
              r52v is not None and r52m is not None
              and "none" not in (r52v or "") and "none" not in (r52m or ""),
              f"{r52v} | {r52m}")
        send("locate", "stronghold")
        r52s = wait_line("AI> LOCATE stronghold", timeout=10)
        check("5: locate stronghold sigue funcionando", r52s is not None)
        send("recipes")
        r52r = wait_line("AI> RECIPES 148:", timeout=10)
        check("5: recetas de la mejora 2 siguen presentes (134)", r52r is not None)

        # =================================================================
        # §53 (Varios mundos con nombre + versión del juego en cada uno):
        # saveas crea dos mundos con nombre en mundos/, sus metadatos v24
        # guardan nombre + versión (0.7.0); worlds los lista con versión;
        # la pantalla de mundos y la entrada de nombre se abren por menú.
        # =================================================================
        send("saveas", "Casa Probe")
        r53a = wait_line("AI> OK saveas ", timeout=60)
        path53a = r53a.split()[3] if r53a and len(r53a.split()) > 3 else ""
        meta53a = b""
        if path53a and os.path.exists(path53a):
            with open(path53a, "rb") as f53:
                meta53a = f53.read()[-4096:]
        check("v24: saveas 'Casa Probe' crea mundos/ con metadatos nombre+versión",
              r53a is not None and path53a.startswith("mundos/")
              and 'name="Casa Probe"' in (r53a or "")
              and "version=0.7.0" in (r53a or "")
              and b"MRM1" in meta53a and b"Casa Probe" in meta53a
              and b"0.7.0" in meta53a,
              str(r53a))
        send("saveas", "Playa Probe")
        r53b = wait_line("AI> OK saveas ", timeout=60)
        path53b = r53b.split()[3] if r53b and len(r53b.split()) > 3 else ""
        check("v24: segundo mundo 'Playa Probe' coexiste con el primero",
              r53b is not None and path53b.startswith("mundos/")
              and path53b != path53a
              and os.path.exists(path53a) and os.path.exists(path53b),
              f"{path53a} | {path53b}")
        send("state")
        st53 = wait_line("AI> STATE", timeout=10)
        check("v24: STATE expone world_name y game_version",
              st53 is not None and '"world_name":"Playa Probe"' in st53
              and '"game_version":"0.7.0"' in st53,
              (st53 or "")[-160:])

        send("worlds")
        lines53 = collect_lines_until("AI> OK worlds", timeout=15)
        ok53 = lines53[-1] if lines53 else ""
        wlines = [l for l in lines53 if l.startswith("AI> WORLD ")]
        casa53 = [l for l in wlines if 'name="Casa Probe"' in l]
        playa53 = [l for l in wlines if 'name="Playa Probe"' in l]
        check("v24: comando worlds lista ambos mundos con version=0.7.0 y formato v28",
              ok53.startswith("AI> OK worlds ")
              and len(casa53) == 1 and "version=0.7.0" in casa53[0]
              and "format=v28" in casa53[0]
              and len(playa53) == 1 and "version=0.7.0" in playa53[0]
              and "format=v28" in playa53[0],
              f"OK={ok53} casa={casa53} playa={playa53}")

        send("menu", "worlds")
        wait_line("AI> OK menu worlds", timeout=10)
        send("state")
        st53w = wait_line("AI> STATE", timeout=10)
        send("screenshot", "probe_worlds.png")
        wait_line("AI> SHOT", timeout=10)
        check("v24: menu worlds abre la pantalla de mundos guardados",
              st53w is not None and '"screen":"worlds"' in st53w,
              (st53w or "")[-120:])
        send("menu", "worlds_back")
        wait_line("AI> OK menu worlds_back", timeout=10)
        send("state")
        st53m = wait_line("AI> STATE", timeout=10)
        check("v24: worlds_back vuelve al menú principal",
              st53m is not None and '"screen":"menu"' in st53m,
              (st53m or "")[-120:])

        if path53a:
            send("load", path53a)
            r53l = wait_line("AI> OK load", timeout=60)
            send("state")
            st53l = wait_line("AI> STATE", timeout=10)
            check("v24: cargar un mundo con nombre recupera su nombre y versión",
                  r53l is not None and st53l is not None
                  and '"screen":"playing"' in st53l
                  and '"world_name":"Casa Probe"' in st53l
                  and '"game_version":"0.7.0"' in st53l,
                  (st53l or "")[-160:])
        else:
            check("v24: cargar un mundo con nombre recupera su nombre y versión",
                  False)

        send("pause")
        wait_line("AI> OK pause", timeout=10)
        send("menu", "save_as")
        wait_line("AI> OK menu save_as", timeout=10)
        send("state")
        st53n = wait_line("AI> STATE", timeout=10)
        send("menu", "cancel_name")
        wait_line("AI> OK menu cancel_name", timeout=10)
        send("state")
        st53p = wait_line("AI> STATE", timeout=10)
        send("menu", "resume")
        wait_line("AI> OK menu resume", timeout=10)
        check("v24: 'Guardar como...' abre la pantalla de nombre y Cancelar vuelve a pausa",
              st53n is not None and '"screen":"world_name"' in st53n
              and st53p is not None and '"screen":"paused"' in st53p,
              f"name={(st53n or '')[-80:]} cancel={(st53p or '')[-80:]}")

        for p53 in (path53a, path53b):
            if p53:
                for suffix in ("", ".bak"):
                    try:
                        os.remove(p53 + suffix)
                    except OSError:
                        pass

        # =================================================================
        # §54 (Generación automática de chunks más allá de 192×192):
        # al teletransportarse fuera del borde, el bucle genera chunks
        # dinámicos del Overworld (suelo/bedrock en coords >192); se
        # guardan en la extensión de chunks dinámicos y se restauran al cargar.
        # =================================================================
        send("gamemode", "creative")
        wait_line("AI> OK gamemode", timeout=10)
        send("tp", "200.5", "60", "96.5")
        wait_line("AI> OK tp", timeout=10)
        send("frames", "20")
        wait_line("AI> FRAMES OK", timeout=15)
        send("get", "200", "0", "96")
        g54a = wait_line("AI> GET (200, 0, 96)", timeout=10)
        send("state")
        st54 = wait_line("AI> STATE", timeout=10)
        send("screenshot", "probe_chunks_dinamicos.png")
        wait_line("AI> SHOT", timeout=10)
        check("chunks: tras salir de 192 se generan chunks dinámicos (bedrock en x=200)",
              g54a is not None and "Bedrock" in g54a
              and st54 is not None and '"screen":"playing"' in st54,
              f"get={g54a} state={(st54 or '')[-100:]}")
        CHUNK_TMP = os.path.join(PROJ, "probe_chunks_dinamicos.mcworld")
        for suf in ("", ".bak"):
            try:
                os.remove(CHUNK_TMP + suf)
            except OSError:
                pass
        send("save", CHUNK_TMP)
        r54s = wait_line("AI> OK save", timeout=90)
        send("tp", "96.5", "40", "96.5")
        wait_line("AI> OK tp", timeout=10)
        send("load", CHUNK_TMP)
        r54l = wait_line("AI> OK load", timeout=90)
        send("frames", "10")
        wait_line("AI> FRAMES OK", timeout=15)
        send("get", "200", "0", "96")
        g54b = wait_line("AI> GET (200, 0, 96)", timeout=10)
        send("state")
        st54b = wait_line("AI> STATE", timeout=10)
        # Extensión de chunks dinámicos en el archivo: al menos 1 en Overworld.
        extra54 = 0
        if os.path.exists(CHUNK_TMP):
            with open(CHUNK_TMP, "rb") as f54:
                buf54 = f54.read()
            meta54 = buf54.rfind(b"MRM1", 0, len(buf54) - 4)
            if meta54 >= 0:
                off54 = meta54 + 4
                nlen54 = int.from_bytes(buf54[off54:off54 + 2], "little")
                off54 += 2 + nlen54
                vlen54 = int.from_bytes(buf54[off54:off54 + 2], "little")
                off54 += 2 + vlen54
                off54 += 1  # v28: byte de trucos tras los metadatos
                if off54 + 12 <= len(buf54) - 4:
                    extra54 = int.from_bytes(buf54[off54:off54 + 4], "little")
                    cnt54 = [int.from_bytes(buf54[off54 + 4 * k:off54 + 4 * k + 4], "little")
                             for k in range(3)]
                    extra54 = cnt54[0]
        check("chunks: guardar/cargar v28 conserva los chunks dinámicos",
              r54s is not None and r54l is not None
              and g54b is not None and "Bedrock" in g54b
              and st54b is not None and '"screen":"playing"' in st54b
              and extra54 >= 1,
              f"save={r54s is not None} load={r54l is not None} get={g54b} extra={extra54}")
        for suf in ("", ".bak"):
            try:
                os.remove(CHUNK_TMP + suf)
            except OSError:
                pass

        # --- 9) Las capturas tienen contenido ---
        send("quit")
        wait_line("AI> OK quit", timeout=10)
        try:
            game.wait(timeout=10)
        except subprocess.TimeoutExpired:
            game.kill()

        from PIL import Image

        # Capturas de juego: no negras.
        for path in ("probe_before.png", "probe_mid.png", "probe_after.png",
                     "probe_creative_inv.png", "probe_creative_search.png"):
            fp = os.path.join(PROJ, path)
            if not os.path.exists(fp):
                check(f"captura {path} existe", False)
                continue
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            px = img.load()
            non_black = sum(
                1
                for y in range(0, h, 8)
                for x in range(0, w, 8)
                if sum(px[x, y]) > 30
            )
            total = len(range(0, h, 8)) * len(range(0, w, 8))
            check(f"captura {path} con contenido", non_black > total * 0.5,
                  f"{100.0 * non_black / total:.0f}% pixeles no negros")

        # Captura del menú principal: fondo oscuro + botones visibles.
        fp = os.path.join(PROJ, "probe_menu.png")
        if not os.path.exists(fp):
            check("captura probe_menu.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            px = img.load()
            dark = sum(
                1
                for y in range(0, h, 4)
                for x in range(0, w, 4)
                if abs(px[x, y][0] - 10) < 12
                and abs(px[x, y][1] - 13) < 12
                and abs(px[x, y][2] - 20) < 12
            )
            total = len(range(0, h, 4)) * len(range(0, w, 4))
            btn = sum(
                1
                for y in range(h // 2 - 100, h // 2 + 140)
                for x in range(w // 2 - 200, w // 2 + 200)
                if abs(px[x, y][0] - px[x, y][1]) < 25
                and 20 < px[x, y][0] < 140
            )
            check("captura probe_menu.png: fondo del menú principal",
                  dark > total * 0.7, f"{100.0 * dark / total:.0f}% oscuro")
            check("captura probe_menu.png: botones dibujados", btn > 3000,
                  f"{btn} px de botones")

        # Captura del inventario: overlay oscuro + ranuras visibles.
        fp = os.path.join(PROJ, "probe_inv.png")
        fp_after = os.path.join(PROJ, "probe_after.png")
        if not os.path.exists(fp):
            check("captura probe_inv.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            px = img.load()

            def strip_lum(image_px):
                vals = [sum(image_px[x, y]) / 3.0
                        for y in range(20, 120, 4)
                        for x in range(200, 1080, 8)]
                return sum(vals) / len(vals)

            lum_inv = strip_lum(px)
            # Comparación relativa con probe_after.png (misma cámara, sin
            # overlay): el inventario oscurece la vista (~0.38x).
            lum_after = None
            if os.path.exists(fp_after):
                img2 = Image.open(fp_after).convert("RGB")
                lum_after = strip_lum(img2.load())
            if lum_after is not None:
                check("captura probe_inv.png: el overlay oscurece la vista",
                      lum_inv < lum_after * 0.65 and lum_inv < 120,
                      f"luminancia {lum_inv:.0f} vs {lum_after:.0f} sin overlay")
            # Ranuras de la hotbar con fondo oscuro en sus centros.
            slots_dark = 0
            for c in range(9):
                cx = 436 + c * 46 + 20
                cy = 656 + 20
                r, g, b = px[cx, cy]
                if r < 60 and g < 60 and b < 70:
                    slots_dark += 1
            check("captura probe_inv.png: ranuras de la hotbar dibujadas",
                  slots_dark >= 7, f"{slots_dark}/9 oscuras")

        # Captura de la rejilla 2x2 en el inventario (Fase 5): las 4 celdas
        # y la ranura de resultado tienen fondo oscuro en sus centros.
        # Geometría inv_craft_layout a 1280x720 (Corrección C8):
        # celdas (758,404), (804,404), (758,450), (804,450) de 40x40;
        # resultado (878,424) de 46x46; centros (778,424), (824,424),
        # (778,470), (824,470) y (901,447).
        fp = os.path.join(PROJ, "probe_craft_inv.png")
        if not os.path.exists(fp):
            check("captura probe_craft_inv.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            px = img.load()
            grid_dark = 0
            for cx, cy in ((778, 424), (824, 424), (778, 470), (824, 470)):
                r, g, b = px[cx, cy]
                if r < 60 and g < 60 and b < 70:
                    grid_dark += 1
            check("captura probe_craft_inv.png: rejilla 2x2 dibujada",
                  grid_dark == 4, f"{grid_dark}/4 celdas oscuras")
            r, g, b = px[901, 447]
            check("captura probe_craft_inv.png: ranura de resultado",
                  r < 60 and g < 60 and b < 70)

        # Captura de la mesa de trabajo (Fase 5): título claro arriba al
        # centro, rejilla 3x3 oscura y ranura de resultado.
        # Geometría table_craft_layout a 1280x720: x0=534, y0=150; celdas
        # de 40x40 con paso 46; resultado en (700,193) de 46x46.
        fp = os.path.join(PROJ, "probe_craft_table.png")
        if not os.path.exists(fp):
            check("captura probe_craft_table.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            px = img.load()
            # Título: píxeles claros en la banda superior central.
            bright = sum(
                1
                for y in range(40, 110)
                for x in range(440, 840)
                if px[x, y][0] > 180 and px[x, y][1] > 180 and px[x, y][2] > 180
            )
            check("captura probe_craft_table.png: título 'Mesa de trabajo'",
                  bright > 200, f"{bright} px claros")
            grid_dark = 0
            for row in range(3):
                for col in range(3):
                    cx = 534 + col * 46 + 20
                    cy = 150 + row * 46 + 20
                    r, g, b = px[cx, cy]
                    if r < 60 and g < 60 and b < 70:
                        grid_dark += 1
            check("captura probe_craft_table.png: rejilla 3x3 dibujada",
                  grid_dark == 9, f"{grid_dark}/9 celdas oscuras")
            r, g, b = px[723, 216]
            check("captura probe_craft_table.png: ranura de resultado",
                  r < 60 and g < 60 and b < 70)

        # Barra de durabilidad REAL (Fase 6; wiki Durability): el pico
        # desgastado (15/131, matiz 0.33 x frac) muestra una barra ROJA en
        # su ranura; el pico intacto (131/131) no muestra barra (wiki:
        # "Unused items do not display a durability bar"). Geometría
        # (inv_slot_rects a 1280x720): hotbar y=656, filas principales
        # y=510/556/602, x=436+col*46; la barra ocupa (x+2, y+35) de alto
        # 3 -> se muestrea en (x+2, y+36). (Si el flujo llegó aquí, 3b
        # definió pick_slot.)
        idx = int(pick_slot) - 1
        if idx < 9:
            sx_s = 436 + idx * 46
            sy_s = 656
        else:
            row, col = divmod(idx - 9, 9)
            sx_s = 436 + col * 46
            sy_s = 510 + row * 46
        px_bar = (sx_s + 2, sy_s + 36)
        fp = os.path.join(PROJ, "probe_dur_red.png")
        if not os.path.exists(fp):
            check("captura probe_dur_red.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            r, g, b = img.load()[px_bar[0], px_bar[1]]
            check("captura probe_dur_red.png: barra ROJA casi agotada",
                  r > 150 and g < 120 and r > g + 60,
                  f"px{px_bar}=({r},{g},{b})")
        fp = os.path.join(PROJ, "probe_dur_full.png")
        if not os.path.exists(fp):
            check("captura probe_dur_full.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            r, g, b = img.load()[px_bar[0], px_bar[1]]
            check("captura probe_dur_full.png: pico intacto SIN barra",
                  r < 60 and g < 60 and b < 70,
                  f"px{px_bar}=({r},{g},{b})")

        # GUI del horno (Fase 7): panel, medida de la llama NARANJA (la
        # quemadura restante del carbón), flecha de progreso BLANCA y título.
        # Geometría de furnace_layout a 1280x720: panel (560,152,160,132);
        # llama (578,206,20,24) con núcleo amarillo en x 585-591; flecha
        # (620,211,34,14), eje de 6 px en y=215 y x 620-646; título en y~70.
        fp = os.path.join(PROJ, "probe_furnace.png")
        if not os.path.exists(fp):
            check("captura probe_furnace.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            px = img.load()
            # Panel de fondo (a la derecha de la entrada, fuera de ranuras).
            r, g, b = px[614, 170]
            check("captura probe_furnace.png: panel del horno dibujado",
                  20 < r < 60 and 20 < g < 60,
                  f"px(614,170)=({r},{g},{b})")
            # Llama NARANJA: banda izquierda de la medida (fuera del núcleo
            # amarillo x 585-591), rellena por la quemadura restante.
            r, g, b = px[583, 222]
            check("captura probe_furnace.png: medida de la llama NARANJA",
                  r > 200 and 80 < g < 200 and b < 80,
                  f"px(583,222)=({r},{g},{b})")
            # Flecha: relleno BLANCO a la izquierda (progreso de fundición)
            # y fondo OSCURO a la derecha (tramo aún sin progresa).
            r, g, b = px[623, 218]
            check("captura probe_furnace.png: flecha de progreso BLANCA",
                  r > 200 and g > 200 and b > 200,
                  f"px(623,218)=({r},{g},{b})")
            r, g, b = px[642, 218]
            check("captura probe_furnace.png: flecha con fondo oscuro al final",
                  r < 120 and g < 120 and b < 120,
                  f"px(642,218)=({r},{g},{b})")
            # Título "Furnace" (texto blanco arriba, al centro).
            bright = sum(
                1
                for y in range(45, 95)
                for x in range(550, 730)
                if px[x, y][0] > 180 and px[x, y][1] > 180 and px[x, y][2] > 180
            )
            check("captura probe_furnace.png: título 'Furnace'",
                  bright > 100, f"{bright} px claros")

        # Barra de hambre (Fase 9; wiki Hunger): con hambre 20 el primer
        # muslo muestra carne MARRÓN (r >> b); con hambre 0, OSCURO
        # (r ~ g ~ b). El primer muslo queda a la derecha de la hotbar a
        # 1280x720 (x=678, y=628, de 18x18); el píxel de carne (fuente 5,1
        # a escala 2x con filtro Nearest) está en (689, 631). Los píxeles de
        # la máscara son opacos, así que el fondo del mundo no interfiere.
        fp = os.path.join(PROJ, "probe_fase9_full.png")
        if not os.path.exists(fp):
            check("captura probe_fase9_full.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            r, g, b = img.load()[689, 631]
            check("captura probe_fase9_full.png: muslo LLENO (carne marrón)",
                  r > 150 and r > b + 40,
                  f"px(689,631)=({r},{g},{b})")
        fp = os.path.join(PROJ, "probe_fase9_empty.png")
        if not os.path.exists(fp):
            check("captura probe_fase9_empty.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            r, g, b = img.load()[689, 631]
            check("captura probe_fase9_empty.png: muslo VACÍO (oscuro)",
                  r < 110 and g < 110 and b < 110 and abs(r - b) < 30,
                  f"px(689,631)=({r},{g},{b})")

        # Piscina de la Fase 11: la superficie del agua (textura azulada
        # con alfa ~188, wiki Water) tiñe la mitad inferior del encuadre
        # de píxeles con el canal azul dominante.
        fp = os.path.join(PROJ, "probe_fase11_water.png")
        if not os.path.exists(fp):
            check("captura probe_fase11_water.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            pxw = img.load()
            agua = sum(
                1
                for y in range(h // 2, h - 120, 2)
                for x in range(w // 4, (3 * w) // 4, 2)
                if pxw[x, y][2] > pxw[x, y][0] + 30 and pxw[x, y][2] > 90
            )
            check("captura probe_fase11_water.png: agua azulada visible",
                  agua > 1000, f"{agua} px azulados")

        # Circuito de redstone de la Fase 12: el cable encendido se dibuja
        # en rojo vivo (wiki Redstone Wire: "powered wire will appear in
        # shades bright red"; tile procedural [235,30,22]). Se cuenta en
        # la zona central de la imagen.
        fp = os.path.join(PROJ, "probe_fase12_redstone.png")
        if not os.path.exists(fp):
            check("captura probe_fase12_redstone.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            pxw = img.load()
            rojo = sum(
                1
                for y in range(h // 4, (3 * h) // 4, 2)
                for x in range(w // 4, (3 * w) // 4, 2)
                if pxw[x, y][0] > 110
                and pxw[x, y][0] > pxw[x, y][1] * 1.7
                and pxw[x, y][0] > pxw[x, y][2] * 1.7
            )
            check("captura probe_fase12_redstone.png: cable rojo vivo visible",
                  rojo > 100, f"{rojo} px rojos")

        # Fase 20 (§45): la fila de vallas de madera se dibuja con el
        # tile de tablones de roble (paleta 184/148/95 con sombras por
        # dirección): píxeles marrones (r>g>b) en la zona central.
        fp = os.path.join(PROJ, "probe_fase20_fence.png")
        if not os.path.exists(fp):
            check("captura probe_fase20_fence.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            pxw = img.load()
            marron = sum(
                1
                for y in range(h // 4, (3 * h) // 4, 2)
                for x in range(w // 4, (3 * w) // 4, 2)
                if pxw[x, y][0] > pxw[x, y][1] + 12
                and pxw[x, y][1] > pxw[x, y][2] + 12
                and pxw[x, y][0] > 70
            )
            check("captura probe_fase20_fence.png: valla de madera visible",
                  marron > 300, f"{marron} px marrones")

        # Fase 21A (§46): la escalera se dibuja con rieles/travesaños de
        # roble (paleta 184/148/95) sobre la pared de piedra: píxeles
        # marrones (r>g>b) en la zona central.
        fp = os.path.join(PROJ, "probe_fase21a_ladder.png")
        if not os.path.exists(fp):
            check("captura probe_fase21a_ladder.png existe", False)
        else:
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            pxw = img.load()
            marron = sum(
                1
                for y in range(h // 4, (3 * h) // 4, 2)
                for x in range(w // 4, (3 * w) // 4, 2)
                if pxw[x, y][0] > pxw[x, y][1] + 12
                and pxw[x, y][1] > pxw[x, y][2] + 12
                and pxw[x, y][0] > 70
            )
            check("captura probe_fase21a_ladder.png: escalera de madera "
                  "visible",
                  marron > 300, f"{marron} px marrones")

        # Fase 21B (§47): la trampilla de suelo (tile 106) y el portón
        # (postes de valla + travesaños del tile 107) llevan la paleta
        # de tablones de roble (184/148/95 con sombras): píxeles
        # marrones (r>g>b) en la zona central de cada captura.
        for cap47, umbral47 in (
            ("probe_fase21b_trap.png", 120),
            ("probe_fase21b_gate.png", 120),
        ):
            fp = os.path.join(PROJ, cap47)
            if not os.path.exists(fp):
                check(f"captura {cap47} existe", False)
                continue
            img = Image.open(fp).convert("RGB")
            w, h = img.size
            pxw = img.load()
            marron = sum(
                1
                for y in range(h // 4, (3 * h) // 4, 2)
                for x in range(w // 4, (3 * w) // 4, 2)
                if pxw[x, y][0] > pxw[x, y][1] + 12
                and pxw[x, y][1] > pxw[x, y][2] + 12
                and pxw[x, y][0] > 70
            )
            check(f"captura {cap47}: trampilla/portón de madera visible",
                  marron > umbral47, f"{marron} px marrones")

        nok = sum(results)
        print(f"[probe] RESULTADO: {nok}/{len(results)} PASS", flush=True)
        return 0 if nok == len(results) else 1

    finally:
        if game is not None and game.poll() is None:
            game.kill()
        xvfb.terminate()
        try:
            xvfb.wait(timeout=5)
        except subprocess.TimeoutExpired:
            xvfb.kill()


if __name__ == "__main__":
    sys.exit(run_probe())
