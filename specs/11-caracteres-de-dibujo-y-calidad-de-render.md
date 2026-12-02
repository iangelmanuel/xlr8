# SPEC 11 — Caracteres de dibujo propios y calidad de render

> **Estado:** Implementado
> **Depende de:** SPEC 02, SPEC 04, SPEC 06, SPEC 10
> **Fecha:** 2026-12-01
> **Objetivo:** Dibujar por código, a la medida exacta de la celda, los caracteres de box drawing, bloques, mosaicos, Braille y Powerline para que el arte de las TUIs se vea continuo, y dejar nítidos los rects, iconos y texto a cualquier escala, sin coste de rendimiento.

## Por qué existe esta spec

Los logos y mascotas de las TUIs (Claude Code, Gemini CLI, Codex CLI) y las gráficas de btop se ven como cubos sueltos.
Hoy `FontSet::glyph` (`src/renderer/fonts.rs`) rasteriza `█`, `▀`, `─` o `⠿` desde la fuente: el glifo no llena la celda (`height = round(size_px * line_height)`, default `1.2`) y deja huecos entre filas y columnas.

Además, la superficie es no‑sRGB (`choose_format` en `src/renderer/mod.rs`) y la mezcla de la cobertura del texto se hace en espacio gamma: el texto claro sobre oscuro se ve grueso.
Los rects y el texto de la UI se colocan en coordenadas fraccionarias a escalas 1.25 y 1.5, y los bordes de 1 px salen a media opacidad.

El SPEC 11 original del plan (pulido visual completo) se partió en dos durante el diseño de esta spec.
Esta spec cubre la parte de render, pequeña y medible.
El sistema de diseño, el rediseño de superficies, las microinteracciones y las decoraciones de ventana pasan a SPEC 12 (v0.13.0), que hereda esta base.

Prioridad de xlr8: ningún carácter dibujado por código es más lento que el mismo carácter desde la fuente, y ni el throughput de `cat` ni el frame time p99 empeoran.

## Alcance

**Dentro:**

- **Caracteres de dibujo propios (`src/renderer/drawing/`):** con `font.builtin_box_drawing: true` (default), una celda cuyo texto es exactamente uno de estos caracteres (sin marcas de combinación) se dibuja por código en vez de con la fuente:
  - Box drawing U+2500–257F completo: líneas ligeras, gruesas y dobles, mixtas, discontinuas (U+2504–250B, U+254C–254F), esquinas redondeadas (U+256D–2570), diagonales (U+2571–2573) y medias líneas (U+2574–257F).
  - Bloques U+2580–259F completo: mitades, octavos inferiores e izquierdos, cuadrantes, `█` y los sombreados `░ ▒ ▓`.
  - Symbols for Legacy Computing: sextantes U+1FB00–1FB3B, mosaicos suaves y diagonales U+1FB3C–1FB6F y octavos U+1FB70–1FB8B.
  - Octantes U+1CD00–1CDE5 (Symbols for Legacy Computing Supplement, Unicode 16).
  - Braille U+2800–28FF completo.
  - Powerline U+E0B0–E0BF: triángulos llenos y finos, semicírculos llenos y de contorno, y diagonales.
- **Reglas de dibujo:**
  - El bitmap mide exactamente la celda (`CellMetrics.width × CellMetrics.height`, incluido el line-height) y se coloca en su esquina superior izquierda.
  - Las partes rectas se dibujan con píxeles enteros (cobertura 0 o 255).
  - Las curvas y diagonales (arcos, U+2571–2573, mosaicos suaves, Powerline) se dibujan con supermuestreo 4×4 por píxel físico.
  - Grosor ligero = el grosor de subrayado de la fuente ya calculado en `cell_metrics` (`round(stroke_size * scale)`, mínimo 1 px). Grosor grueso = 2 × ligero. Doble = dos líneas ligeras separadas por un hueco de un grosor ligero.
  - Las líneas horizontales se centran en `y0 = (height - t) / 2` (división entera) y las verticales en `x0 = (width - t) / 2`, iguales para todos los caracteres de un mismo tamaño de celda: los brazos de celdas vecinas coinciden píxel a píxel.
  - Las líneas discontinuas reparten segmentos y huecos enteros con el mismo patrón en cada celda.
  - Las particiones (mitades, octavos, sextantes, octantes, cuadrantes) cortan en `round(width * k / n)` y `round(height * k / n)`: las piezas vecinas comparten borde exacto, sin solape ni hueco.
  - Sombreados: cobertura uniforme de 64, 128 y 191 en toda la celda.
  - Braille: 2 × 4 puntos cuadrados centrados en su subdivisión, lado `max(1, round(min(width / 4, height / 8)))`.
  - Bold (SGR 1) e itálica no cambian el glifo: un `─` en bold sigue siendo ligero.
  - El color sale del mismo camino que cualquier glifo (`palette.resolve_fg`) y el fondo del pase de fondos: la cobertura 255 da el color fg exacto.
- **Caché:** cada carácter se rasteriza la primera vez que se usa con un tamaño de celda y se guarda en el atlas `R8Unorm` existente (`src/renderer/atlas.rs`), con su propia clave. Cambiar fuente, tamaño, line-height o escala invalida esas entradas como hoy invalida las de la fuente.
- **Opción `font.builtin_box_drawing`:** `true` por defecto; `false` vuelve a los glifos de la fuente. Se aplica en caliente por el camino de recarga de SPEC 04 y redibuja toda la grid.
- **Calidad del texto (`src/renderer/shaders/glyph.wgsl`, `src/renderer/shaders/ui_glyph.wgsl`):** corrección de cobertura según la luminancia del color del texto, estilo DirectWrite (contraste realzado + gamma), para que el texto claro sobre oscuro y el oscuro sobre claro tengan el mismo peso visual. La superficie sigue siendo no‑sRGB. La corrección cumple `f(0) = 0` y `f(1) = 1`. Los caracteres de dibujo propios no pasan por ella.
- **Alineación a píxel físico de la UI (`src/ui/primitives.rs`, `src/ui/text.rs`):**
  - `UiDrawList::push_rect` redondea los bordes del rect (`x0 = round(x)`, `x1 = round(x + w)`, igual en y) y el grosor del borde (mínimo 1 px si era > 0). Radios, desenfoque y desplazamiento de sombra no se redondean.
  - El origen de cada texto de UI y su línea base se redondean a píxel entero; cada glifo se coloca en x entera.
  - Los iconos de `UiFont::Icon` se colocan con su caja centrada en píxeles enteros.
  - Aplica a escalas 1.0, 1.25, 1.5 y 2.0.
- **Antialiasing de los rects SDF (`src/renderer/shaders/ui_rect.wgsl`):** con los rects alineados, los bordes rectos salen con cobertura 0/1 y solo las esquinas redondeadas llevan antialiasing de 1 px físico. Se revisa el borde interior (`d + border_width`) para que un borde de 1 px sea una sola fila de píxeles opacos.
- **Benchmark `xlr8 --bench drawing` (`src/bench.rs`, `src/main.rs`):** genera 100 MB deterministas de líneas con caracteres de todos los rangos de esta spec y colores SGR, y los mide con el mismo flujo que `--bench`. El informe añade el valor de `font.builtin_box_drawing` y el tiempo medio de rasterizado del primer uso de un glifo propio y de un glifo de fuente.
- **Muestra visual (`scripts/drawing-sample.ps1`, `scripts/drawing-sample.sh`):** imprimen cada rango en tablas, una tabla de uniones de box drawing, un degradado de sombreados, una onda en Braille, un prompt Powerline y un logo sintético propio hecho con bloques, sextantes y octantes. Sin arte de terceros en el repo.
- **Ajustes:** fila `Built-in box drawing` en la página `Appearance` de SPEC 10 (interruptor).
- **Documentación:** `docs/configuration.md` (nueva clave), `docs/PERFORMANCE.md` (resultados antes/después), `README.md` (capturas antes/después de logos y TUIs desde `docs/images/spec-11/`), `CHANGELOG.md`, `docs/ROADMAP.md`.

**Fuera de alcance (para futuras specs):**

- Sistema de diseño, tokens de espaciado/radios/elevación/movimiento, tokens de tema ampliados, rediseño de superficies, microinteracciones, `ui.animations`, decoraciones de ventana propias (`window.decorations`), scrollbar nueva, pantalla de bienvenida, hora local en bloques y contraste WCAG de los temas: SPEC 12.
- Iconos con tamaños ópticos coherentes: SPEC 12 (depende de la escala tipográfica).
- Resto de U+1FB00–1FBFF (U+1FB8C–1FBFF: sombreados parciales, dígitos segmentados, símbolos sueltos): siguen saliendo de la fuente.
- Engrosar líneas con bold.
- Superficie sRGB con mezcla lineal.
- Ligaduras y emoji a color.
- Dibujo propio en el editor de entrada o en el texto de la UI: solo la grid usa los caracteres propios.

## Modelo de datos

### Configuración (`src/config/mod.rs`, `src/renderer/fonts.rs`)

```rust
pub struct FontConfig {
    // ...campos actuales...
    /// Draw box drawing, block, mosaic, Braille and Powerline characters
    /// in code, sized to the cell; `false` uses the font's glyphs.
    pub builtin_box_drawing: bool, // default: true
}

pub struct FontParams {
    // ...campos actuales...
    pub builtin_box_drawing: bool,
}
```

- `schemas/config.schema.json` se regenera (el test `schemas_up_to_date` lo exige).
- `FieldDesc { path: "font.builtin_box_drawing", page: Appearance, label: "Built-in box drawing", kind: toggle }` en `src/ui/settings/fields.rs`.

### Dibujo (`src/renderer/drawing/`)

```text
src/renderer/drawing/
  mod.rs        // is_builtin, rasterize, Canvas, DrawMetrics
  box_lines.rs  // U+2500–257F
  blocks.rs     // U+2580–259F, U+1FB70–1FB8B
  mosaic.rs     // sextantes, octantes, U+1FB3C–1FB6F
  braille.rs    // U+2800–28FF
  powerline.rs  // U+E0B0–E0BF
```

```rust
/// Medidas de dibujo derivadas de CellMetrics, en píxeles físicos.
pub struct DrawMetrics {
    pub width: u32,
    pub height: u32,
    pub light: u32, // grosor ligero
    pub heavy: u32, // 2 * light
}

/// Lienzo de cobertura `width * height`, fila a fila.
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
}

pub fn is_builtin(c: char) -> bool;
/// `None` si `c` no es propio. Un carácter propio sin tinta (U+2800)
/// devuelve un lienzo vacío.
pub fn rasterize(c: char, m: &DrawMetrics) -> Option<Canvas>;
```

- Box drawing con tabla estática: por carácter, el peso de cada brazo (`arriba`, `derecha`, `abajo`, `izquierda`) en `None | Light | Heavy | Double`, más casos especiales (discontinuas, arcos, diagonales).

### Caché y atlas (`src/renderer/fonts.rs`, `src/renderer/atlas.rs`)

```rust
#[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
pub struct BuiltinKey {
    ch: char,
    width: u16,
    height: u16,
    light: u8,
}

enum ClusterGlyphs {
    Missing,
    Single(GlyphKey),
    Composed,
    /// Dibujado por `drawing::rasterize`, cacheado por `BuiltinKey`.
    Builtin(BuiltinKey),
}
```

- `GlyphAtlas` añade `get_builtin(&BuiltinKey)` e `insert_builtin(BuiltinKey, GlyphBitmap)` con su propio `HashMap`; `clear()` también lo vacía.
- `AtlasEntry` del glifo propio: `offset = [0, baseline]`, así el bitmap empieza en la parte superior de la celda.
- `FontSet::classify` devuelve `Builtin` antes de buscar en las fuentes si `params.builtin_box_drawing` y el cluster es un solo carácter con `is_builtin`.

### Instancias de glifo (`src/renderer/grid.rs`, `src/renderer/shaders/glyph.wgsl`)

- El bit 15 de `GlyphInstance.size[1]` marca un glifo propio (`BUILTIN_FLAG = 0x8000`). Ningún bitmap mide 32 768 px de alto, así que la instancia no crece. El shader quita el bit para el tamaño y, si está puesto, no aplica la corrección de cobertura.

### Corrección de cobertura (`src/renderer/text_gamma.rs`, shaders)

```rust
/// Constantes compartidas con los shaders (uniform `Globals`).
pub const TEXT_GAMMA: f32 = 1.8;
pub const TEXT_ENHANCED_CONTRAST: f32 = 0.5;

/// Réplica en CPU de la función del shader, para los tests.
pub fn correct_coverage(coverage: f32, fg_luma: f32) -> f32;
```

- Los coeficientes de la corrección se precalculan en CPU a partir de `TEXT_GAMMA` y se pasan en `Globals` (el struct ya tiene padding libre).

### Benchmark (`src/main.rs`, `src/bench.rs`)

```rust
pub enum BenchKind {
    Throughput, // `--bench` (SPEC 02)
    Drawing,    // `--bench drawing`
}

pub struct BenchReport {
    // ...campos actuales...
    pub kind: BenchKind,
    pub builtin_box_drawing: bool,
    pub raster_builtin_us: f64, // media del primer rasterizado de glifos propios
    pub raster_font_us: f64,    // media del primer rasterizado de glifos de fuente
}
```

## Plan de implementación

1. **Clave de configuración.** `font.builtin_box_drawing` en `FontConfig`, `FontParams`, parseo con default `true`, esquema regenerado, fila en `Appearance` y `docs/configuration.md`. Sin efecto todavía. Tests de parseo y de `fields.rs`.
2. **Esqueleto de dibujo y bloques.** `src/renderer/drawing/mod.rs` con `Canvas`, `DrawMetrics`, `is_builtin`, `rasterize` y `blocks.rs` (U+2580–259F). `ClusterGlyphs::Builtin`, `BuiltinKey`, `get_builtin`/`insert_builtin` y colocación a celda completa. Manual: `printf '█▀▄'` con line-height 1.0 y 1.3 llena la celda.
3. **Box drawing recto.** `box_lines.rs`: tabla de brazos y líneas ligeras, gruesas, dobles y mixtas (U+2500–254B, U+2550–256C, U+2574–257F). Tests de bordes y simetría.
4. **Box drawing especial.** Discontinuas, arcos redondeados U+256D–2570 y diagonales U+2571–2573 con supermuestreo 4×4.
5. **Mosaicos por partición.** Sextantes U+1FB00–1FB3B, octantes U+1CD00–1CDE5 y octavos U+1FB70–1FB8B. Tests de partición (unión = celda completa, piezas disjuntas).
6. **Mosaicos suaves.** U+1FB3C–1FB6F como polígonos sobre la retícula de sextantes, con supermuestreo.
7. **Braille.** `braille.rs` con los 256 patrones.
8. **Powerline.** `powerline.rs` con U+E0B0–E0BF. Test de simetría E0B0 ↔ E0B2.
9. **Marca de glifo propio y corrección de cobertura.** `BUILTIN_FLAG` en `GlyphInstance`, `text_gamma.rs`, coeficientes en `Globals`, corrección en `glyph.wgsl` y `ui_glyph.wgsl`. Tests de `correct_coverage`.
10. **Alineación a píxel de la UI.** Redondeo en `UiDrawList::push_rect`, en el origen y la línea base de `ShapedText` y en la colocación de iconos; revisión del borde interior en `ui_rect.wgsl`. Tests de redondeo.
11. **Benchmark y muestra.** `BenchKind`, `--bench drawing`, generador determinista de 100 MB, tiempos de rasterizado en el informe; `scripts/drawing-sample.ps1` y `scripts/drawing-sample.sh`.
12. **Cierre.** Medidas antes/después en `docs/PERFORMANCE.md`, capturas en `docs/images/spec-11/`, `README.md`, `CHANGELOG.md` `## [0.12.0]`, `docs/ROADMAP.md`, versión `0.12.0` en `Cargo.toml` y estado `Implementado`.

## Criterios de aceptación

**Caracteres de dibujo:**

- [ ] `is_builtin` es `true` para cada código de U+2500–259F, U+2800–28FF, U+E0B0–E0BF, U+1FB00–1FB8B y U+1CD00–1CDE5, y `false` fuera de ellos (test).
- [ ] `rasterize` devuelve un lienzo de exactamente `width × height` para cada uno de esos códigos con las celdas de prueba 7×15, 8×17, 9×23, 10×24, 17×36 y 20×48 (test).
- [ ] `█` (U+2588) tiene cobertura 255 en todos los píxeles de la celda en todas las celdas de prueba (test).
- [ ] `▀` + `▄`, las 4 mitades/cuadrantes, los 6 sextantes simples y los 8 octantes simples suman la celda completa sin solape (test).
- [ ] Para todo carácter con brazo derecho, las filas con tinta en la columna `width - 1` son las mismas que las filas con tinta en la columna 0 de todo carácter con brazo izquierdo del mismo peso; lo mismo para arriba/abajo (test de costuras).
- [ ] `│` y `█` tienen tinta en las filas 0 y `height - 1` con alturas de celda de line-height 1.0 y 1.3 (test).
- [ ] Espejo horizontal: `┌`↔`┐`, `└`↔`┘`, `╭`↔`╮`, `▌`↔`▐`, U+E0B0↔U+E0B2 dan bitmaps espejados (test).
- [ ] El grosor ligero es 1 px a 15 px de fuente y escala 1.0, y 2 px a escala 2.0 con la fuente por defecto (test con métricas sintéticas).
- [ ] Un `─` en bold produce la misma entrada de atlas que sin bold (test).
- [ ] Con `font.builtin_box_drawing: false` los mismos caracteres salen de la fuente; cambiar la clave en caliente redibuja la grid sin reiniciar.
- [ ] Los logos de arranque de Claude Code, Gemini CLI y Codex CLI se ven continuos, sin huecos, con line-height 1.0 y 1.3 y escalas 1.0, 1.5 y 2.0 en Windows (capturas en `docs/images/spec-11/`).
- [ ] btop, lazygit, tmux y un prompt Powerline se ven sin costuras en Windows y Linux (capturas).
- [ ] `scripts/drawing-sample.ps1` y `scripts/drawing-sample.sh` imprimen todos los rangos sin huecos visibles.

**Calidad de render:**

- [ ] `correct_coverage(0, l) = 0` y `correct_coverage(1, l) = 1` para toda luminancia `l`, y es monótona en la cobertura (test).
- [ ] Con cobertura 0.5, la corrección da menos cobertura para texto blanco que para texto negro (test).
- [ ] Los glifos con `BUILTIN_FLAG` se dibujan con la cobertura del atlas sin corregir (revisión del shader y captura de `▒`).
- [ ] `push_rect` devuelve posiciones y tamaños enteros para entradas fraccionarias, y un borde de 0.6 px pasa a 1 px (test).
- [ ] A escalas 1.0, 1.25, 1.5 y 2.0, los bordes de 1 px de la barra superior, el menú lateral y la paleta son una fila de píxeles opacos, sin media opacidad (capturas ampliadas).

**Rendimiento (resultados en `docs/PERFORMANCE.md`):**

- [ ] `xlr8 --bench drawing` con `builtin_box_drawing: true` tiene throughput ≥ y frame time p99 ≤ que con `false`.
- [ ] `raster_builtin_us` ≤ `raster_font_us` en `--bench drawing`.
- [ ] `xlr8 --bench` (100 MB de SPEC 02) no pierde más de un 2 % de throughput frente a v0.11.0, y su frame time p99 sigue < 8 ms con la grid llena.
- [ ] CPU 0 % en reposo (sin cambios frente a v0.11.0).
- [ ] El tiempo hasta el primer frame no crece más de 10 ms y el binario release no crece más de 1 MB frente a v0.11.0.

**Cierre:**

- [ ] `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows y Ubuntu (CI) y el build pasa en macOS.
- [ ] Versión `0.12.0` en `Cargo.toml`, sección `## [0.12.0] - fecha` con enlaces de comparación en `CHANGELOG.md`, `README.md` con capturas antes/después, `docs/ROADMAP.md` y `docs/configuration.md` actualizados.

## Decisiones

- **Sí:** partir el SPEC 11 original en dos. Render (esta spec) es pequeño y medible; el sistema de diseño y el rediseño (SPEC 12) tocan decenas de archivos y decisiones de producto. El plan pasa a 15 specs.
- **Sí:** rasterizar en CPU y cachear en el atlas existente. Reutiliza el pase de glifos sin pipeline nuevo; el coste es un rasterizado por carácter y tamaño de celda.
- **No:** dibujar los caracteres como rects en un shader propio. Más rápido en teoría, pero obliga a un pase y a un formato de instancia nuevos para algo que ya resuelve la caché.
- **Sí:** cobertura del Legacy Computing limitada a sextantes, mosaicos suaves, octavos y octantes. Es lo que usan logos y gráficas; el resto del bloque se queda en la fuente.
- **Sí:** los octantes en U+1CD00–1CDE5. Es donde Unicode 16 los define (no en U+1FBxx como decía el plan).
- **Sí:** sombreados como alfa uniforme. Continuos entre celdas y sin moiré a escalas fraccionarias.
- **No:** sombreados con patrón de puntos. Aspecto retro, pero moiré a 1.25/1.5.
- **Sí:** bold no cambia el grosor. Los logos y bordes de las TUIs no cambian de aspecto por llevar SGR 1, y la caché tiene una entrada por tamaño.
- **Sí:** grosor ligero = grosor de subrayado de la fuente. Las líneas encajan con el subrayado y escalan con la fuente y el DPI.
- **Sí:** marcar el glifo propio con el bit 15 de `size[1]`. La instancia de glifo no crece (prioridad de throughput).
- **No:** campo `flags` nuevo en `GlyphInstance`. Añade 4 bytes por celda a cada subida.
- **Sí:** corrección de cobertura estilo DirectWrite con la superficie no‑sRGB. Coste de unas pocas instrucciones por fragmento y no cambia el aspecto de rects, sombras ni colores del tema.
- **No:** superficie sRGB con mezcla lineal. Cambia todas las transparencias y adelgaza el texto oscuro sobre claro.
- **Sí:** constantes `TEXT_GAMMA = 1.8` y `TEXT_ENHANCED_CONTRAST = 0.5` sin clave de configuración. Son los valores por defecto de DirectWrite en escala de grises; exponerlos se decide si hay quejas.
- **Sí:** redondear rects y texto en `push_rect` y `ShapedText`, no en cada superficie. Un solo punto de cambio y todas las superficies actuales y futuras lo heredan.
- **Sí:** `xlr8 --bench drawing` frente a un micro-benchmark. Mide frame time y throughput reales en las dos configuraciones.
- **Sí:** script de muestra propio y capturas manuales de las TUIs reales. No se copia arte de terceros al repo.
- **Sí (para SPEC 12):** fuente de UI del sistema, nuevas secciones `ui { animations }` y `window { decorations }` con `ui_scale` en la raíz, y tokens de tema nuevos opcionales derivados de los existentes sin subir la versión del tema. Decididas aquí, se aplican allí.

## Desviaciones aprobadas (implementación)

- **Espejos en celdas impares.** Las reglas de corte (`round(w·k/n)`) y de centrado (`(w − t) / 2` entero) mandan sobre el criterio de espejo: `▌↔▐` son espejo exacto con ancho par y complementarios con ancho impar; `┌↔┐`, `╭↔╮` y demás, cuando `w − t` (o `w − 2t` para las gruesas) es par. `U+E0B0↔U+E0B2`, `╱↔╲` y el resto de Powerline son espejo siempre. Los tests comprueban el espejo donde la geometría lo permite.
- **Marca de glifo propio en el pase de UI.** El modo bloques (SPEC 08) dibuja la grid con `UiGlyphInstance`; ahí la marca es sumar `65536` a la `y` del atlas (`UI_BUILTIN_UV_OFFSET`, el atlas nunca pasa de 8192), que `ui_glyph.wgsl` detecta y resta. La instancia no crece.
- **Corrección de cobertura.** Fórmula de DirectWrite en escala de grises tal cual (contraste realzado 0.5 que se anula para texto claro, polinomio de gamma 1.8). Con cobertura 0.5 da 0.5481 para texto blanco y 0.5485 para negro: el criterio «menos cobertura para blanco» se cumple por poco margen y el cambio visual es sutil.
- **`Globals` pasa de 64 a 80 bytes.** El padding libre (3 × u32) no cabe el contraste más los 4 coeficientes de gamma: `text_contrast` ocupa `_pad0` y `text_gamma: vec4` se añade al final. Es un uniform por frame, sin coste medible.
- **Octantes simples.** Los octantes 1, 2, 7 y 8 sueltos no están en U+1CD00–1CDE5 (viven en U+1CEA0–1CEAF, fuera de alcance); el criterio de partición de los 8 octantes simples se comprueba sobre el patrón (`mosaic::grid`) y con pares de caracteres complementarios.
- **Discontinuas en celdas diminutas.** Si una ranura mide 1 px no cabe hueco y dos trazos se tocan (p. ej. 4 trazos en 7 px); no pasa con tamaños de celda normales.

## Riesgos

| Riesgo                                                                          | Mitigación                                                                                                                         |
| ------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| Grosor de subrayado raro en alguna fuente (0 o muy grande)                      | Se acota a `[1, max(1, width / 4)]` px.                                                                                            |
| Celdas muy pequeñas (< 5 px de ancho) no caben dobles                           | Las dobles caen a una línea gruesa centrada si `width < 5 * light` o `height < 5 * light`.                                         |
| La corrección de cobertura cambia el aspecto del texto a quien le gustaba antes | Valores por defecto de DirectWrite; captura antes/después en la spec; clave de configuración solo si hay quejas (ROADMAP).         |
| Redondear rects animados produce saltos de 1 px                                 | Las animaciones de SPEC 06 son de opacidad y ancho del menú lateral; un salto de 1 px es imperceptible. SPEC 12 revisa movimiento. |
| Atlas lleno con muchos tamaños de celda (zoom repetido)                         | Las entradas propias se vacían con `clear()` al cambiar métricas, como las de la fuente.                                           |
| Una TUI usa un carácter del rango con una forma distinta a la esperada          | `font.builtin_box_drawing: false` vuelve a la fuente.                                                                              |

## Qué **no** entra en esta spec

- Sistema de diseño, rediseño de superficies, microinteracciones, `ui.animations`, decoraciones de ventana propias, scrollbar nueva, bienvenida, hora local en bloques y contraste WCAG: SPEC 12.
- U+1FB8C–1FBFF fuera de los rangos listados.
- Engrosar con bold.
- Superficie sRGB y mezcla lineal.
- Ligaduras y emoji a color.
- Caracteres de dibujo propios fuera de la grid.

Cada uno de esos, si llega, va en su propia spec.
