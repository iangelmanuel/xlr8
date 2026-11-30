# SPEC 02 — Motor de render GPU de alto rendimiento

> **Estado:** Implementado
> **Depende de:** SPEC 01
> **Fecha:** 2026-11-30
> **Objetivo:** Dibujar la grid de la terminal con un renderer de celdas propio (atlas de glifos + quads instanciados), con color y atributos completos y repintando solo las líneas que cambian.

## Por qué existe esta spec

El MVP crea un `glyphon::Buffer` por fila y lo re-modela en cada frame, con solo 16 colores de primer plano.
Eso no escala a salidas grandes ni a la UI rica de las specs siguientes, que dibujarán sobre este motor.
La velocidad es la prioridad número uno de xlr8: esta spec fija también cómo se mide (`--bench`, `docs/PERFORMANCE.md`) para que ninguna spec posterior la empeore sin que se note.

## Alcance

**Dentro:**

- Renderer de celdas propio en `src/renderer/`, sin `glyphon`. La dependencia `glyphon` se elimina; se usa `cosmic-text` directamente.
- Fuentes con `cosmic-text` (fontdb + fallback) y rasterizado con `swash` (vía `cosmic_text::SwashCache`).
- Fuente primaria por SO, 15 px lógicos: Windows `Cascadia Mono` → `Consolas`; macOS `Menlo`; Linux familia `monospace` (fontconfig). Si ninguna existe, la monoespaciada por defecto de fontdb.
- Bold, italic y bold-italic con la cara real si existe; si no, embolden y skew sintéticos de swash.
- Fallback por carácter (CJK, símbolos, Nerd Font si está instalada) con el fallback de `cosmic-text`. Emoji monocromo: el glifo se usa como máscara teñida con el color de primer plano.
- Atlas de glifos en GPU: textura `R8Unorm`, empaquetado con `etagere`, clave glifo + fuente + estilo + tamaño. Empieza en 1024², dobla al llenarse hasta `min(8192, max_texture_dimension_2d)`; en el límite se vacía y se marca daño completo.
- Posicionado en grid monoespaciada exacta: la columna de cada glifo es `col * cell.width`. El shaping solo elige fuente y glifo, nunca la columna.
- Métricas de celda enteras: `width = round(avance de '0')`, `height = round(tamaño_px * 1.2)`, baseline centrada.
- Tres pasadas instanciadas sobre buffers de slots fijos (uno por celda): fondos, glifos y decoraciones.
- Color completo en primer plano y fondo: 16 ANSI (paleta GitHub Dark actual), 256 indexados (cubo 6×6×6 + 24 grises) y truecolor. Paleta fija en código.
- Atributos: bold, italic, bold-italic, dim, underline (simple, doble, curly, dotted, dashed) con color propio (SGR 58), strikethrough, inverse y hidden.
- Caracteres anchos (`WIDE_CHAR`) ocupan 2 celdas; las celdas `WIDE_CHAR_SPACER` no dibujan glifo. Los combinantes (`zerowidth`) se rasterizan junto con el carácter base.
- Daño por línea con `Term::damage()` / `Term::reset_damage()` de `alacritty_terminal`: solo se reconstruyen y suben las instancias de las líneas dañadas.
- Sin daño no hay redraw: `UserEvent::PtyOutput` solo llama `request_redraw()` si `Term` reporta daño.
- Ritmo de frames: como máximo un frame por intervalo de refresco del monitor (`refresh_rate_millihertz`, 60 Hz si no se conoce), con `ControlFlow::WaitUntil`.
- Cursor según DECSCUSR: bloque, beam y underline. Bloque hueco cuando la ventana pierde el foco. Oculto si `SHOW_CURSOR` está desactivado o la forma es `Hidden`.
- Parpadeo: constante `CURSOR_BLINK = false`. Solo parpadea si la app pide un estilo parpadeante por DECSCUSR: cada 530 ms con `ControlFlow::WaitUntil`, y vuelve a fijo tras 5 s sin input ni output. Sin parpadeo activo no hay wakeups.
- `WindowEvent::ScaleFactorChanged`: recalcula tamaño de fuente y métricas, vacía el atlas, redimensiona `Term` y PTY y marca daño completo.
- Padding interno por constante `PADDING = 4.0` px lógicos en los cuatro lados. `TermSize::from_pixels` lo descuenta.
- Present mode: `Mailbox` si el adapter lo soporta, si no `Fifo`. `desired_maximum_frame_latency = 1`. La variable `XLR8_PRESENT_MODE` (`mailbox`, `fifo`, `immediate`) fuerza un modo; si no está soportado se registra un `warn` y se usa la elección por defecto.
- Superficie en formato no-sRGB (`Bgra8Unorm`/`Rgba8Unorm` si existe): el blending del texto ocurre en espacio gamma, como los rasterizadores nativos.
- Modo `xlr8 --bench`: genera (o reutiliza) un archivo determinista de 100 MB en el directorio temporal, lo vuelca por el PTY, mide throughput y frame times, escribe `xlr8-bench-<unix_secs>.json` en el directorio actual, lo registra con `log::info` y sale.
- `docs/PERFORMANCE.md` con metodología, resultados y comparación con Alacritty y Windows Terminal en Windows.
- CI: `macos-latest` se añade a la matriz.

**Fuera de alcance (para specs futuras):**

- Scrollback y selección (SPEC 03).
- Configuración, fuentes y paleta configurables, temas, y overrides de paleta por OSC 4/10/11 (SPEC 04).
- Box drawing y bloques (U+2500–259F, Powerline) dibujados con primitivas propias: se usan los glifos de la fuente (a `docs/ROADMAP.md`).
- Ligaduras y emoji a color.
- Texto de UI (barras, pestañas): lo decide SPEC 06.
- Medición de tiempo de GPU con timestamp queries.
- Present parcial o scissor sobre el frame anterior.
- Bold como color brillante (bold-as-bright).

## Modelo de datos

Módulos nuevos (el actual `src/renderer.rs` pasa a `src/renderer/mod.rs`):

```rust
// src/renderer/mod.rs
pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    fonts: FontSet,
    atlas: GlyphAtlas,
    grid: GridInstances,
    cursor: CursorState,
    pipelines: Pipelines,        // bg, glyph, deco (+ bind groups, uniforms)
    cell: CellMetrics,
    scale: f32,
    full_damage: bool,           // resize, DPI, atlas reset
    stats: Option<FrameStats>,   // Some solo en --bench
}

pub struct CellMetrics {         // píxeles físicos, valores enteros
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
    pub underline_pos: f32,
    pub underline_thickness: f32,
    pub strikeout_pos: f32,
}

// src/renderer/fonts.rs
pub struct FontSet {
    system: cosmic_text::FontSystem,
    swash: cosmic_text::SwashCache,
    family: String,              // familia primaria resuelta
    size_px: f32,                // FONT_SIZE * scale
    lookup: HashMap<ClusterKey, Option<GlyphKey>>, // caché de fallback
}

#[derive(Hash, Eq, PartialEq, Clone, Copy)]
pub enum FontStyle { Regular, Bold, Italic, BoldItalic }

#[derive(Hash, Eq, PartialEq, Clone)]
pub struct ClusterKey { text: Box<str> /* base + zerowidth */, style: FontStyle }

#[derive(Hash, Eq, PartialEq, Clone, Copy)]
pub struct GlyphKey {
    font_id: cosmic_text::fontdb::ID,
    glyph_id: u16,
    style: FontStyle,
    synthetic: bool,             // embolden/skew aplicado
    size_bits: u32,              // size_px.to_bits()
}

// src/renderer/atlas.rs
pub struct GlyphAtlas {
    texture: wgpu::Texture,      // R8Unorm
    size: u32,                   // 1024 → 2048 → … → max
    max_size: u32,
    packer: etagere::AtlasAllocator,
    entries: HashMap<GlyphKey, AtlasEntry>,
}

#[derive(Clone, Copy)]
pub struct AtlasEntry { uv: [u16; 2], size: [u16; 2], offset: [i16; 2] } // px

// src/renderer/grid.rs — slots fijos: índice = row * cols + col
#[repr(C)] #[derive(Pod, Zeroable, Clone, Copy)]
pub struct BgInstance { cell: [u16; 2], span: u16, _pad: u16, color: [u8; 4] }

#[repr(C)] #[derive(Pod, Zeroable, Clone, Copy)]
pub struct GlyphInstance { pos: [f32; 2], uv: [u16; 2], size: [u16; 2], color: [u8; 4] }

#[repr(C)] #[derive(Pod, Zeroable, Clone, Copy)]
pub struct DecoInstance { rect: [f32; 4], color: [u8; 4], kind: u32 }

#[repr(u32)]
pub enum DecoKind { Solid = 0, Double = 1, Curly = 2, Dotted = 3, Dashed = 4 }

pub struct GridInstances {
    cols: usize,
    rows: usize,
    bg: Vec<BgInstance>,         // rows * cols
    glyphs: Vec<GlyphInstance>,  // rows * cols
    deco: Vec<DecoInstance>,     // rows * cols * 2 (underline + strikethrough)
    bg_buf: wgpu::Buffer,
    glyph_buf: wgpu::Buffer,
    deco_buf: wgpu::Buffer,
    last_rebuilt_lines: usize,   // para el log debug y los tests
    last_uploaded_bytes: usize,
}

pub trait GlyphSource {          // FontSet + GlyphAtlas; fake en tests
    fn glyph(&mut self, cluster: &str, style: FontStyle) -> Option<AtlasEntry>;
}

// src/renderer/palette.rs
pub fn resolve_fg(cell: &Cell, colors: &Colors) -> [u8; 4]; // aplica dim, inverse, hidden
pub fn resolve_bg(cell: &Cell, colors: &Colors) -> [u8; 4];
pub fn indexed(i: u8) -> [u8; 3];                           // 0..=255

// src/renderer/cursor.rs
pub struct CursorState {
    point: Option<(usize, usize)>, // col, row en el viewport
    shape: CursorShape,            // Block | Beam | Underline | HollowBlock | Hidden
    focused: bool,
    blinking: bool,
    visible_phase: bool,
    last_activity: Instant,
}

// src/bench.rs
pub struct FrameStats { samples: Vec<Duration> }  // update + render por frame
#[derive(Serialize)]
pub struct BenchReport {
    version: String, os: String, adapter: String, backend: String,
    present_mode: String, grid: [usize; 2], bytes: u64, seconds: f64,
    mb_per_s: f64, frames: usize, frame_mean_ms: f64, frame_p99_ms: f64, frame_max_ms: f64,
}

// src/event.rs
enum UserEvent { PtyOutput, PtyExited, BenchDone }
```

Convenciones:

- Instancias con slot vacío tienen `size`/`span`/`rect` a cero y el vertex shader las descarta. Se dibujan siempre `rows * cols` instancias por pasada.
- Reconstruir la línea `r` sobrescribe solo los slots `r * cols .. (r + 1) * cols` y los sube con `queue.write_buffer` en ese rango.
- Colores en instancias: sRGB `u8`, sin conversión (superficie no-sRGB).
- La celda bajo un cursor bloque se dibuja con fondo = color del cursor y glifo = color de fondo. El cursor no daña líneas: vive fuera de `GridInstances`.
- Frame time = tiempo de reconstrucción de instancias + desde `RedrawRequested` hasta que `present()` retorna.
- El archivo de bench (`<temp>/xlr8-bench-100mb.txt`) se genera con un LCG de semilla fija: texto ASCII, SGR 16/256/truecolor, atributos y CJK. Termina con `ESC ] 2 ; xlr8-bench-done BEL`, que `EventProxy` detecta como `Event::Title` y convierte en `UserEvent::BenchDone`.
- Comando del bench: Windows `cmd.exe /c type <archivo>`; Unix `/bin/sh -c "cat <archivo>"`.

## Plan de implementación

1. CI: añadir `macos-latest` a la matriz de `.github/workflows/ci.yml`. Prueba: el CI pasa en los tres SO con el código de v0.2.0.
2. Mover `src/renderer.rs` a `src/renderer/mod.rs` sin cambios. Añadir dependencias `cosmic-text = "0.14"`, `etagere = "0.2"`, `bytemuck` (feature `derive`), `serde` (feature `derive`), `serde_json`.
3. Crear `src/renderer/palette.rs` (16 + 256 + truecolor, dim, inverse, hidden) y usarlo para el color de primer plano del camino glyphon actual. Tests: `indexed(16)`, `indexed(231)`, `indexed(232)`, `indexed(255)`, truecolor directo, dim, inverse. Prueba manual: un script de 256 colores se ve correcto.
4. Selección de present mode (`Mailbox` → `Fifo`, `XLR8_PRESENT_MODE`), `desired_maximum_frame_latency = 1` y formato de superficie no-sRGB. Función pura `choose_present_mode(caps, override)` con tests.
5. Ritmo de frames en `App`: un redraw como máximo por intervalo de refresco, con `ControlFlow::WaitUntil`. Prueba manual: teclear sigue respondiendo igual.
6. Crear `src/renderer/fonts.rs` con `FontSet`: familia primaria por SO, `CellMetrics` enteras con baseline y métricas de subrayado. Sustituye a `measure_cell_width`. glyphon sigue dibujando.
7. Añadir `PADDING` y descontarlo en `TermSize::from_pixels`; el texto se dibuja desplazado por el padding. Test de `TermSize` con padding.
8. Crear `src/renderer/atlas.rs` (`GlyphAtlas` R8 + etagere, tamaño fijo 1024²) y `fonts.rs::glyph()` con caché de fallback. Sin cablear al frame todavía, salvo un test de `ClusterKey`/`GlyphKey`.
9. Crear `src/renderer/grid.rs` con `GridInstances` (slots fijos, reconstrucción completa por frame) y `shaders/glyph.wgsl`. La pasada de glifos sustituye a glyphon para la grid. Prueba manual: el prompt se ve nítido y alineado.
10. Eliminar `glyphon` de `Cargo.toml` y del código.
11. Añadir `shaders/bg.wgsl` y la pasada de fondos: color de fondo por celda, inverse, y cursor bloque como fondo + glifo invertido. Se elimina `RectPipeline`. Prueba manual: `Write-Host x -BackgroundColor Blue` muestra fondo azul.
12. Atributos de fuente: bold, italic y bold-italic con cara real o sintética; dim y hidden. Prueba manual: `printf '\e[1mB\e[3mI\e[2mD\e[8mH\e[0m'`.
13. Añadir `shaders/deco.wgsl` y la pasada de decoraciones: underline simple, doble, curly, dotted y dashed con color SGR 58, y strikethrough.
14. Caracteres anchos (2 celdas, spacer sin glifo), combinantes y emoji monocromo. Tests con `GlyphSource` fake: un carácter CJK ocupa los slots de dos celdas y el spacer queda vacío.
15. Daño por línea: reconstruir solo las líneas de `term.damage()`, `reset_damage()` tras reconstruir, `full_damage` interno y subida parcial por rango. `PtyOutput` solo pide redraw si hay daño. Contadores `last_rebuilt_lines`/`last_uploaded_bytes` en `log::debug`. Test: tras escribir un carácter en un `Term` sin daño previo, se reconstruye exactamente 1 línea.
16. Crear `src/renderer/cursor.rs`: formas DECSCUSR (bloque, beam, underline), bloque hueco sin foco (`WindowEvent::Focused`), oculto por `SHOW_CURSOR` o `Hidden`. Beam, underline y hueco se dibujan como `DecoInstance` aparte.
17. Parpadeo: solo si DECSCUSR lo pide, 530 ms, para tras 5 s sin actividad. Lógica de temporizador como función pura con tests.
18. `ScaleFactorChanged`: nuevo `size_px`, métricas, atlas vacío, `full_damage`, resize de `Term` y PTY. Prueba manual: mover la ventana entre monitores de 100 % y 150 %.
19. Crecimiento del atlas (copia `copy_texture_to_texture` al doble, `etagere::AtlasAllocator::grow`) y vaciado al llegar al máximo. Test del cálculo de tamaño siguiente.
20. `TermSession::spawn` recibe un `CommandBuilder`; `app.rs` pasa `default_shell()`. `EventProxy` detecta el título `xlr8-bench-done` y envía `UserEvent::BenchDone`.
21. Crear `src/bench.rs`: generador determinista, `FrameStats` (media, p99, máx), `BenchReport` en JSON. Parsear `--bench` en `main.rs` sin dependencias extra. Tests: el generador produce exactamente 100 MB y el mismo hash en dos ejecuciones; p99 de una muestra conocida.
22. Ejecutar `--bench` en release en Windows, medir Alacritty y Windows Terminal con el mismo archivo y escribir `docs/PERFORMANCE.md` (máquina, GPU, comandos exactos, resultados, comparación).
23. Cierre de release: `Cargo.toml` a `0.3.0`, `CHANGELOG.md` sección `## [0.3.0]` con enlaces, `README.md`, `docs/ROADMAP.md` (02 → Implementado; box drawing propio como idea) y estado `Implementado` en esta spec.

## Criterios de aceptación

Verificación manual en Windows con PowerShell 7. Linux y macOS se verifican por CI (compilación, clippy y tests).

- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan.
- [ ] El CI pasa en `windows-latest`, `ubuntu-latest` y `macos-latest`.
- [x] `glyphon` no aparece en `Cargo.toml`.
- [ ] Con el prompt quieto 30 s, Process Explorer muestra 0,00 % de CPU para `xlr8.exe` y el log `debug` no registra ningún frame.
- [ ] Teclear un carácter en el prompt reconstruye exactamente 1 línea (log `debug`: `rebuilt 1 lines`) y el test de daño de `grid.rs` pasa.
- [x] `xlr8 --bench` en release termina, sale solo y escribe `xlr8-bench-<unix_secs>.json` con todos los campos de `BenchReport`.
- [x] `frame_p99_ms` del bench en release es < 8 ms en la máquina de referencia documentada en `docs/PERFORMANCE.md`.
- [x] El tiempo de volcado de 100 MB en xlr8 es ≤ 1,5× el de Alacritty con el mismo archivo y comando en la misma máquina (o ≤ 1,5× el de Windows Terminal si Alacritty no está instalado), registrado en `docs/PERFORMANCE.md`.
- [ ] Durante `cmd /c type` del archivo de 100 MB la ventana se puede mover y redimensionar, y `Ctrl+C` detiene el volcado en menos de 1 s.
- [ ] Un script de 256 colores y uno de truecolor (gradiente 24 bits) muestran todos los colores correctos en primer plano y en fondo.
- [ ] Bold, italic, bold-italic, dim, inverse, hidden, strikethrough y los 5 estilos de underline se ven distintos entre sí; `\e[4:3m\e[58;2;255;0;0m` dibuja un curly rojo.
- [ ] `echo 日本語` ocupa 6 celdas y el cursor queda en la columna correcta.
- [ ] Un símbolo de Nerd Font (U+E0A0, rama de git) se dibuja si hay una Nerd Font instalada; un emoji (`🚀`) se dibuja en monocromo con el color de primer plano.
- [ ] `printf '\e[6 q'` cambia el cursor a beam, `\e[4 q` a underline y `\e[2 q` a bloque; perder el foco muestra bloque hueco.
- [ ] Con `\e[1 q` el cursor parpadea y deja de parpadear tras 5 s sin actividad; sin parpadeo activo no hay frames en reposo.
- [ ] Mover la ventana entre un monitor al 100 % y otro al 150 % mantiene el texto nítido y `$Host.UI.RawUI.WindowSize` refleja la nueva grid.
- [ ] El texto empieza a `PADDING` px lógicos de los bordes.
- [x] `XLR8_PRESENT_MODE=fifo` fuerza Fifo (visible en el log `info`); un valor no soportado registra un `warn` y no falla.
- [x] `docs/PERFORMANCE.md` existe con metodología, comandos exactos y resultados.
- [x] `Cargo.toml` en `0.3.0`; `CHANGELOG.md`, `README.md` y `docs/ROADMAP.md` actualizados.

## Decisiones

- **Sí:** una sola spec con pasos finos. `SPEC_PLAN.md` fija 02 = v0.3.0 y 03/04 dependen de ella.
- **No:** dividir en 02 + 02b. Rompe la numeración del plan sin reducir el trabajo.
- **Sí:** `cosmic-text` + `swash` + `etagere`. Ya estaban en `Cargo.lock`; dan fontdb, fallback y empaquetado sin código nativo por SO.
- **No:** `crossfont`. Tres caminos nativos (DirectWrite, CoreText, FreeType) y más deps de sistema.
- **No:** `swash` + `fontdb` a mano. Habría que reescribir el fallback de fuentes.
- **Sí:** eliminar `glyphon`. Una dependencia muerta alarga la compilación y el binario; SPEC 06 decide el texto de UI.
- **Sí:** slots fijos por celda en vez de listas compactas por línea. Subida parcial O(1) por rango, sin compactar; dibujar instancias vacías cuesta casi nada.
- **Sí:** tercera pasada de decoraciones. Underline, strikethrough y cursor beam/underline van encima de los glifos; meterlos en la pasada de fondos los taparía.
- **Sí:** atlas R8 único que crece por copia hasta 8192². Sin re-rasterizar al crecer; las UV en píxeles no cambian.
- **No:** varias páginas de atlas. Más draw calls y bind groups para un caso raro.
- **Sí:** emoji como máscara monocroma. Emoji a color queda fuera; un solo formato de atlas.
- **Sí:** superficie no-sRGB. El texto se mezcla en espacio gamma, como DirectWrite/CoreText; en sRGB lineal el texto claro sobre fondo oscuro se ve más fino.
- **Sí:** daño consultado en `PtyOutput` y reconstrucción en `RedrawRequested`. Así una ráfaga de salida reconstruye una vez por frame, no por evento.
- **Sí:** ritmo de un frame por refresco del monitor. Con `Mailbox` el present no bloquea; sin límite, una ráfaga renderizaría miles de frames inútiles.
- **No:** present parcial o scissor sobre el frame anterior. wgpu no lo expone y el ahorro con instancing es mínimo.
- **Sí:** `Mailbox` → `Fifo` con latencia 1. Sin tearing y con ~1 frame menos que Fifo.
- **No:** `Immediate` por defecto. Tearing visible en scroll rápido; queda accesible con `XLR8_PRESENT_MODE`.
- **Sí:** parpadeo apagado por defecto y solo bajo DECSCUSR, con parada a los 5 s. CPU 0 % en reposo.
- **Sí:** fuente primaria por SO + estilos sintéticos. Aspecto nativo sin aumentar el binario.
- **No:** embeber JetBrains Mono. ~1 MB más y arranque más lento.
- **No:** bold-as-bright. Comportamiento moderno por defecto (Alacritty, WezTerm).
- **Sí:** `--bench` por el PTY real con un archivo generado. Mide lo que ve el usuario, ConPTY incluido.
- **No:** bench inyectando bytes en `Term`. Más estable, pero oculta el cuello de botella real en Windows.
- **Sí:** fin del bench por un título OSC centinela. ConPTY no cierra el pipe al terminar el hijo, así que EOF no sirve.
- **Sí:** frame time de CPU (reconstrucción + `RedrawRequested` → `present()`), solo en `--bench`. Cero coste en uso normal.
- **No:** timestamp queries de GPU. No todos los backends las soportan.
- **Sí:** umbral de throughput ≤ 1,5× Alacritty. Booleano y alcanzable; igualar a Alacritty podría bloquear el cierre.
- **Sí:** `serde` + `serde_json` ya. SPEC 04 los necesita para `config.json` y temas.
- **Sí:** box drawing con los glifos de la fuente. Las primitivas propias van a `docs/ROADMAP.md`.
- **Sí:** verificación manual solo en Windows. Linux (X11/Wayland) y macOS se cubren por CI; el riesgo queda registrado abajo.

## Desviaciones aprobadas

Aprobadas durante `/spec-impl 02`:

- **`swash` como dependencia directa** (`swash = "0.2"`, la 0.2.10 que ya estaba en `Cargo.lock`). `SwashCache` aplica el skew de la itálica sintética pero no el embolden; la negrita sintética usa `swash::scale::Render::embolden` con un `ScaleContext` propio en `FontSet` (fuerza `size_px × 0.04`, mínimo 0,5 px).
- **`etagere::BucketedAtlasAllocator`** en lugar de `AtlasAllocator`: en etagere 0.2.15 `AtlasAllocator` no tiene `grow`. El crecimiento por copia y las UV estables no cambian.
- **`resolve_fg`/`resolve_bg(cell, colors)` mantienen el parámetro `Colors` sin usarlo**: los overrides OSC 4/10/11 llegan en SPEC 04 sin cambiar las llamadas.

Detalles del modelo de datos que cambiaron al implementar:

- `FontSet.lookup` guarda `ClusterGlyphs` (`Missing`, `Single(GlyphKey)`, `Composed`) en vez de `Option<GlyphKey>`. Un clúster con combinantes que la fuente no compone en un solo glifo se rasteriza glifo a glifo, se une en un bitmap y se guarda en un segundo mapa del atlas, `GlyphAtlas.clusters: HashMap<ClusterKey, AtlasEntry>`. `clear()` vacía los dos.
- `GridInstances`: los buffers son `Option` y se crean en la primera subida, así la reconstrucción se prueba sin GPU. `rebuild` recibe un `GridLayout` (celda + padding). Hay campos extra `dirty` y `damaged`.
- Cursor: `CursorState` añade `width` (2 sobre un carácter ancho) y la forma pedida por el terminal. El glifo bajo el cursor bloque se invierte en el shader de glifos: el índice de instancia da la celda y `Globals` lleva la celda del cursor y su color de texto. Así se cumple "el cursor no daña líneas". Beam, underline y bloque hueco usan un buffer propio de hasta 4 `DecoInstance`.
- Uniformes compartidos (`Globals`, 48 bytes): tamaño de superficie, tamaño de celda, padding, columnas, celda del cursor bloque y color del texto bajo el cursor.
- En `--bench` se ignora `PtyExited` hasta que llega el título centinela, porque el comando puede terminar antes de que se lean sus últimos bytes.
- "100 MB" son 100 000 000 bytes.
- Constantes que la spec no fijaba:
  - dim ×0,66;
  - curly de alto `max(20 % de la celda, 3 trazos)`;
  - beam de `round(12 % del ancho)` px;
  - cursor underline de `round(10 % del alto)` px;
  - bloque hueco de `underline_thickness`;
  - padding redondeado a píxel entero.

Resultados y verificación:

- El riesgo "ConPTY no reenvía el título centinela" no se dio: el título llega como `Event::Title`.
- Alacritty no está instalado en la máquina de referencia. El criterio de throughput se midió contra Windows Terminal 1.25, como permite la spec: 1,09× de media y 1,24× en el peor par. Detalle en `docs/PERFORMANCE.md`.
- Los criterios sin marcar requieren verificación manual en Windows o el CI en los tres SO tras el push.

## Riesgos

| Riesgo                                                                                      | Mitigación                                                                                                                                   |
| ------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Linux (X11/Wayland, DPI fraccional) y macOS sin prueba visual                               | CI compila y pasa tests en los tres SO. Cualquier fallo visual reportado se arregla como patch `0.3.x`.                                      |
| ConPTY limita el throughput en Windows y el umbral 1,5× falla por causas ajenas al renderer | Comparar con el mismo archivo y comando en todos los terminales; documentar en `PERFORMANCE.md` el tiempo de `cmd /c type > NUL` como suelo. |
| ConPTY no reenvía el título centinela                                                       | Verificarlo en el paso 20. Si falla, alternativa: secuencia DCS propia o tiempo de inactividad tras `PtyExited`, como desviación aprobada.   |
| `Mailbox` no disponible (Wayland, algunos drivers)                                          | Fallback automático a `Fifo` con latencia 1, registrado en el log `info`.                                                                    |
| Apple Color Emoji solo tiene bitmaps a color (sbix)                                         | Usar el canal alfa del bitmap como máscara. Si no hay glifo, se deja la celda vacía con un `debug`.                                          |
| Fuentes sin cara bold/italic dan resultados pobres con embolden/skew                        | Aceptable en v0.3.0; la fuente configurable llega en SPEC 04.                                                                                |
| El hilo lector retiene el `FairMutex` durante ráfagas y retrasa frames                      | Leer en bloques de 64 KB (ya es así); medirlo en el p99 del bench.                                                                           |
| Glifos de fallback (CJK, Nerd Font) más altos o anchos que la celda                         | Se dibujan sin recortar ni escalar en v0.3.0; ajuste fino tras medir.                                                                        |
| Atlas vaciado repetidamente con mucho CJK                                                   | Límite de 8192² cubre decenas de miles de glifos a 15 px; log `warn` en cada vaciado.                                                        |

## Qué **no** está en esta spec

- Scrollback y selección.
- Configuración, temas, fuentes configurables y overrides de paleta OSC.
- Box drawing propio, ligaduras y emoji a color.
- Texto de UI, timestamp queries de GPU, present parcial.

Cada uno, si llega, va en su propia spec (ver `docs/ROADMAP.md`).
