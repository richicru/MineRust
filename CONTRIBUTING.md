# Contribuir a MineRust

Gracias por querer mejorar MineRust. Este documento explica cómo preparar el
entorno, qué pruebas ejecutar y qué esperar de un pull request.

## Código de conducta

Sé respetuoso y constructivo. Se valoran los reportes claros, los cambios
pequeños y bien enfocados, y los tests que demuestren las correcciones.

## ¿Cómo contribuir?

1. **Reporta un problema** abriendo un *issue* con:
   - sistema operativo y versión, GPU y driver/versión de OpenGL;
   - qué esperabas que ocurriera y qué ocurrió (con captura o vídeo si aplica);
   - pasos para reproducirlo, semilla si es un problema de mundo y las líneas
     `[gpu]`/de consola relevantes;
   - si es posible, la salida de `F3` (FPS, renderizador, posición, chunks).
2. **Propón una idea** en un *issue* antes de hacer un cambio grande.
3. **Envía un pull request** desde tu fork a la rama `main`:
   - crea una rama descriptiva (`fix/puerta-abierta`, `feat/nueva-receta`…);
   - mantén el cambio centrado y añade tests cuando corresponda;
   - describe qué problema resuelve y cómo lo has probado.

## Entorno de desarrollo

Requisitos: Rust estable con Cargo (probado con 1.100.1) y, en Linux, las
bibliotecas X11/XWayland y OpenGL/GLES habituales.

```bash
git clone https://github.com/richicru/MineRust.git
cd MineRust
cargo build
cargo run --release
```

En Windows/macOS usa `cargo run --release`; `jugar.sh` es solo para Linux.
Las partidas (`mundo.mcworld*` y `mundos/*.mcworld`), logs, capturas y
compilaciones no se suben: están protegidos por `.gitignore`.

## Pruebas

Antes de abrir un pull request:

```bash
cargo test                 # tests unitarios (incluye lib net + bin)
cargo test --manifest-path mapforge/Cargo.toml   # MapForge (21/21)
python3 mapforge/test_mc_import.py               # importador Minecraft (15/15)
python3 mapforge/test_ai_design.py               # IA diseño 3D y salidas MapForge (13/13)
cargo build --release      # compila juego y servidor dedicado
./jugar.sh --server --help # servidor headless (minerust-servidor)
```

Para cambios de renderizado, HUD o física conviene además ejecutar el selftest
visual (necesita `Xvfb`, `xdotool`, `python3` y Pillow):

```bash
cargo build
python3 selftest_bugs.py   # 24/24 en el último cierre
```

`ai_probe.py` es una sonda de integración más amplia (869 comprobaciones) que
usa el modo `MC_AI=1` y entrada real con `xdotool`. Requiere `target/debug/minecraft-basico`,
`Xvfb` y una copia de `mundo.mcworld` junto al script; ejecútala en una **copia
aislada** del repositorio para no ensuciar tu partida local. Los scripts pueden
crear capturas `probe_*.png` o `st_*.png`; no las añadas al commit.

Si tu cambio afecta a un comportamiento cubierto por estos scripts, actualiza
las expectativas del script correspondiente en el mismo commit y explica por qué.

## Estilo y arquitectura

- Edición 2021, Rust estable; mantén el código existente en español (comentarios
  y mensajes visibles) y los nombres de API en inglés cuando ya lo estén.
- La lógica pura debe vivir en módulos testeables sin OpenGL (`world.rs`,
  `meshing.rs`, `mobs.rs`, `redstone.rs`, `save.rs`, etc.). El render y la
  entrada del usuario están en `main.rs`.
- Respeta las reglas de compatibilidad del formato de guardado (`save.rs`):
  los cambios de formato deben ser retrocompatibles y estar cubiertos por tests.
- En `meshing.rs` las geometrías especiales (antorcha, puerta, escaleras,
  trampillas…) emiten quads con `push_box`/`push_box_subuv`/`push_tq`; usa la luz
  de celda y evita caras completas donde corresponda una forma fina.
- El renderizador GPU vivo está en `world_gpu.rs`; si cambias el pipeline,
  comprueba también el camino de respaldo (`MC_NO_GPU_WORLD=1`) y que la imagen
  sea idéntica en ambos.
- Evita introducir dependencias externas pesadas sin discutirlo antes en un issue.

## Pull requests

- Un PR por tema, con título claro y descripción del problema/solución.
- Incluye pruebas nuevas o actualizadas para lógica nueva o corregida.
- No incluyas `target/`, partidas guardadas, capturas personales, logs ni
  artefactos de `_revision/` (el `.gitignore` ya los excluye por defecto).
- Al enviar tu contribución aceptas que se publique bajo la licencia MIT del
  proyecto.
