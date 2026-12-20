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
- **Editor de mapas**: crear mapas planos de **192×192×128** (altura clásica
  128), colocar estructuras, colocar/rellenar bloques, extraer regiones a
  `.mcstruct` reutilizable y renderizar vistas previas PNG (planta, alzado
  frontal y lateral) para comprobar el resultado.
- **Compatibilidad**: lee y migra mapas v25 (64 capas) a v26 (128 capas),
  conserva la cola completa del guardado (jugador, inventario, ajustes,
  chunks dinámicos) al editar y escribe checksum/backups `.bak` como el juego.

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

# Crear un mapa nuevo con el Coliseo Romano (192×192×128)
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
```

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

Ejemplos:

```bash
# Guardar como estructura reutilizable
python3 mapforge/mc_import.py castillo.schem --out castillo.mcstruct

# Crear un mapa plano nuevo 192×192×128 con la construcción centrada y el spawn fuera
python3 mapforge/mc_import.py castillo.schem --out castillo.mcworld --name "Castillo"

# Insertar en un mapa existente en una esquina mínima concreta (sin borrar aire)
python3 mapforge/mc_import.py torre.schematic --map mundo.mcworld --at 20,5,30

# Guardar además .mcstruct, girar/espejar y recortar aire sobrante
python3 mapforge/mc_import.py casa.litematic --out casa.mcworld --structure casa.mcstruct \
    --rotate 90 --mirror x --trim --name "Casa girada"
```

Opciones útiles:

- `--out archivo.mcstruct` guarda la estructura; `--out archivo.mcworld` crea
  el mapa con `mapforge blank`, coloca la construcción con `place`, fija un
  spawn exterior con `spawn` y conserva el formato MCBS v26.
- `--map mapa.mcworld` inserta la construcción en un mapa existente (con
  `--at x,y,z` o centrada por defecto). MapForge omite las celdas AIR para no
  destruir el terreno existente.
- `--rotate 0|90|180|270` y `--mirror x|z` transforman la construcción;
  `--trim` recorta el aire sobrante.
- `--structure archivo.mcstruct` guarda además una copia reutilizable.
- `--strict` aborta si aparece un bloque sin equivalencia; sin `--strict` se
  usa `--fallback` (por defecto `stone`) y se muestra un informe con los
  bloques exactos, aproximados y desconocidos.
- Si la construcción no cabe en 192×192×128, el script da un error claro y
  propone guardarla solo como `.mcstruct` o recortar la región.

Mapeo de bloques: se traduce la paleta de Minecraft a los bloques reales de
MineRust 1.0 (piedra, ladrillos de piedra con musgo/agrietados, arenisca,
ladrillos, arcilla, maderas, cristal, lanas de colores, puertas, escaleras,
losas, raíles, redstone, bloques del Nether/End, etc.). Los bloques que no
existen en MineRust se aproximan al bloque más parecido (por ejemplo granito →
piedra, hormigón de color → lana del color, cuarzo → arenisca, piedra del
End/obsidiana según el caso). Se conservan las mitades inferior/superior de
puertas y el estado abierto/cerrado; la orientación de escaleras/losas y
estados complejos no se exportan como variantes de bloque (MapForge guarda
bloques, no estados).

Para exportar desde Minecraft: con WorldEdit selecciona la región (`//pos1`,
`//pos2`), cópiala y guárdala con `//schem save nombre` (genera `.schem` o
`.schematic`); con Litematica guarda un `.litematic`; o con un Structure Block
guarda un `.nbt` en `saves/<mundo>/generated/<namespace>/structures/`.
**No se leen directamente mundos completos `.mca` ni `.mcstructure` de
Bedrock** (little-endian): exporta la zona como esquema con WorldEdit o
Litematica y luego impórtala.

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
| `--max-height H` | Altura máxima en bloques (por defecto 116, máx. 120). |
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
| `--max-height H` | Altura máxima en bloques (por defecto 96, máx. 117). |
| `--style relief\|facade\|mosaic` | Bajorrelieve (defecto), relieve profundo o mosaico plano. |
| `--depth N` | Capas extra de profundidad del relieve (por defecto 5, 0..20). |
| `--no-dither` | Desactiva el dithering Floyd–Steinberg. |
| `--no-plinth` | No añade el pedestal de Stone Brick. |

### `colosseum`

`--width` (diámetro X, por defecto 170, 80..178), `--bays` (vanos por piso,
por defecto 60, 24..96). Se genera con suelo en `y=4`, construcción desde
`y=5` hasta `y≈42`, y spawn al sur mirando a la fachada.

## Notas de formato y fiabilidad

- Los mapas nuevos son **MCBS v26**: 192×192×128 (12×12 chunks de 16×16×128).
  El suelo plano ocupa `y=0..4` (bedrock, piedra, tierra, hierba); las
  construcciones se colocan desde `y=5` con hasta 120 capas de altura.
- Al cargar un mapa **v25** (64 capas) se expanden sus chunks añadiendo 64
  capas de aire arriba, conservando todas las ediciones y la cola original.
- `--into`, `place`, `set`, `fill` y `extract` conservan el resto del guardado
  (posición del jugador, inventario, logros, clima, chunks dinámicos...) y
  escriben de forma atómica con copia `.bak`.
- Si la construcción no cabe en 192×192×128, MapForge devuelve un error claro
  con las dimensiones en lugar de recortarla en silencio.
- Para fotos JPEG: el decodificador nativo cubre PNG/BMP/PPM; si el sistema
  tiene ImageMagick (`magick`/`convert`) o `ffmpeg`, MapForge convierte
  automáticamente el JPEG a PPM interno. Sin esas herramientas, convierte la
  foto a PNG (por ejemplo con cualquier visor/editor) y vuelve a ejecutar.

## Pruebas

```bash
cargo test --manifest-path mapforge/Cargo.toml
python3 mapforge/test_mc_import.py
```
