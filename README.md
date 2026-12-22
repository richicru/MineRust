# MineRust

**Clon jugable de Minecraft básico escrito en Rust con [macroquad](https://macroquad.rs/).**
Todo el arte es procedural y original (texturas pixel-art generadas en código); no se
incluye ningún recurso de Mojang/Microsoft.

![Captura de MineRust al aparecer en el mundo](docs/screenshots/gameplay.png)

## Características

- **Mundo voxel** de 192×192×256 (144 chunks de 16×16×256, semilla fija `1337`) con generación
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
  al acercarse al borde de la región inicial de 192×192×256, el Overworld
  genera chunks nuevos (terreno, biomas, cuevas, menas, agua, árboles y
  plantas, con luz propia) y los guarda en el formato v28; caminar más allá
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
  Incluye las recetas clásicas de 1.0 que faltaban: **cama** (3 lanas de
  cualquier color + 3 tablones), **semillas de melón** (1 rodaja → 1 semilla) y
  **valla de ladrillo del Nether** (6 bloques → 6 vallas).
- **Diseños 3D con IA (MapForge)**: el script externo `mapforge/ai_design.py`
  convierte **texto e imágenes** en planos 3D y construcciones reales de
  MineRust (24 tipos: castillo, torre, faro, casa, iglesia, palacio, templo,
  pirámide, molino, puente, barco, árbol, estatua, robot, arena, rascacielos,
  nave espacial, fuente, muralla, invernadero, observatorio, fábrica, granero
  y edificio cívico) usando **Ollama local**, endpoint OpenAI-compatible
  opcional o planificador offline determinista; genera `.mcworld`,
  `.mcstruct`, malla `.obj/.mtl` para Blender y render isométrico PNG, y puede
  instalar la estructura en un **servidor en vivo** para colocarla adaptada al
  terreno (ver [MapForge](#mapforge-aplicación-externa-para-editar-mapas)).
- **Soporte de bloques clásico**: la nieve, hierba alta, flores, setas,
  cultivos de trigo, tallos de melón/calabaza, moco del Nether, caña de azúcar
  (toda la columna), antorchas, palancas, botones, placas, repetidores, raíles,
  cable de redstone, escaleras, puertas y trampillas se rompen (y sueltan su
  drop con la herramienta correspondiente) al retirar el bloque que los
  sostiene.
- **Mobs**: cerdo, oveja, vaca, pollo, calamar, zombi, esqueleto, creeper, araña,
  enderman, pigman zombi, ghast, blaze, cubo de magma, slime y jefe final
  (dragón del End con cristales curativos); cría, esquilado, drops y combate.
  **Movimiento fluido a 60 FPS**: la simulación sigue a 20 Hz pero el render
  interpola posición y yaw entre ticks (con snap en teletransportes); al
  recibir un golpe tienen **animación de daño** (tinte rojo, squash e
  inclinación hacia atrás en la dirección del empuje) y **retroceso físico**
  suave con fricción que **tiene prioridad sobre la IA mientras dura** (así
  los animales y enemigos que persiguen también retroceden visiblemente al
  ser golpeados y después reanudan su persecución). Las espadas de
  madera/piedra/hierro/diamante hacen
  4/5/6/7 HP (Minecraft 1.0) y los picos respetan los niveles de cosecha
  clásicos (hierro y lapislázuli: piedra+; oro y diamante: hierro+).
- **Multijugador Fase 1 (protocolo v7 cifrado)**: servidor dedicado
  **headless** (`minerust-servidor`, sin ventana ni OpenGL; `./jugar.sh --server`),
  opción **Crear servidor y jugar** en el menú Multijugador y conexión por
  **IP:puerto** o invitación `minerust://`, con pegado multiplataforma
  (`Ctrl+V`, `Cmd+V`, `Shift+Insert`). El menú incluye **nombre y contraseña
  opcional**, lista de **servidores guardados y LAN** con ping/MOTD/versión,
  botones **Reconectar** y **Copiar invitación**, y descubrimiento multicast
  en la red local. **Comprobación de versión cliente/servidor**: el handshake
  intercambia la versión de MineRust y el protocolo y **rechaza cualquier
  desajuste** con un mensaje explícito (`ERROR DE VERSIÓN: cliente … ≠
  servidor …`); la pantalla Multijugador muestra siempre una banda visible con
  las versiones de cliente y servidor (y el estado por servidor en la lista) y
  el HUD de partida muestra ambas versiones conectadas. El transporte usa
  **X25519 + ChaCha20-Poly1305** (claves de
  sesión con HKDF, huella TOFU del servidor) y cuentas persistentes con **ID,
  token de dispositivo o contraseña**; el servidor guarda por cuenta
  **posición, vida, hambre, XP, modo, cama/spawn, logros, inventario, cursor y
  armadura**, ediciones por **dimensión con variante** (Nether/End incluidos),
  tiempo, clima y dificultad compartidos. Incluye **chat en partida (T)**
  con historial desplazable, `/msg`, canal de equipo (`/team`, `/t`), comandos
  de administración, **roles** (propietario/admin/mod/jugador), whitelist,
  bans, mute, `server.properties`, consola con comandos, copias `.bak`
  rotativas/`backup`/`restore`, parada segura con SIGINT, watchdog
  (`max-tick-time`), **protección de spawn 33×33**, kit inicial, panel de
  normas y **guardado MRSV v4** retrocompatible con v1/v2/v3. La simulación
  compartida incluye **cofres, hornos, brewing y jukeboxes autoritativos en el
  servidor**, **drops con id del servidor** (incluidos los de muerte) y
  **mobs, proyectiles y orbes de XP** mediante un **anfitrión autoritativo
  explícito** con instantáneas a 20 Hz y acciones reenviadas para invitados.
  El **PvP** (clic izquierdo con alcance) se valida en el servidor (PvP activo,
  objetivo conectado, misma dimensión y distancia) y aplica daño de armadura,
  retroceso y Fire Aspect/Sharpness/Fuerza; con `pvp=false` no se ofrece ni
  daña. Los jugadores remotos tienen **skin básica
  original** con cara por defecto, **nombre encima de la cabeza**, orientación
  según hacia dónde miran y **brazos/piernas articulados** que se balancean al
  andar y con mayor amplitud al esprintar.
- **Audio original procedural**: música ambiental, melodías propias para cada
  disco de música y efectos de romper/colocar/daño/recoger/clic, sintetizados
  en WAV y reproducidos con el reproductor del sistema (`paplay`/`aplay`/
  `ffplay`, `afplay` o PowerShell); `M` silencia/reactiva. Sin assets externos.
- **Mecánicas**: minería con herramientas y durabilidad, **sigilo** (`Ctrl`:
  velocidad reducida, no caer de bordes, no pisar cultivos), cultivos y
  agricultura, pesca, **soltar objetos con `Q`** (pila completa con `Ctrl+Q`), clima (lluvia, tormenta, nieve, rayos), ciclo día/noche,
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
  el **nombre del mundo** y la **versión del juego** (`v0.7.0`) además del
  formato (`v28`), y la lista muestra ambos datos en cada fila. El guardado
  clásico `mundo.mcworld` y los guardados antiguos siguen cargando (se marcan
  como «sin versión registrada»).
- **Altura ampliada a 256 capas**: el mundo pasa de 128 a **256 bloques de
  altura** (Y 0..255, la altura clásica de Minecraft 1.0) para construcciones
  grandes. El terreno del Overworld conserva su relieve (base 24 ± 14, nivel
  del mar 18); los guardados v27/v26 (256/128 capas) y v25 y anteriores (64
  capas) se migran al cargar expandiendo cada columna con aire arriba, sin
  perder posiciones ni ediciones; los mapas nuevos se escriben en `MCBS v28`.
- **Trucos y comandos en modo 1 jugador**: al crear un mundo se elige
  **Trucos: SÍ/NO** (tecla `Tab` o clic) y también se puede activar o
  desactivar desde el botón **Trucos** del menú de pausa; el ajuste se
  persiste en el guardado v28. Con trucos activados, `T` o `/` abre el chat
  local y admite comandos como `/gamemode creative` (o `survival`, `1`, `0`,
  `toggle`), `/give @s <ítem> [cantidad]`, `/tp <x> <y> <z>` (con `~`),
  `/time set|add|query`, `/weather clear|rain|storm`,
  `/difficulty peaceful|easy|normal|hard`, `/seed`, `/clear [ítem]` y
  `/help`. Sin trucos los comandos se rechazan con un aviso claro.
- **Interfaz legible**: revisión de tamaños y colores de fuente en menús,
  pantalla Multijugador, HUD, inventario, hornos, cofres y mesas (textos de
  ayuda más grandes y con contraste, bandas oscuras bajo el HUD, avisos de
  error sobre recuadro rojo y versión visible en el menú principal).
- **Guardado robusto**: escritura atómica y copia `.bak` por mundo; el formato
  binario `MCBS` es retrocompatible con versiones anteriores.

> Estado de pruebas en el último cierre (22-dic-2026): `cargo test` **765/765**
> (739 del juego + 26 de red/cripto), `selftest_bugs.py` **24/24**,
> `MC_AUTOTEST=1` **915/915**, `ai_probe.py` **869/869**, MapForge
> `cargo test` **21/21**, importador Minecraft **11/11** y `test_ai_design.py`
> **13/13** (ver [Pruebas](#pruebas)). Las cifras pueden variar al añadir tests.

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
| `Q` / `Ctrl+Q` | Soltar 1 objeto / la pila completa de la ranura seleccionada delante del jugador |
| `E` | Inventario (en creativo: catálogo con buscador y categorías) / cerrar GUI |
| `T` o `/` | Abrir el chat (multijugador o comandos locales con trucos) · Enter envía · Esc cierra · ↑/↓ historial |
| `Ctrl+V` / `Cmd+V` / `Shift+Insert` | Pegar en los campos de texto (IP:puerto, nombre de jugador y nombre de mundo) |
| `[` `]` | Bajar / subir sensibilidad del ratón |
| `Esc` | Pausa / volver |
| **`F3`** | **Mostrar/ocultar datos «dev»** (FPS, posición, bioma, chunks activos…) |
| `M` | Silenciar / reactivar el audio |
| **`F11`** | **Pantalla completa / ventana** |

## Mundos guardados

- **Jugar · nuevo mundo / creativo / hardcore** abre una pantalla para escribir
  el nombre (máx. 32 caracteres; se sugiere uno libre) y elegir **Trucos:
  SÍ/NO** (`Tab` o clic) para permitir comandos en ese mundo. Si el nombre ya
  existe, se pide confirmación antes de reemplazarlo. En partida, el botón
  **Trucos** de la pausa permite activarlos o desactivarlos en cualquier
  mundo de un jugador (el estado se guarda con la partida).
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
binarios de la versión **v0.7.0**, compilados automáticamente en GitHub Actions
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
**Multijugador**, escribe una dirección (por defecto `127.0.0.1:25565`) y pulsa
**Crear servidor y jugar**. Se inicia un servidor en segundo plano en
`0.0.0.0:puerto` (guardando en `servidor.mcworld`, con `servidor.properties`
opcional) y el juego se conecta automáticamente como cliente. La pantalla
muestra el enlace de invitación `minerust://IP:puerto`; el botón **Copiar
invitación** lo copia al portapapeles y otros jugadores pueden pegarlo
directamente en el campo de dirección. El servidor anuncia su presencia por
LAN multicast (`224.0.2.60:4445`), de modo que los clientes en la misma red lo
ven en la lista sin escribir la IP.

**Servidor dedicado headless** (sin ventana ni OpenGL, pensado para consumir
muy poca CPU/RAM):

```bash
./jugar.sh --server
# o directamente tras compilar:
./target/release/minerust-servidor --port 25565 --world servidor.mcworld --max-players 16
./target/release/minerust-servidor --help
```

Opciones CLI: `--config <ruta>` (defecto `server.properties`),
`--bind <ip>` (defecto `0.0.0.0`), `--port <puerto>` (defecto `25565`),
`--seed <u32>`, `--max-players <1-16>`, `--world <ruta>` (defecto
`servidor.mcworld`), `--no-save`, `--motd <texto>`, `--whitelist`,
`--spawn-protection <n>`, `--difficulty <peaceful|easy|normal|hard>`,
`--pvp <on|off>`, `--no-lan`, `--max-tick-time <ms>` (watchdog de ticks
lentos; 0 lo desactiva). Si `server.properties` no existe se crea con
valores por defecto; el archivo admiten claves como `server-ip`, `server-port`,
`max-players`, `motd`, `level-name`, `level-seed`, `white-list`,
`enforce-whitelist`, `spawn-protection` (radio en bloques, 16 = 33×33),
`pvp`, `difficulty`, `gamemode`, `backup-count`, `lan-announce` y
`max-tick-time`.

**Consola**: acepta `help`, `status`, `list`, `say <texto>`, `seed`,
`motd <texto>`, `time get|set|add`, `weather <clear|rain|storm>`,
`difficulty`, `pvp on|off`, `kick <jugador> [motivo]`,
`ban <jugador> [motivo]`, `pardon <jugador>`, `mute`/`unmute`,
`op <jugador> [player|mod|admin|owner]`, `deop`, `reset <jugador>`,
`whitelist on|off|add|remove|list`, `place <archivo.mcstruct> <x> <z>
[--raw --air --no-clear --no-foundation --foundation-block bloque --depth N --y N]`,
`save`, `backup`, `restore [copia|latest]` y `stop`. `place` adapta en vivo
la estructura `.mcstruct` al terreno (mediana de alturas reales sobre el nivel del mar, cimientos,
limpieza del volumen) y la difunde/guarda sin reiniciar. Ctrl+C
(SIGINT/SIGTERM en Unix) guarda y detiene de forma segura. `save` escribe de forma atómica en el formato
`MRSV` v4 (semilla, tiempo, ediciones por dimensión con variante, perfiles,
inventarios, cuentas, whitelist/bans/mute, clave de identidad del servidor,
contenedores y drops) y rota copias `.bak`/`.bak.N`; `backup` crea una
instantánea con marca de tiempo y `restore` recarga una copia en caliente. El
watchdog avisa por consola de ticks lentos y detiene el servidor con guardado
final si un tick supera `max-tick-time` (60 s por defecto).

### Conectarse

En el juego: **Multijugador** → escribe o **pega** (`Ctrl+V` / `Cmd+V` /
`Shift+Insert`) la `IP:puerto` (si omites el puerto se usa `25565`) o una
invitación `minerust://IP:puerto`. El campo de dirección admite dominios, IPv4
e IPv6 entre corchetes (`[::1]:25565`) y descarta espacios o caracteres
inválidos. Con `Tab` o clic pasas entre **dirección**, **nombre de jugador**
(por defecto el usuario del sistema; letras, números, `_` y `-`, máx. 16,
saneado) y **contraseña opcional** (ASCII imprimible, máx. 64; nunca se guarda
en claro en disco). Debajo, la lista de **servidores guardados y LAN** muestra
MOTD, versión, jugadores y latencia; un clic rellena los campos. **Conectar**
(o Enter) inicia la conexión, **Reconectar** usa el último servidor guardado
(o los campos actuales) y **Cancelar** vuelve al menú principal. En partida,
`Esc` abre la pausa multijugador con **Desconectar del servidor**; al volver a
Multijugador el servidor aparece en la lista para reconectar. Si la conexión
falla, la pantalla recuerda revisar IP/puerto, firewall y reenvío TCP del
router o usar una VPN LAN (ZeroTier/Tailscale).

### Cuentas, seguridad y persistencia

- **Transporte cifrado**: el cliente genera una clave efímera X25519, se
  establece una clave de sesión con el servidor (HKDF-SHA256) y todo el
  tráfico posterior viaja cifrado y autenticado con ChaCha20-Poly1305. El
  cliente guarda la huella del servidor (TOFU) en `.minerust_client.dat`: si
  cambia, se rechaza la conexión para evitar suplantaciones. Las credenciales
  se intercambian ya dentro del canal cifrado.
- **Cuentas por nombre**: el servidor genera un ID persistente por nombre y un
  token de dispositivo; al primer ingreso desde un equipo el cliente guarda el
  token, y en equipos nuevos se puede usar la contraseña opcional (hash
  PBKDF2-HMAC-SHA256 con sal). Si nadie ha reclamado un nombre, se crea la
  cuenta; si ya existe y no coincides ni por token ni por contraseña, el
  servidor rechaza el ingreso y un admin puede usar `/reset <nombre>`. La
  primera cuenta del servidor es **propietario**. Dos jugadores no pueden usar
  el mismo nombre a la vez.
- **Roles y moderación**: `propietario`, `admin`, `mod` y `jugador`; whitelist
  por nombre (`white-list` + `--whitelist`), bans persistentes, mute, kick,
  `/op`/`/deop`, logs de conexiones/chat/comandos en la consola y timeouts de
  handshake para clientes no autenticados. Los comandos por chat incluyen
  `/help`, `/list`, `/seed`, `/motd`, `/me`, `/msg` (`/tell`/`/w`), `/team`
  (`create|join|leave|list`) y `/t` para el canal de equipo, `/time`,
  `/weather`, `/tp`, `/place <archivo.mcstruct> <x> <z>`, `/kick`,
  `/mute`/`/unmute`, `/ban`/`/pardon`, `/op`/`/deop`, `/whitelist`, `/save`,
  `/backup`, `/restore` y `/stop` con permisos por rol. `/place` (solo admin o
  propietario) toma el `.mcstruct` de la carpeta `estructuras/` del servidor
  y lo coloca adaptándolo al terreno en caliente; las ediciones se guardan al
  momento en `MRSV v4`, se envían por lotes a los clientes listos y los
  clientes nuevos las reciben al entrar. Opciones: `--y N` (altura fija),
  `--raw` (sin adaptar), `--air` (con `--raw`), `--no-clear`,
  `--no-foundation`, `--foundation-block <bloque|id>` y `--depth N`.
- **Perfil persistente por cuenta**: al reconectar se recuperan posición,
  vida, hambre/saturación/agotamiento, XP, modo, punto de aparición/cama,
  logros, dimensión activa, inventario (36 ranuras), pila del cursor y armadura
  equipada. Al morir el inventario se vacía también en el servidor y los
  objetos caen al suelo con 2 s de retardo. Un nombre nuevo empieza con el
  **kit inicial** (pico/hacha/pala/espada de madera, pan, antorchas, tablones y
  adoquines) y ve un panel de **normas, controles y primer objetivo**.
- **Mundo compartido**: mundo determinista por semilla sin transferencia de
  chunks; las ediciones replican bloque, **variante** (escaleras, losas,
  calabazas…) y **dimensión** (Overworld, Nether y End), con lotes comprimidos
  por delta+varint y streaming de alta sin el antiguo techo de 256 KiB (probado
  con 30 000 ediciones). El servidor valida alcance, dimensión, límite de
  ediciones, variantes, **protección de spawn 33×33** (los roles mod o
  superiores pueden construir allí), posición anti-teletransporte y estado de
  jugador; el cliente revierte sus ediciones rechazadas por el servidor
  (bloque/variante fantasma), incluidas las protegidas por el spawn. El tiempo,
  clima, dificultad, PvP, dormir en cama y el mensaje del día se sincronizan
  desde el servidor.
- **Contenedores, drops y entidades compartidas (v0.6.0)**:
  - **Contenedores autoritativos en servidor**: cofres, hornos, mesas de
    brewing y jukeboxes se guardan en el servidor, se validan contra el bloque
    existente, se tickean a 20 Hz en el servidor (fundición, destilación y
    reproducción de discos) y se difunden a todos los clientes; romper el bloque
    los elimina y se persisten en `MRSV` v4.
  - **Drops compartidos**: los objetos del suelo (incluidos los soltados al
    romper bloques, contenedores y al morir) reciben un id del servidor; los
    clientes simulan la caída localmente, el servidor valida el alta y la
    recogida (parcial o total), envejece/despawnea a los 5 min y persiste los
    drops en `MRSV` v4.
  - **Anfitrión autoritativo de entidades**: el primer cliente conectado (o el
    siguiente listo si se va) es el anfitrión; su simulación de mobs,
    proyectiles (flechas, fireballs, perlas, ojos, splash y bolas de nieve) y
    orbes de XP se replica a los invitados con instantáneas a 20 Hz. Los
    invitados ven los mobs interpolados y sus golpes/interacciones (atacar,
    esquilar, ordeñar/teñir, comerciar con trigo, lanzar proyectiles, disparar
    el arco y recoger XP) se reenvían como acciones al anfitrión, que las
    aplica sobre la simulación y difunde el botín resultante.
  - **Límites documentados**: los mobs y proyectiles del anfitrión pertenecen a
    su dimensión activa (un invitado en otra dimensión no ve esos mobs); la IA
    de los mobs apunta al jugador del anfitrión (no a los invitados); las
    vagonetas, fluidos, redstone, fuego, TNT, cultivos y clima local siguen
    simulándose en cada cliente (la nieve del clima se aplica en lote y solo
    en local, sin relight por celda ni envío masivo de ediciones al servidor);
    el inventario y el perfil se aceptan del cliente autenticado (sin
    anti-cheat de inventario). El chat es texto plano
    (sin prefijos de color ni autocompletado); los equipos son de sesión y aún
    no persisten entre reinicios.

## MapForge (aplicación externa para editar mapas)

En `mapforge/` hay una **aplicación externa independiente en Rust (solo `std`,
sin dependencias)** para generar y editar mapas `.mcworld` con estructuras
grandes y coherentes, sin cargar el juego:

- **Desde un modelo 3D** (`.obj` con materiales/colores `.mtl` o `.stl` binario
  o ASCII): voxelización exacta triángulo-caja, escala/altura ajustables,
  materiales mapeados a bloques, relleno macizo opcional y limpieza de
  fragmentos.
- **Desde una fotografía** (PNG/BMP/PPM nativo; JPEG mediante ImageMagick o
  ffmpeg si están instalados): bajorrelieve, fachada en relieve o mosaico de
  bloques con cuantización a la paleta de MineRust, dithering opcional y
  pedestal.
- **Plantilla procedural del Coliseo Romano** (`mapforge colosseum`): anfiteatro
  elíptico con tres pisos de arcos, ático, pilastras, cornisas, ambulatorio,
  graderío escalonado, pasillos radiales y arena; se genera en un mapa
  192×192×256 en segundos.
- **Diseños 3D con IA (`mapforge/ai_design.py`)**: texto e imágenes → plan
  arquitectónico JSON (Ollama local, OpenAI-compatible opcional u offline) →
  motor 3D procedural de MapForge (`design`) con 24 tipos de construcción,
  paleta de bloques real, rasgos (torres, almenas, banderas, foso, cúpula,
  jardín, columnas…) y estilo; salidas `.mcworld`, `.mcstruct`, malla `.obj` +
  `.mtl` para Blender/visores y render isométrico sombreado PNG (`render`).
  Con solo imagen y sin IA de visión usa el relieve fotográfico 3D (`photo`).
- **Servidor en vivo**: el servidor dedicado incorpora `place` (consola) y
  `/place` (chat admin/propietario) para colocar un `.mcstruct` **en
  caliente**, calculando la altura del terreno del footprint con la semilla y
  las ediciones existentes (y evitando quedar bajo el nivel del mar),
  añadiendo cimientos, limpiando el volumen y
  difundiendo las ediciones a los clientes; el script copia la estructura a
  `estructuras/` con `--server-dir estructuras` y muestra el comando exacto.
- **Importador de Minecraft (`mapforge/mc_import.py`)**: script Python 3 solo
  con biblioteca estándar que convierte construcciones exportadas de Minecraft
  (`.schematic` clásico 1.12 e IDs 0..255, `.schem` Sponge v1/v2/v3,
  estructuras vanilla `.nbt`, `.litematic` y `.mcstructure` de Bedrock) a
  `.mcstruct`/`.mcworld`. Sustituye automáticamente bloques modernos que
  MineRust no tiene por el equivalente más parecido (deepslate, tuff,
  blackstone, cobre, maderas de mangrove/cherry/bamboo/pale oak, sculk,
  amatista, bloques coloreados, etc.), informa de los mapeos exactos,
  aproximados y desconocidos, y permite rotación/espejo/recorte y colocación
  en mapas nuevos (`--out`) o existentes (`--map`, `--at`).
- **Editor y render**: `blank`, `set`, `fill`, `place` (estructuras
  `.mcstruct`), `spawn`, `extract`, `info`, `preview` (PNG de planta / alzado
  frontal / lateral), `render` (isométrico 3D sombreado), `obj` (malla
  `.obj/.mtl` desde mapa o estructura), `image-info` e `image-resize`.

```bash
cargo build --release --manifest-path mapforge/Cargo.toml
BIN=mapforge/target/release/mapforge

$BIN colosseum --out coliseo.mcworld --name "Coliseo Romano"
$BIN preview coliseo.mcworld coliseo_front.png --view front --scale 3
$BIN model edificio.obj --out edificio.mcworld --size 140 --solid
$BIN photo foto.jpg --out foto.mcworld --width 120 --max-height 90 --depth 5
$BIN place coliseo.mcworld estructura.mcstruct 10 5 30
$BIN fill coliseo.mcworld 96 80 96 96 82 96 "Stone Brick"
$BIN set coliseo.mcworld 96 90 96 Air
$BIN info coliseo.mcworld

# Importar una construcción de Minecraft (WorldEdit .schem/.schematic,
# estructura vanilla .nbt, Litematica .litematic o Bedrock .mcstructure)
python3 mapforge/mc_import.py castillo.schem --out castillo.mcworld --name "Castillo"
python3 mapforge/mc_import.py torre.schematic --map castillo.mcworld --at 20,5,30

# Texto/imagen -> diseño 3D real con IA local u offline + malla OBJ + render
python3 mapforge/ai_design.py --text "castillo medieval con torres y banderas" \
    --out castillo_ia.mcworld --structure castillo_ia.mcstruct \
    --obj castillo_ia.obj --preview castillo_ia.png
python3 mapforge/ai_design.py --image foto_faro.jpg --text "faro rojo y blanco" \
    --structure faro.mcstruct --preview faro.png
python3 mapforge/ai_design.py --image dibujo.png --out relieve.mcworld \
    --structure relieve.mcstruct --preview relieve.png

# Instalar en estructuras/ del servidor en vivo y obtener el comando place
python3 mapforge/ai_design.py --text "granero rojo con silo" \
    --structure granero.mcstruct --server-dir estructuras
# -> consola: place granero.mcstruct 80 80   |   chat admin: /place granero.mcstruct 80 80
```

Los mapas generados se abren directamente con **Continuar** / **Mundos
guardados** en MineRust (formato `MCBS v28`, altura 256 con flag de trucos;
también lee y migra v27 de 256 sin trucos, v26 de 128 capas y v25 de 64). La
guía completa de opciones y formatos está en
[`mapforge/README.md`](mapforge/README.md). El formato `.mcstruct` permite
guardar y reutilizar construcciones; si una construcción no cabe en
192×192×256, MapForge devuelve un error claro en vez de recortarla.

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
  save.rs          guardado/carga MCBS v28 (altura 256, trucos, migración v27/v26/v25→256, mundos con nombre, chunks dinámicos y .bak)
  commands.rs      comandos del modo 1 jugador con trucos (/gamemode, /give, /tp, /time, /weather…)
  menu.rs          menús, lista de mundos guardados, entrada de nombre y Multijugador
  net.rs           protocolo TCP v7 (verificación de versión cliente/servidor), identidades, chat, configuración, contenedores, drops, instantáneas, PvP, servidor dedicado y cliente
  crypto.rs        SHA-256/HMAC/HKDF/PBKDF2, ChaCha20-Poly1305 y X25519 en Rust puro
  lib.rs           biblioteca compartida (crypto + net) con el servidor headless
  bin/servidor.rs  binario `minerust-servidor` (servidor dedicado sin ventana)
  ai.rs            modo de pruebas por stdin (MC_AI=1)
  autotest.rs      autotest interno (MC_AUTOTEST=1)
  …                crafting, furnace, chest, potions, achievements, weather…
jugar.sh           lanzador release (con --server arranca minerust-servidor)
ai_probe.py        sonda end-to-end con entrada real (Xvfb + xdotool)
selftest_bugs.py   regresiones de bugs históricos y de mano/brazo
docs/              capturas, informe de desarrollo con IA y documentación
mapforge/          aplicación externa MapForge (modelos 3D, fotos, Coliseo, editor .mcworld/.mcstruct, IA diseño 3D: ai_design.py, design.rs, render.rs, test_ai_design.py)
```

Cada módulo de lógica incluye sus propios tests unitarios (`cargo test`).

## Pruebas

```bash
cargo test                 # tests unitarios (765 en el último cierre: 739 juego + 26 red)
cargo test --manifest-path mapforge/Cargo.toml   # MapForge (21 tests: diseño 3D, JSON, render, editor)
python3 mapforge/test_mc_import.py               # importador Minecraft (11 tests)
python3 mapforge/test_ai_design.py               # IA diseño 3D: offline, mocks Ollama/OpenAI y salidas MapForge (13 tests)
cargo build --release      # binario optimizado del juego
cargo build --release --manifest-path mapforge/Cargo.toml   # binario MapForge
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
