# MapForge — generador y editor externo de mapas para MineRust

MapForge es una **aplicación externa** (crate Rust independiente, solo `std`,
sin dependencias) para crear y editar mapas `.mcworld` de MineRust 0.7.0 con
construcciones grandes y coherentes:

- **Modelos 3D**: convierte archivos **OBJ** (con materiales/colores `.mtl`) y
  **STL** (binario o ASCII) en bloques mediante voxelización exacta
  triángulo-caja (SAT), con limpieza de fragmentos, relleno macizo opcional y
  escala/altura controladas.
- **Fotografías**: convierte una imagen (**PNG/BMP/PPM** nativo; **JPEG** y
  otros formatos mediante ImageMagick `magick`/`convert` o `ffmpeg`) en un
  bajorrelieve de bloques (`relief`), una fachada en relieve más profunda
  (`facade`) o un mosaico plano (`mosaic`), con cuantización a la paleta de
  bloques de MineRust, dithering Floyd–Steinberg opcional y pedestal.
- **Plantilla Coliseo Romano**: genera proceduralmente un anfiteatro elíptico
  coherente (fachada de 3 pisos de arcos + ático, pilastras, cornisas,
  ambulatorio, graderío escalonado, pasillos radiales y arena) de ~179×38×135
  bloques, como ejemplo de construcción grande fiable y como base editable.
- **Diseños 3D con IA (`ai_design.py`)**: convierte **texto e imágenes** en
  planos arquitectónicos JSON (con **Ollama local**, endpoint
  **OpenAI-compatible** opcional o planificador heurístico **offline**) y los
  transforma en **construcciones 3D reales** de MineRust (24 tipos: castillo,
  torre, faro, casa, iglesia, palacio, templo, pirámide, molino, puente,
  barco, árbol, estatua, robot, arena, rascacielos, nave espacial, fuente,
  muralla, invernadero, observatorio, fábrica, granero y edificio cívico).
  Genera `.mcworld`, `.mcstruct`, **malla `.obj` + `.mtl` para Blender** y un
  **render 3D isométrico sombreado PNG**; solo imagen sin texto usa el
  relieve fotográfico 3D de MapForge.
- **Colocación en servidor en vivo**: el script puede copiar la estructura a
  `estructuras/` y los comandos `place` (consola) / `/place` (chat admin)
  del servidor MineRust la colocan **en caliente adaptándola al terreno**
  (base a la altura mediana, cimientos hasta el suelo, desmonte/limpieza del
  volumen, réplica de bloques a clientes y guardado MRSV inmediato).
- **Editor de mapas**: crear mapas planos de **192×192×256** (256 capas,
  Y 0..255), colocar estructuras, colocar/rellenar bloques, extraer regiones a
  `.mcstruct` reutilizable y renderizar vistas previas PNG (planta, alzado
  frontal y lateral) o isométricas 3D sombreadas (`render`).
- **Malla 3D y utilidades de imagen**: `obj` exporta cualquier `.mcstruct` o
  `.mcworld` a `.obj` + `.mtl` (caras visibles fusionadas greedy);
  `image-info` devuelve dimensiones y paleta de bloques en JSON;
  `image-resize` normaliza fotos grandes a PNG.
- **Compatibilidad**: lee y migra mapas v25 (64 capas), v26 (128 capas) y
  v27 (256 capas sin trucos) a v28 (256 capas con flag de trucos), conserva
  la cola completa del guardado (jugador, inventario, ajustes, chunks
  dinámicos) al editar y escribe checksum/backups `.bak` como el juego.

## Compilar

```bash
cargo build --release --manifest-path mapforge/Cargo.toml
# binario: mapforge/target/release/mapforge
```

También puede usarse directamente con `cargo run --release --manifest-path mapforge/Cargo.toml -- ...`.

## Uso rápido

```bash
cd mapforge
BIN=target/release/mapforge

# Crear un mapa nuevo con el Coliseo Romano (192×192×256)
$BIN colosseum --out coliseo.mcworld --name "Coliseo Romano"

# Vistas previas para revisar la construcción
$BIN preview coliseo.mcworld coliseo_front.png --view front --scale 3
$BIN preview coliseo.mcworld coliseo_top.png --view top --scale 3

# Convertir un modelo 3D a un mapa nuevo
$BIN model ../modelo.obj --out edificio.mcworld --size 140 --solid --name "Edificio"

# Convertir una fotografía en relieve de bloques
$BIN photo ../foto.jpg --out foto.mcworld --width 120 --max-height 90 --depth 5 --name "Foto Coliseo"

# Colocar una estructura en un mapa existente (esquina mínima x,y,z)
$BIN place mapa.mcworld coliseo.mcstruct 10 5 30

# Editar bloques o una caja (Air vacía)
$BIN set mapa.mcworld 96 80 96 "Stone Brick"
$BIN fill mapa.mcworld 10 70 10 12 72 12 "Lapis Block"

# Exportar una región como estructura reutilizable
$BIN extract mapa.mcworld 6 5 28 184 42 162 coliseo.mcstruct --name "Coliseo"

# Inspeccionar un mapa (semilla, spawn, histograma de bloques)
$BIN info coliseo.mcworld

# Catálogo de bloques aceptados (nombre o ID 0..196)
$BIN list-blocks

# Mapa plano vacío (suelo en y=4, construye desde y=5) y spawn manual
$BIN blank --out mapa.mcworld --name "Mi mapa"
$BIN spawn mapa.mcworld 96.5 5 168.5 0

# Texto/imagen -> diseño 3D real con IA local (o offline): mapa + estructura + OBJ + render
python3 ai_design.py --text "castillo medieval con torres y banderas" \
    --out castillo.mcworld --structure castillo.mcstruct --obj castillo.obj \
    --preview castillo.png --plan castillo.plan.json
```

## Diseño 3D con IA (`ai_design.py`)

`mapforge/ai_design.py` es un script Python 3 **solo con biblioteca estándar**
que orquesta el sistema de IA y MapForge. No requiere instalar paquetes:

```text
texto / imagen(es)
   -> proveedor IA (Ollama local, OpenAI-compatible u offline) -> plan JSON
   -> MapForge design: motor 3D procedural -> volumen de bloques real
   -> .mcworld + .mcstruct + .obj/.mtl (Blender) + render isométrico PNG
   -> (opcional) copia a estructuras/ del servidor + comando place adaptativo
```

### Proveedores de IA

| Proveedor | Cómo se usa | Variables/opciones |
|---|---|---|
| `auto` (defecto) | Usa Ollama si responde con modelos; si no, OpenAI-compatible si está configurado; si no, offline. | `MINERUST_AI_PROVIDER` |
| `ollama` | **Ollama local** (por defecto `http://127.0.0.1:11434`). Elige un modelo con capacidad `vision` si hay imagen y `think:false` si el modelo razona; pide JSON estricto. | `--ollama-url`, `MINERUST_OLLAMA_URL`/`OLLAMA_HOST`, `--model`/`MINERUST_AI_MODEL`, `--timeout` |
| `openai` | Cualquier endpoint **compatible con OpenAI** (`/chat/completions`, texto e imagen `image_url`). Reintenta sin `response_format` si el servidor no lo admite. | `--base-url`/`MINERUST_AI_BASE_URL`/`OPENAI_BASE_URL`, `--api-key`/`MINERUST_AI_API_KEY`/`OPENAI_API_KEY`, `--model`/`MINERUST_AI_MODEL`/`OPENAI_MODEL` |
| `offline` | Planificador heurístico determinista en español/inglés (tipo, dimensiones, materiales/colores, estilo y rasgos). Con imagen+texto mezcla la paleta dominante de la foto; **solo imagen** genera un relieve 3D con `mapforge photo`. | `--provider offline` |

Si el proveedor IA falla (sin red, modelo ausente, JSON inválido), el script
avisa y usa el respaldo offline; con `--strict-ai` falla en su lugar. La
semilla del diseño es determinista a partir del texto/imagen (o `--seed`).
No se guardan claves API en disco; se recomienda usar variables de entorno en
lugar de `--api-key`.

### Ejemplos

```bash
# Compilar MapForge una vez (el script busca target/release o target/debug)
cargo build --release --manifest-path mapforge/Cargo.toml

# Texto -> mapa jugable + estructura reutilizable + malla 3D + render + plan
python3 mapforge/ai_design.py --text "castillo medieval con torres, almenas y banderas rojas" \
    --out castillo.mcworld --structure castillo.mcstruct --obj castillo.obj \
    --preview castillo.png --plan castillo.plan.json --render-width 960 --render-height 720

# Imagen + texto (visión): faro rojo y blanco inspirado en una foto
python3 mapforge/ai_design.py --image foto_faro.jpg --text "faro rojo y blanco en un acantilado" \
    --structure faro.mcstruct --preview faro.png

# Solo imagen: relieve fotográfico 3D de bloques
python3 mapforge/ai_design.py --image dibujo.png --out relieve.mcworld \
    --structure relieve.mcstruct --obj relieve.obj --preview relieve.png

# Forzar planificador offline y elegir modelo de Ollama concreto
python3 mapforge/ai_design.py --provider offline --text "puente de piedra de 80x14x26" \
    --structure puente.mcstruct --preview puente.png
python3 mapforge/ai_design.py --provider ollama --model qwen3.5:9b \
    --text "rascacielos moderno de cristal" --out torre.mcworld --preview torre.png

# Copiar la estructura al servidor en vivo y obtener el comando place adaptativo
python3 mapforge/ai_design.py --text "granero rojo con silo" \
    --structure granero.mcstruct --preview granero.png --server-dir estructuras
# -> estructuras/granero.mcstruct
#    consola: place granero.mcstruct 80 80
#    chat:    /place granero.mcstruct 80 80
```

Salidas y opciones útiles: `--out` (mapa nuevo `.mcworld` o `.mcstruct`),
`--structure` (`.mcstruct`), `--map` (insertar en `.mcworld` existente vía
`design --into`; para un servidor **en marcha** usa `--server-dir` y `place`),
`--obj` (malla `.obj` + `.mtl`), `--preview` (render isométrico PNG), `--plan`
(guarda el plan JSON normalizado), `--size` (ancho/fondo máximo, 112 por
defecto), `--max-height` (104 por defecto, máx. 251), `--image-width/height/style/depth`
para el relieve fotográfico, `--yaw/--pitch/--render-width/--render-height`
para el render, `--server-dir` y `--server-center X,Z` (96,96 por defecto)
para calcular las coordenadas del comando. Si no se pasa ninguna salida se
genera `<nombre>.mcworld` y `<nombre>.png`.

### Plan JSON y motor de diseño 3D

`mapforge/ai_design.py` produce un plan con esta forma (también editable a
mano y consumible con `mapforge design plano.json ...`):

```json
{
  "name": "Castillo medieval",
  "kind": "castle",
  "style": "medieval",
  "width": 64, "depth": 64, "height": 48,
  "seed": 1337,
  "palette": {
    "wall": 109, "wall2": 193, "roof": 186, "accent": 180, "trim": 1,
    "floor": 4, "glass": 10, "light": 104, "wood": 5, "base": 4
  },
  "features": ["torres", "almenas", "banderas", "foso"]
}
```

- **Tipos (`kind`)**: `castle`, `tower`, `lighthouse`, `house`, `church`,
  `palace`, `temple`, `pyramid`, `windmill`, `bridge`, `ship`, `tree`,
  `statue`, `robot`, `arena`, `skyscraper`, `spaceship`, `fountain`, `wall`,
  `greenhouse`, `observatory`, `factory`, `barn`, `civic`. Acepta sinónimos
  en español/inglés (`castillo`, `faro`, `iglesia`, `rascacielos`, `barco`,
  etc.).
- **Paleta**: IDs de bloque MineRust 0..196 o nombres (`Stone Brick`,
  `Bricks`, `Sandstone`, `White Wool`, alias españoles…). Cada tipo tiene una
  paleta por defecto y los estilos (`moderno`, `gótico`, `japonés`, `egipcio`,
  `invernal`, `ruinas`…) la ajustan. El motor construye volumen 3D real:
  muros con grosor, tejados a dos aguas/piramidales/cónicos/cúpulas, torres,
  ventanas, puertas, escaleras, columnas, chimeneas, agua, árboles, etc., con
  desgaste determinista.
- **Rasgos (`features`)**: `torres`, `almenas`, `banderas`, `foso`, `jardin`,
  `arboles`, `luces`, `cupula`, `aguja`, `columnas`, `chimenea`, `balcon`,
  `velas`, `puente`, `agua`, `piscina`, `valla`, `escalonada`, `obelisco`,
  `espada`, `baston`, `corona`, `andamio`, `casa_arbol`, `techo_plano`,
  `heno`; negativos como `sin_bandera`, `sin_cupula`, `sin_chimenea`,
  `sin_arma`.
- `--out mapa.mcworld` crea un mapa plano MCBS v28 y coloca la construcción
  centrada en `y=5` (con spawn exterior). Si el diseño no cabe en
  192×192×256, MapForge devuelve un error claro.
- `--obj` exporta una malla 3D real con materiales por bloque (`Kd`, `d`) y
  caras visibles fusionadas greedy; se abre directamente en Blender u otro
  visor 3D.

## Colocar construcciones en un servidor en vivo

El servidor dedicado (`minerust-servidor`) mantiene el estado en memoria
(ediciones, contenedores, drops, perfiles) y persiste en `MRSV v4`. **No
edites su `.mcworld` por detrás mientras está en marcha**: usa los comandos
`place` (consola del servidor) o `/place` (chat, rol admin o propietario).

1. Copia la estructura `.mcstruct` a la carpeta `estructuras/` del servidor
   (relativa al directorio donde arrancaste el servidor). El script lo hace con
   `--server-dir estructuras` y te imprime las coordenadas listas.
2. Ejecuta en la **consola del servidor**:

   ```text
   place castillo_medieval.mcstruct 80 80
   ```

   o, como admin/propietario, en el **chat**:

   ```text
   /place castillo_medieval.mcstruct 80 80
   ```

   (`x z` son la esquina mínima; también se admite `x y z` para fijar la
   altura). En chat el archivo debe ser un nombre simple `.mcstruct` dentro de
   `estructuras/` (sin rutas).

**Adaptación automática al terreno**: si se omite `y`, el servidor calcula la
altura real del terreno en el footprint usando la semilla y las ediciones ya
existentes, toma la **mediana** y coloca la base en `mediana+1` (nunca bajo el nivel del mar: mínimo sobre la superficie del agua). Rellena
**cimientos** desde la superficie del terreno hasta la base en todas las
columnas (por defecto bloque Stone Brick y profundidad máxima 32) y limpia el
volumen de la estructura (aire donde el diseño tiene aire) para cortar
terreno/construcciones previas. Las ediciones resultantes se guardan de
inmediato en el MRSV, se difunden a los clientes conectados en lotes de 1024
por tick y los clientes nuevos las reciben en su instantánea inicial. Los
contenedores afectados se eliminan correctamente.

Opciones de `place` / `/place` (consola): `--raw` (coloca tal cual, sin
adaptación; con `--air` incluye celdas vacías), `--no-clear` (no limpia el
volumen), `--no-foundation` (sin cimientos), `--foundation-block <bloque|id>`
(por defecto Stone Brick), `--depth N` (0..128, por defecto 32), `--y N`
(altura explícita) y `--clear`/`--foundation` para reactivar. `/place` exige
rol **admin o propietario**; la consola del servidor tiene control total.

## Importar construcciones de Minecraft (`mc_import.py`)

`mapforge/mc_import.py` es un script Python 3 **solo con biblioteca estándar**
(sin `pip`, sin dependencias) que convierte construcciones/modelos de
Minecraft a MineRust pasando por el formato `.mcstruct` de MapForge o
generando/actualizando directamente un `.mcworld`.

Formatos de entrada soportados:

| Formato | Origen habitual | Notas |
|---|---|---|
| `.schematic` | MCEdit / WorldEdit clásico | IDs numéricos + `Data` + `AddBlocks` |
| `.schem` | WorldEdit moderno (Sponge v1, v2 y v3) | Paleta con nombres/estados (incluye propiedades `[half=…]`) |
| `.nbt` | Structure Block / data packs / `/structure` | Estructura vanilla con `size`, `palette`, `blocks` |
| `.litematic` | Litematica | Regiones, paleta y `BlockStates` empaquetados (incluye cruce de longs) |
| `.mcstructure` | Bedrock Edition (Structure Block) | NBT little-endian, `block_indices` en orden ZYX y paleta `default` |

Ejemplos:

```bash
# Guardar como estructura reutilizable
python3 mapforge/mc_import.py castillo.schem --out castillo.mcstruct

# Crear un mapa plano nuevo 192×192×256 con la construcción centrada y el spawn fuera
python3 mapforge/mc_import.py castillo.schem --out castillo.mcworld --name "Castillo"

# Insertar en un mapa existente en una esquina mínima concreta (sin borrar aire)
python3 mapforge/mc_import.py torre.schematic --map mundo.mcworld --at 20,5,30

# Guardar además .mcstruct, girar/espejar y recortar aire sobrante
python3 mapforge/mc_import.py casa.litematic --out casa.mcworld --structure casa.mcstruct \
    --rotate 90 --mirror x --trim --name "Casa girada"

# Importar una estructura de Bedrock Edition
python3 mapforge/mc_import.py casa.mcstructure --out casa.mcstruct --trim
```

Opciones útiles:

- `--out archivo.mcstruct` guarda la estructura; `--out archivo.mcworld` crea
  el mapa con `mapforge blank`, coloca la construcción con `place`, fija un
  spawn exterior con `spawn` y conserva el formato MCBS v28.
- `--map mapa.mcworld` inserta la construcción en un mapa existente (con
  `--at x,y,z` o centrada por defecto). MapForge omite las celdas AIR para no
  destruir el terreno existente.
- `--rotate 0|90|180|270` y `--mirror x|z` transforman la construcción;
  `--trim` recorta el aire sobrante.
- `--structure archivo.mcstruct` guarda además una copia reutilizable.
- `--strict` aborta si aparece un bloque sin equivalencia; sin `--strict` se
  usa `--fallback` (por defecto `stone`) y se muestra un informe con los
  bloques exactos, aproximados y desconocidos.
- Si la construcción no cabe en 192×192×256, el script da un error claro y
  propone guardarla solo como `.mcstruct` o recortar la región.

Mapeo de bloques: se traduce la paleta de Minecraft (desde 1.0 hasta bloques
modernos 1.13–1.21+, incluidas propiedades 1.12 como `wool[color=…]`,
`stone[variant=…]` o `stone_slab[variant=…]`) a los bloques reales de MineRust
1.0. Los bloques que no existen se sustituyen por el más parecido: familias
modernas de piedra (deepslate, tuff, blackstone, calcite), cobre y sus
oxidaciones, maderas de mangrove/cherry/bamboo/crimson/warped/pale oak,
sculk, amatista, corales, bloques coloreados (hormigón, terracota, lana,
moqueta, cristal tintado, shulker, camas, pancartas), escaleras/losas/muros
derivados de cualquier material, etc. El ID legacy 0..255 de `.schematic`
está corregido y cubre también 1.8–1.12 (purpur, end stone bricks, magma,
nether wart block, shulkers, glazed terracotta, hormigón…). Los bloques
realmente desconocidos usan `--fallback` (por defecto piedra) y se listan en
el informe; `--strict` aborta en ese caso. Las estadísticas cuentan bloques
reales del volumen (no entradas de paleta) y los archivos corruptos/truncados
dan un error claro sin traza interna. También se soportan Sponge v3 envuelto en
`Schematic`, estructuras vanilla con `palettes` múltiples (como naufragios),
cadenas NBT Modified UTF-8 (emojis) y `.mcstructure` de Bedrock v1/v2. Se conservan las mitades
inferior/superior y apertura de puertas y el tipo double de las losas; la
orientación de escaleras y estados complejos no se exportan como variantes de
bloque (MapForge guarda bloques, no estados).

Para exportar desde Minecraft: con WorldEdit selecciona la región (`//pos1`,
`//pos2`), cópiala y guárdala con `//schem save nombre` (genera `.schem` o
`.schematic`); con Litematica guarda un `.litematic`; con un Structure Block
guarda un `.nbt` en `saves/<mundo>/generated/<namespace>/structures/`; en
Bedrock Edition usa la Structure Block para guardar un `.mcstructure`.
**No se leen directamente mundos completos `.mca`/`.mcworld`**: exporta la
zona como esquema o estructura con WorldEdit, Litematica o Structure Block y
luego impórtala.

El script busca automáticamente el binario MapForge en
`mapforge/target/release/mapforge`, `mapforge/target/debug/mapforge`, o en
`PATH`; también puedes indicar `MAPFORGE_BIN=/ruta/mapforge`. Para generar
solo `.mcstruct` no necesita el binario compilado.

## Opciones principales

### `model <archivo.obj|.stl>`

| Opción | Descripción |
|---|---|
| `--out <mapa.mcworld>` | Crea un mapa plano nuevo y coloca la construcción centrada. |
| `--into <mapa.mcworld>` | Coloca la construcción en un mapa existente (por defecto sobre el centro; `--at x,y,z` para la esquina mínima). |
| `--structure <s.mcstruct>` | Guarda además la construcción como estructura reutilizable. |
| `--size N` | Tamaño horizontal máximo en bloques (por defecto 120, rango 8..190). |
| `--max-height H` | Altura máxima en bloques (por defecto 116, máx. 251). |
| `--up y\|z` | Eje vertical del modelo (Y por defecto; Z para modelos CAD/impresión 3D). |
| `--material <bloque>` | Fuerza un bloque para todo el modelo (ignora materiales/colores). |
| `--solid` | Rellena cavidades interiores del modelo (si la malla es cerrada). |
| `--fill-block <bloque>` | Bloque de relleno interior (por defecto Stone). |
| `--no-clean` | No elimina fragmentos sueltos menores de 4 bloques. |
| `--name`, `--seed`, `--at x,y,z` | Nombre del mundo, semilla y posición de la esquina mínima. |

Materiales OBJ: se leen `usemtl`, `mtllib` y `Kd` del `.mtl`; los nombres se
asocian a bloques (mármol/travertino/arenisca → Sandstone, ladrillo/teja →
Bricks, madera → Oak Planks, metal → lana gris, etc.) y si no hay pista se usa
el color más cercano de la paleta (o `--material`).

### `photo <imagen>`

| Opción | Descripción |
|---|---|
| `--width N` | Anchura en bloques (por defecto 120, máx. 184). |
| `--max-height H` | Altura máxima en bloques (por defecto 96, máx. 251; con zócalo, 251 en total). |
| `--style relief\|facade\|mosaic` | Bajorrelieve (defecto), relieve profundo o mosaico plano. |
| `--depth N` | Capas extra de profundidad del relieve (por defecto 5, 0..20). |
| `--no-dither` | Desactiva el dithering Floyd–Steinberg. |
| `--no-plinth` | No añade el pedestal de Stone Brick. |

### `design <plan.json>`

Genera una construcción 3D a partir de un plan JSON (formato descrito arriba):

| Opción | Descripción |
|---|---|
| `--out <mapa.mcworld>` | Crea un mapa plano nuevo 192×192×256 y coloca el diseño (por defecto centrado, `y=5`). |
| `--into <mapa.mcworld>` | Coloca el diseño en un mapa existente. |
| `--structure <s.mcstruct>` | Guarda la estructura reutilizable. |
| `--obj <modelo.obj>` | Exporta malla 3D OBJ + MTL (Blender/visores). |
| `--preview <vista.png>` | Render 3D isométrico sombreado (z-buffer, iluminación y oclusión ambiental). |
| `--preview-width/height` | Tamaño del render (960×720 por defecto, 64..4096). |
| `--yaw`, `--pitch` | Orientación de cámara en grados (35°, 27° por defecto). |
| `--name`, `--seed`, `--at x,y,z` | Sobrescriben nombre, semilla y esquina mínima. |

### `render`, `obj`, `image-info`, `image-resize`

| Comando | Descripción |
|---|---|
| `render <mapa.mcworld\|s.mcstruct> <salida.png> [--view iso\|top\|front\|side] [--width 960 --height 720 --yaw 35 --pitch 27]` | Render 3D isométrico sombreado de mapas o estructuras; `top/front/side` mantienen las vistas ortográficas de mapa (`--scale 3`). |
| `obj <mapa.mcworld\|s.mcstruct> <salida.obj> [--name N]` | Exporta malla `.obj` + `.mtl` con materiales por bloque y caras fusionadas greedy. |
| `image-info <imagen>` | Salida JSON con dimensiones, luminosidad media y paleta de bloques dominante (lo usa el planificador offline). |
| `image-resize <imagen> <salida.png> [--max 1024]` | Decodifica PNG/BMP/PPM (u otros con `magick`/`convert`/`ffmpeg`) y reescala a PNG para visión IA. |

### `colosseum`

`--width` (diámetro X, por defecto 170, 80..178), `--bays` (vanos por piso,
por defecto 60, 24..96). Se genera con suelo en `y=4`, construcción desde
`y=5` hasta `y≈42`, y spawn al sur mirando a la fachada.

## Notas de formato y fiabilidad

- Los mapas nuevos son **MCBS v28**: 192×192×256 (12×12 chunks de 16×16×256)
  con el byte de trucos del modo 1 jugador (0 = desactivados por defecto; se
  activan en MineRust desde la pausa o al crear mundo). El suelo plano ocupa
  `y=0..4` (bedrock, piedra, tierra, hierba); las construcciones se colocan
  desde `y=5` con hasta 251 capas de altura (Y hasta 255).
- Al cargar un mapa **v27** (256 capas sin trucos), **v26** (128 capas) o
  **v25** (64 capas) se inserta el byte de trucos desactivado y se expanden
  sus chunks (también los dinámicos) añadiendo capas de aire arriba hasta
  256, conservando todas las ediciones y la cola original.
- `--into`, `place`, `set`, `fill` y `extract` conservan el resto del guardado
  (posición del jugador, inventario, logros, clima, chunks dinámicos...) y
  escriben de forma atómica con copia `.bak`.
- Si la construcción no cabe en 192×192×256, MapForge devuelve un error claro
  con las dimensiones en lugar de recortarla en silencio.
- Para fotos JPEG: el decodificador nativo cubre PNG/BMP/PPM; si el sistema
  tiene ImageMagick (`magick`/`convert`) o `ffmpeg`, MapForge convierte
  automáticamente el JPEG a PPM interno. Sin esas herramientas, convierte la
  foto a PNG (por ejemplo con cualquier visor/editor) y vuelve a ejecutar.

## Pruebas

```bash
cargo test --manifest-path mapforge/Cargo.toml   # 21 tests (incluye diseño 3D, JSON y render)
python3 mapforge/test_mc_import.py               # 15 tests del importador Minecraft
python3 mapforge/test_ai_design.py               # 13 tests de IA, mocks HTTP y salidas MapForge
```

Los tests de `test_ai_design.py` usan servidores HTTP simulados locales para
Ollama y OpenAI-compatible (no gastan red ni claves reales) y pruebas de
integración que se omiten automáticamente si el binario MapForge no está
compilado.
