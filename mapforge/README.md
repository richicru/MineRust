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
```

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
```
