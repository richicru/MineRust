# MineRust

**Clon jugable de Minecraft básico escrito en Rust con [macroquad](https://macroquad.rs/).**
Todo el arte es procedural y original (texturas pixel-art generadas en código); no se
incluye ningún recurso de Mojang/Microsoft.

![Captura de MineRust al aparecer en el mundo](docs/screenshots/gameplay.png)

## Características

- **Mundo voxel** de 192×192×64 (144 chunks, semilla fija `1337`) con generación
  determinista, minerales, árboles, plantas y las tres dimensiones:
  **Overworld**, **Nether** y **End**. El Overworld tiene **7 biomas**
  (Llanura, Bosque, Desierto, Nevado, Montaña, Pantano e Islas de hongos) con
  superficie y vegetación propias: micelio y hongos gigantes en las islas de
  hongos, hielo en el agua nevada, arcilla junto al agua, **cuevas subterráneas**
  deterministas (tallan también las menas para no dejar minerales flotando),
  una **aldea**
  (casas, plaza con pozo, caminos, granja y farolas) y una **mina abandonada**
  (castillete, escalera, corredores con raíles, soportes, antorchas y cofre).
  El renderizado y los buffers usan **streaming de chunks** alrededor del
  jugador (`MC_CHUNK_RADIUS`, 9 por defecto) con **generación automática**:
  al acercarse al borde de la región inicial de 192×192×64, el Overworld
  genera chunks nuevos (terreno, biomas, cuevas, menas, agua, árboles y
  plantas, con luz propia) y los guarda en el formato v25; caminar más allá
  de x/z = 0 o 192 ya no choca con un muro. El Nether y el End conservan su
  extensión actual.
- **Supervivencia y creativo**: vida, hambre, agotamiento, experiencia/niveles,
  armadura, muerte y respawn (y modo hardcore con borrado del guardado). El modo
  creativo se elige desde el menú principal (**Jugar · mundo creativo**): vuelo
  con `F`, invulnerabilidad, bloques infinitos y un **inventario creativo**
  propio con catálogo paginado, 7 categorías, buscador por nombre y clic central
  para copiar el bloque apuntado. **Dificultad** seleccionable en Opciones
  (Pacífico / Fácil / Normal / Difícil), guardada en la partida: en Pacífico no
  aparecen hostiles, el daño de mobs escala (×0.5 / ×1 / ×1.5) y la hambruna
  tiene suelo distinto por dificultad.
- **Construcción y fabricación**: más de 160 bloques (incluidos arenisca,
  ladrillos, arcilla, hielo, micelio, esponja, ladrillos de piedra con musgo y
  agrietados, TNT y caldero), recetas 2×2 y mesa de trabajo 3×3, horno, cofres,
  mesa de encantamiento, brewing stand, pociones, tintes, lanas de colores,
  escaleras, losas, puertas (que al abrirse se apoyan en un lateral y dejan
  pasar sin colisión), trampillas, portones, vallas, cristales, antorchas…
- **Mobs**: cerdo, oveja, vaca, pollo, calamar, zombi, esqueleto, creeper, araña,
  enderman, pigman zombi, ghast, blaze, cubo de magma, slime y jefe final
  (dragón del End con cristales curativos); cría, esquilado, drops y combate.
  **Movimiento fluido a 60 FPS**: la simulación sigue a 20 Hz pero el render
  interpola posición y yaw entre ticks (con snap en teletransportes); al
  recibir un golpe tienen **animación de daño** (tinte rojo, squash e
  inclinación hacia atrás en la dirección del empuje) y **retroceso físico**
  suave con fricción.
- **Multijugador básico y eficiente**: servidor dedicado **headless**
  (`minerust-servidor`, sin ventana ni OpenGL; `./jugar.sh --server`), opción
  **Crear servidor y jugar** en el menú Multijugador y conexión por
  **IP:puerto**, que se puede **pegar** con `Ctrl+V` (Windows/Linux), `Cmd+V`
  (macOS) o `Shift+Insert` (X11/terminales) mediante el portapapeles del
  sistema. Cada jugador elige su **nombre** en el menú Multijugador y el
  servidor guarda su **inventario por nombre** (ranuras, cursor y armadura
  equipada): al reconectar con el mismo nombre lo recupera, y al morir pierde
  sus objetos soltándolos en el suelo. Los clientes comparten el mundo
  determinista (sin transferir chunks), replican ediciones de bloques y
  sincronizan posiciones a 20 Hz con un protocolo TCP binario compacto
  (v2, compatible con guardados de servidor v1). Los jugadores remotos tienen
  **skin básica original** con cara por defecto, **nombre encima de la
  cabeza**, orientación según hacia dónde miran y **brazos/piernas articulados**
  que se balancean al andar y con mayor amplitud al esprintar.
- **Audio original procedural**: música ambiental, melodías propias para cada
  disco de música y efectos de romper/colocar/daño/recoger/clic, sintetizados
  en WAV y reproducidos con el reproductor del sistema (`paplay`/`aplay`/
  `ffplay`, `afplay` o PowerShell); `M` silencia/reactiva. Sin assets externos.
- **Mecánicas**: minería con herramientas y durabilidad, **sigilo** (`Ctrl`:
  velocidad reducida, no caer de bordes, no pisar cultivos), cultivos y
  agricultura, pesca, clima (lluvia, tormenta, nieve, rayos), ciclo día/noche,
  redstone (cable, antorcha, repetidor, palanca, botón, placas, puerta), raíles y
  vagonetas, **TNT** (mechero o redstone, mecha de 4 s, explosión potencia 4 y
  reacciones en cadena), **gravedad de arena y grava**, **hielo deslizante**
  (al romperse con soporte se vuelve agua), **caldero** (almacena 3 botellas de
  agua), **galletas**, **brújula** y **reloj** con indicador funcional en la
  hotbar, **pociones ampliadas** (Velocidad, Veneno, Regeneración, Fuerza, Curación,
  Resistencia al fuego, Debilidad, Lentitud, Daño y sus versiones
  extendidas/II/splash), **17 encantamientos** (arma, herramienta y
  los 7 de armadura: Protection, Fire/Blast/Projectile Protection, Feather
  Falling, Respiration y Aqua Affinity) y 27 logros. Al morir se pierde todo
  el inventario (incluidos cursor, armadura equipada y rejilla de crafteo):
  los objetos caen al suelo alrededor del jugador con un retardo de 2 s antes
  de poder recogerse.
- **Gráficos y rendimiento**:
  - renderizador propio del mundo con **VBO/IB estáticos por chunk** y vértice
    compacto de 28 B (frente a los ~25 MB/frame que reenviaba el batcher);
  - pipeline GLSL `#version 100` con alpha-test «cutout» y **respaldo automático**
    a `draw_mesh` / material por defecto si el driver no compila los shaders;
  - **herramientas y armas en la mano con modelo 3D** procedural, antorchas como
    palo con llama, puertas como panel fino (cerradas y abiertas) y mobs 3D;
  - opciones de **límite de FPS** (30/60/120/Ilimitado), **escala de render**
    (50/75/100 %) y **calidad gráfica opcional** (`Gráficos: Clásico` por
    defecto → `Mejorado` → `Alto` → `Ultra`, también
    `MC_GRAPHICS=classic|enhanced|high|ultra`):
    - **Mejorado**: niebla atmosférica por dimensión/hora/clima, gradación de
      color suave, viñeta, agua con ondulación/niebla subacuática, **bloom
      suave**, **FXAA** y **viñeta de daño/fuego/salud baja** (GLSL 100).
    - **Alto**: todo lo anterior con **bloom multi-pase** (prefiltro de
      brillos + blur separable en cuarto de resolución), **mapeo tonal
      fílmico**, **nitidez unsharp**, **grano de película** sutil, mayor
      ondulación subacuática, **distorsión térmica** al arder y **halo
      solar/lunar** con destello anamórfico y halos de lente proyectados
      según la cámara.
    - **Ultra** (opcional, más costoso): todo lo anterior más **cielo
      procedural** (gradiente atmosférico, nubes fbm en perspectiva que se
      mueven con el viento, estrellas parpadeantes de noche y halos
      solar/lunar, respetando lluvia/tormenta), **viento en hojas y plantas**
      (desplazamiento en el vertex shader del mundo, anclado en la base),
      **rayos crepusculares** suaves reutilizando el bloom difuminado,
      **aberración cromática** radial, **motion blur de cámara** al girar,
      **cáusticas procedurales** bajo el agua y gradación cinematográfica
      suave (sombras frías / luces cálidas).
    - **Baratos y en todos los presets**: **AO voxel horneada** en el color de
      vértice al mallar (esquinas oscuras en cuevas, árboles y construcciones;
      0 coste por frame), **sombras de contacto** suaves bajo mobs/jugadores y
      **partículas procedurales** (polvo al caminar/aterrizar, esquirlas al
      romper bloques y ascuas de antorchas/fuego, en un solo draw call).
    - **Mejorado+**: **sombras de nubes** procedurales sobre el terreno
      (textura 64×64 repetible, una muestra por píxel) y **dispersión
      direccional** de la niebla hacia el Sol.
    Clásico mantiene el render original y el fallback `draw_mesh`; Mejorado,
    Alto y Ultra usan el render target del mundo con postproceso 2D (nunca
    sobre el HUD) y caen con elegancia si el driver no compila algún shader
    (Ultra → Alto/Mejorado; cielo plano si falla su shader), **F11** pantalla
    completa y ventana escalable;
  - overlay de datos «dev» con **F3** (FPS/ms, posición, chunk, dimensión, hora,
    luz, apuntado, renderizador y chunks visibles).
- **Varios mundos con nombre y versión**: desde el menú principal
  (**Mundos guardados**) se elige entre todos los mundos guardados, y al pulsar
  **Jugar** se pide un nombre para el mundo nuevo. En pausa están **Guardar
  mundo**, **Guardar como...** (crea o actualiza un mundo con ese nombre en
  `mundos/`) y **Guardar y salir**. Cada guardado nuevo graba en sus metadatos
  el **nombre del mundo** y la **versión del juego** (`v0.4.0`) además del
  formato (`v25`), y la lista muestra ambos datos en cada fila. El guardado
  clásico `mundo.mcworld` y los guardados antiguos siguen cargando (se marcan
  como «sin versión registrada»).
- **Guardado robusto**: escritura atómica y copia `.bak` por mundo; el formato
  binario `MCBS` es retrocompatible con versiones anteriores.

> Estado de pruebas en el último cierre (19-dic-2026): `cargo test` **730/730**
> (723 del juego + 7 de red), `selftest_bugs.py` **24/24**, `MC_AUTOTEST=1`
> **896/896** y `ai_probe.py` **869/869** (ver [Pruebas](#pruebas)). Las cifras
> pueden variar al añadir tests.

## Controles

| Entrada | Acción |
|---|---|
| `W` `A` `S` `D` | Moverse |
| Ratón | Mirar |
| `Espacio` | Saltar (en creativo/vuelo: subir) |
| `Shift` | Esprintar (requiere hambre ≥ 7) |
| `Ctrl` | Agacharse (sigilo; en vagoneta: bajar; en vuelo creativo: bajar) |
| `F` | Alternar vuelo (solo creativo) |
| Clic izquierdo | Minar (mantener) / atacar mobs o vagonetas |
| Clic derecho | Colocar bloque / interactuar / comer / usar arco / montar o bajar de una vagoneta |
| Clic central (creativo) | Copiar el bloque apuntado a la ranura seleccionada |
| `1`–`9` o rueda | Elegir ranura de la hotbar |
| `E` | Inventario (en creativo: catálogo con buscador y categorías) / cerrar GUI |
| `Ctrl+V` / `Cmd+V` / `Shift+Insert` | Pegar en los campos de texto (IP:puerto, nombre de jugador y nombre de mundo) |
| `[` `]` | Bajar / subir sensibilidad del ratón |
| `Esc` | Pausa / volver |
| **`F3`** | **Mostrar/ocultar datos «dev»** (FPS, posición, bioma, chunks activos…) |
| `M` | Silenciar / reactivar el audio |
| **`F11`** | **Pantalla completa / ventana** |

## Mundos guardados

- **Jugar · nuevo mundo / creativo / hardcore** abre una pantalla para escribir
  el nombre (máx. 32 caracteres; se sugiere uno libre). Si el nombre ya existe,
  se pide confirmación antes de reemplazarlo.
- **Mundos guardados** (menú principal) lista todos los `.mcworld` de `mundos/`
  más el `mundo.mcworld` clásico, con el nombre, la **versión del juego** con la
  que se guardó cada uno, el formato, el modo y la dificultad. `W/S` o el ratón
  selecciona, `Enter` o clic carga y `Esc` vuelve.
- En pausa, **Guardar mundo** guarda sin salir, **Guardar como...** guarda una
  copia con otro nombre (o actualiza uno existente) y **Guardar y salir** guarda
  y cierra. Todo se escribe de forma atómica y conserva la versión anterior en
  `.bak`.

## Opciones y rendimiento

En **Opciones** (menú principal o pausa) se ajustan sensibilidad, FOV, límite de
FPS (30/60/120/Ilimitado), escala de render (50/75/100 %), **calidad gráfica**
(`Gráficos: Clásico` por defecto → `Mejorado` → `Alto` → `Ultra`) y
**dificultad** (Pacífico → Fácil → Normal → Difícil). La escala se dibuja en un
render target con profundidad y se escala antes del HUD; al 100 % con Clásico
se dibuja directo. **Mejorado** (Fases 1+2) aplica niebla en el shader del
mundo y un postproceso 2D sobre ese render target: tinte de
dimensión/hora/clima, gradación suave, viñeta, velo/ondulación bajo el agua,
bloom suave, FXAA y viñeta de daño/fuego/salud baja; nunca sobre el HUD ni los
menús. **Alto** (Fases 3+4) usa bloom multi-pase en cuarto de resolución, un
shader final más costoso (mapeo tonal fílmico, nitidez unsharp, grano de
película determinista, mayor ondulación subacuática, distorsión térmica al
arder) y un halo solar/lunar con destello anamórfico y halos de lente. **Ultra**
(Fase 5, totalmente opcional) añade cielo procedural con nubes fbm en
movimiento y estrellas, viento en la vegetación (atributo `wind` del vértice),
rayos crepusculares desde el bloom, aberración cromática, motion blur de
cámara, cáusticas subacuáticas y split-tone. Además, en **todos** los presets
se hornea **AO voxel** en las mallas (sin coste por frame), se dibujan
**sombras de contacto** bajo mobs/jugadores y **partículas procedurales**
(polvo, esquirlas, ascuas); **Mejorado+** suma **sombras de nubes** (textura
procedural 64×64, 1 muestra por píxel) y **dispersión direccional** de la
niebla hacia el Sol. Clásico mantiene el camino directo y el fallback
`draw_mesh` sin cambios; los presets avanzados degradan a Mejorado/Clásico si
el shader no compila. El coste crece de Clásico a Mejorado, Alto y Ultra (más
muestras por píxel, cielo fbm y geometría animada en vertex shader; el render
target y los buffers de bloom añaden unos pocos MB); para equipos modestos
conviene bajar la escala de render al 50/75 % o usar Clásico.
`MC_GRAPHICS=classic|enhanced|high|ultra` permite fijar el preset al arrancar
para benchmarks/pruebas. Efectos de shaders comerciales que exigen mapas de
sombras, normales, profundidad o trazado de rayos (SSAO/SSR/sombras dinámicas,
PBR, GI/ray tracing) no se aplican porque el render voxel no expone esos
buffers; se han priorizado efectos GLSL 100 compatibles y con degradación
segura. La ventana es
escalable y los botones se compactan en alturas pequeñas (por ejemplo
1024×600).

Mediciones de referencia en una NVIDIA RTX 5060 Ti (release, `DISPLAY=:0`,
`MC_BENCH_FRAMES=180` y CPU de un núcleo):

| Escenario | Antes | Después |
|---|---|---|
| Trabajo por frame (`frame_ms`) | 5,464 ms | **0,559 ms** |
| Menú principal (CPU / RSS) | ~30,7 % / 149,8 MB | **~2,0 % / 132,1 MB** |
| Jugando (CPU / RSS) | ~29,5 % / 195,4 MB | **~2,7 % / 178,4 MB** |

En hardware sin shaders compatibles (o con `MC_NO_GPU_WORLD=1`) el juego usa
automáticamente el camino de respaldo y sigue funcionando. En `llvmpipe`
(render por software) la ruta GPU y el respaldo producen la misma imagen.

## Descargas (sin instalar Rust)

En **[Releases](https://github.com/richicru/MineRust/releases/latest)** están los
binarios de la versión **v0.4.0**, compilados automáticamente en GitHub Actions
para cada sistema (no hace falta instalar Rust, Cargo ni ningún entorno de
desarrollo):

| Sistema | Archivo | Uso |
|---|---|---|
| Linux x86_64 (glibc ≥ 2.35) | `minerust-linux-x86_64.tar.gz` | `tar -xzf minerust-linux-x86_64.tar.gz`, `chmod +x minerust`, `./minerust` |
| Windows x86_64 | `minerust-windows-x86_64.zip` | Descomprimir y doble clic en `minerust.exe` |
| macOS Apple Silicon (arm64) | `minerust-macos-arm64.tar.gz` | `tar -xzf`, `chmod +x minerust`, `./minerust` |
| macOS Intel (x86_64) | `minerust-macos-x86_64.tar.gz` | Igual que el anterior |

Cada release incluye el cliente (`minerust` / `minerust.exe`) y el servidor
dedicado headless (`minerust-servidor` / `minerust-servidor.exe`), además de
`SHA256SUMS.txt` con las sumas de comprobación. El servidor se arranca con
`./minerust-servidor --port 25565` (o `minerust-servidor.exe --port 25565` en
Windows) y no necesita ventana ni OpenGL.

Notas de ejecución:

- **Linux**: binario x86_64 compilado en Ubuntu 22.04; necesita glibc ≥ 2.35
  (Ubuntu 22.04+, Debian 12+, Fedora 36+…) y un escritorio X11/XWayland con
  OpenGL/GLES (los drivers habituales). No requiere instalar Rust. En
  distribuciones más antiguas, compila desde el código fuente con
  `cargo build --release`.
- **Windows**: ejecutable portable; Windows SmartScreen puede mostrar un aviso
  porque no está firmado digitalmente («Más información → Ejecutar de todas
  formas»).
- **macOS**: binario sin firmar ni notarizar con una cuenta de Apple Developer.
  Si Gatekeeper lo bloquea, ábrelo con clic derecho → **Abrir**, o ejecuta
  `xattr -dr com.apple.quarantine minerust` tras descomprimirlo.
- Las partidas se guardan en el directorio desde el que se ejecuta el binario:
  el guardado clásico `mundo.mcworld` y los mundos con nombre en `mundos/`
  (cada uno con su copia `.bak`).

## Requisitos e instalación

- **Rust** estable con Cargo (probado con Rust 1.100.1, edición 2021).
- **Linux**: bibliotecas X11/XWayland y un driver OpenGL/GLES (los habituales de
  cualquier escritorio). `jugar.sh` usa `DISPLAY=:0` si no está definido.
- **Windows/macOS**: macroquad es multiplataforma y el código no usa APIs
  específicas de Linux fuera del script `jugar.sh`; se compila con Cargo, aunque
  esta entrega se ha desarrollado y probado principalmente en Linux.

```bash
git clone https://github.com/richicru/MineRust.git
cd MineRust
cargo run --release
```

En Linux también puedes usar el lanzador, que compila en release si hace falta y
arranca el binario:

```bash
./jugar.sh
```

El guardado clásico vive en `mundo.mcworld` y los mundos con nombre en
`mundos/*.mcworld` (junto al directorio de trabajo), con copias `.bak`. Todas
las partidas son locales y están excluidas de Git.

## Multijugador

### Crear un servidor

**Servidor local desde el juego**: en el menú principal entra en
**Multijugador**, escribe una dirección (por defecto `127.0.0.1:25565`) y
pulsa **Crear servidor y jugar**. Se inicia un servidor en segundo plano en
`0.0.0.0:puerto` (guardando ediciones en `servidor.mcworld`) y el juego se
conecta automáticamente como cliente. Otros jugadores de la red local pueden
conectarse con la IP de tu equipo y ese puerto.

**Servidor dedicado headless** (sin ventana ni OpenGL, pensado para consumir
muy poca CPU/RAM):

```bash
./jugar.sh --server
# o directamente tras compilar:
./target/release/minerust-servidor --port 25565 --world servidor.mcworld --max-players 16
./target/release/minerust-servidor --help
```

Opciones: `--bind <ip>` (defecto `0.0.0.0`), `--port <puerto>` (defecto
`25565`), `--seed <u32>`, `--max-players <1-16>`, `--world <ruta>` (defecto
`servidor.mcworld`), `--no-save`, `--motd <texto>`. El guardado del servidor
es compacto (formato `MRSV` v2: semilla + tiempo + ediciones de bloques +
inventarios por nombre de jugador; escritura atómica cada 5 s si hay cambios
y al parar; los guardados v1 siguen cargando). En primer plano acepta `stop`
por consola.

### Conectarse

En el juego: **Multijugador** → escribe o **pega** (`Ctrl+V` / `Cmd+V` /
`Shift+Insert`) la `IP:puerto` (si omites el puerto se usa `25565`), elige tu
**nombre de jugador** con `Tab` o clic en el segundo campo (por defecto, el
usuario del sistema) → **Conectar** (o Enter). El campo de dirección admite
dominios, IPv4, IPv6 entre corchetes (`[::1]:25565`) y descarta espacios o
caracteres inválidos; el nombre admite letras, números, `_` y `-` (máx. 16).
Al conectar se muestra arriba a la izquierda el estado del servidor, tu nombre
y la lista de jugadores; los jugadores remotos se dibujan en el mundo y las
ediciones de bloques se replican entre todos.

El **inventario del jugador se guarda por nombre en el servidor** (ranuras,
pila del cursor y armadura equipada): al reconectar con el mismo nombre se
recupera automáticamente, y otro nombre empieza con inventario vacío. Si el
nombre ya está en uso, el servidor asigna un sufijo para no mezclar partidas.
Al morir, el inventario se vacía (también en el servidor) y los objetos caen
al suelo con un retardo de recogida de 2 s.

### Diseño eficiente y alcance

- El servidor **no mantiene el mundo entero en memoria**: solo semilla, mapa
  de ediciones y estados de jugadores (decenas de KB para un servidor
  vacío). Los clientes regeneran el terreno determinista con la semilla y
  aplican las ediciones recibidas, así que **no se transfieren chunks**.
- TCP binario con frames `[len u16][tipo u8][payload]`, little-endian,
  `TCP_NODELAY`, snapshots de jugadores a 20 Hz, edits en lotes iniciales y
  E/S no bloqueante con buffers acotados en el servidor (sin busy-wait). El
  protocolo v2 añade `C_INVENTORY` y `S_WELCOME` con nombre asignado e
  inventario persistido; los guardados de servidor v1 migran al cargar.
- El cliente sigue enviando estado/edits aunque tengas abierto el inventario,
  la pausa u otro menú, y su hilo de red repite un **keepalive** cada 500 ms:
  minimizar o perder el foco no provoca desconexiones por inactividad (timeout
  del servidor amplio, 300 s).
- Alcance de esta versión básica: ediciones de bloques, posiciones/orientación
  de jugadores, hasta 16 jugadores, chat en protocolo e inventario/armadura
  persistidos por nombre en el servidor. El Nether/End y las entidades del
  mundo (mobs, drops en el suelo) no se sincronizan todavía entre clientes.

## Audio

Todo el audio es **original y procedural** (no se incluye ningún sonido ni
música de Mojang): se sintetiza en memoria como WAV PCM y se reproduce con el
primer reproductor disponible del sistema (`paplay`, `aplay` o `ffplay` en
Linux; `afplay` en macOS; PowerShell en Windows). La música ambiental es un
pad suave y diatónico en Do mayor con campanillas pentatónicas (sin vibrato),
pensado para sonar ligero de fondo. Si no hay reproductor o se ejecuta en modo
headless/pruebas (`MC_AUTOTEST`, `MC_SMOKE`, `MC_AI`) el juego funciona en
silencio. `M` silencia/reactiva; `MC_AUDIO=0` lo desactiva y `MC_AUDIO=1` lo
fuerza.

## Capturas

| Herramientas 3D en la mano | Overlay «dev» con F3 |
|---|---|
| ![Pico de diamante 3D en la mano](docs/screenshots/hand-tools.png) | ![Overlay de depuración F3](docs/screenshots/debug-f3.png) |

| Inventario creativo (catálogo + categorías) | Opciones con dificultad |
|---|---|
| ![Inventario creativo de MineRust](docs/screenshots/creative-inventory.png) | ![Opciones de MineRust con dificultad](docs/screenshots/options-difficulty.png) |

## Estructura del proyecto

```text
src/
  main.rs          bucle principal, render, HUD, mano, interacción, opciones
  world.rs         almacenamiento de chunks, variantes, luz, fluidos
  meshing.rs       mallado por chunk, geometrías especiales (antorcha, puerta…)
  world_gpu.rs     renderizador VBO/IB estáticos + pipeline GLSL 100 con fallback y niebla
  graphics.rs      presets Clásico/Mejorado/Alto, atmósfera, sol/luna y uniformes de postproceso
  textures.rs      atlas procedural (tiles 16×16) e iconos de ítems
  creative.rs      catálogo creativo, categorías, búsqueda y pick block
  biome.rs         biomas deterministas del Overworld
  chunk_stream.rs  ventana activa / streaming y chunks dinámicos
  audio.rs         síntesis WAV original, música y efectos
  difficulty.rs    dificultades (Pacífico/Fácil/Normal/Difícil)
  blocks.rs        definiciones de bloques y reglas de forma/orientación
  items.rs         ítems, herramientas, materiales, recetas/drops
  player.rs        física, cámara, vida, armadura, inventario del jugador
  mobs.rs          IA, física, combate, spawn y jefes
  redstone.rs      redstone, puertas, trampillas, repetidores
  save.rs          guardado/carga MCBS v25 (mundos con nombre, versión, chunks dinámicos y .bak)
  menu.rs          menús, lista de mundos guardados, entrada de nombre y Multijugador
  net.rs           protocolo TCP binario, servidor dedicado y cliente multijugador
  lib.rs           biblioteca compartida (net) con el servidor headless
  bin/servidor.rs  binario `minerust-servidor` (servidor dedicado sin ventana)
  ai.rs            modo de pruebas por stdin (MC_AI=1)
  autotest.rs      autotest interno (MC_AUTOTEST=1)
  …                crafting, furnace, chest, potions, achievements, weather…
jugar.sh           lanzador release (con --server arranca minerust-servidor)
ai_probe.py        sonda end-to-end con entrada real (Xvfb + xdotool)
selftest_bugs.py   regresiones de bugs históricos y de mano/brazo
docs/              capturas, informe de desarrollo con IA y documentación
```

Cada módulo de lógica incluye sus propios tests unitarios (`cargo test`).

## Pruebas

```bash
cargo test                 # tests unitarios (730 en el último cierre)
cargo build --release      # binario optimizado
```

Pruebas de integración opcionales (requieren `Xvfb`, `xdotool`, Python 3 con
Pillow y el binario `target/debug/minecraft-basico` compilado):

```bash
cargo build
python3 selftest_bugs.py   # 24 comprobaciones de píxeles y manos (crea capturas st_*.png)
```

`ai_probe.py` es la sonda completa de la ruta de comandos IA (869 comprobaciones);
está pensada para ejecutarse en una copia aislada con un `mundo.mcworld` de
pruebas, ya que algunos pasos cargan y modifican archivos de partida. Consulta
[CONTRIBUTING.md](CONTRIBUTING.md) antes de lanzarla.

## Desarrollo con IA local

MineRust se desarrolló principalmente con **OpenCode 2.5.1** conectado a un
modelo **Qwen4-35B-A3B-NVFP4** ejecutado localmente con **Basalt 0.7.2** (API
compatible con OpenAI, contexto máximo de 262 144 tokens y decodificación
especulativa). El informe del 17-dic-2026 registra 13 966 peticiones al modelo
(13 718 en la sesión principal del juego), una media ponderada de ~111 tok/s,
~15,7 millones de tokens de salida y ~1 845 millones de tokens de contexto
reutilizados (~98 %). El equipo de desarrollo fue un Ryzen 7 5700X con 32 GB de
RAM y una RTX 5060 Ti de 16 GB, sobre Ubuntu 26.04.1.

La revisión posterior, las correcciones de calidad, la optimización GPU y los
ajustes de jugabilidad se hicieron sobre esa base. El resumen completo del
informe (hardware, configuración del modelo, métricas e incidencias) está en
[docs/DESARROLLO_IA.md](docs/DESARROLLO_IA.md).

## Contribuir

¡Las contribuciones son bienvenidas! Lee [CONTRIBUTING.md](CONTRIBUTING.md)
para conocer el flujo de trabajo, estilo del código, cómo ejecutar los tests y
las normas para enviar cambios o reportar problemas.

## Licencia

[MIT](LICENSE) © 2026 richicru.

## Aviso legal

MineRust es un proyecto de fans sin afiliación con Mojang Studios ni Microsoft.
«Minecraft» se menciona únicamente como referencia descriptiva del género.
Todas las texturas, modelos y datos del juego se generan de forma procedural en
el código; no se distribuye ningún asset, sonido, música ni código original de
Minecraft.
