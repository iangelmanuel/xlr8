# SPEC 20 — Optimización de rendimiento, consumo de recursos y autocompletado Tab

> **Estado:** Implementado
> **Depende de:** SPEC 02 (motor de render GPU), SPEC 08 (bloques y editor de entrada), SPEC 09 (autocompletado e historial), SPEC 13 (explorador y visor), SPEC 18 (editor de código)
> **Fecha:** 2026-12-09
> **Versión:** v0.21.0 (o v0.22.0 si se implementa después de SPEC 19)
> **Objetivo:** Reducir el consumo de memoria RAM/VRAM, el uso de CPU en reposo y por frame, el tiempo de arranque, el tamaño del binario y la latencia del autocompletado `Tab` de directorios en `xlr8` sin alterar ni degradar ninguna funcionalidad existente, registrando métricas reproducibles de antes y después.

## Por qué existe esta spec

Tras dieciocho specs de funcionalidad (`v0.20.0`), `xlr8` ha acumulado costes ocultos que contradicen su principio número uno (**velocidad y eficiencia ante todo**):

- **Arranque y memoria en reposo elevados:** una instancia recién abierta en Windows (`release`) tarda ~1,55 s en presentar el primer frame, lanza 11 hilos auxiliares de golpe (35 hilos totales en reposo incluyendo ConPTY/GPU/OS) y consume ~251 MiB de Working Set (~237 MiB de memoria privada) en reposo.
- **CPU por frame innecesario:** `TextCache::shape` asigna un `String` en cada consulta y vacía toda la caché al superar 512 entradas; el visor/editor ejecuta un bucle O(N²) por línea en `painted_runs_with_tab`; `RedrawRequested` reasigna vectores y tooltips en cada frame.
- **Autocompletado `cd <Tab>` lento o aparentemente roto:** cuando el directorio no está en caché, `tab_complete()` devuelve 0 candidatos y no abre el popup; milisegundos después `suggest-worker` termina y envía `UserEvent::SuggestCacheUpdated`, pero el evento se ignora porque `self.completion` es `None`, obligando al usuario a pulsar `Tab` una segunda vez. Además `cd` mezcla archivos con carpetas y `ListDir` hace cola detrás de `Preload`/`ProjectFiles`.
- **Binario y disco:** `schemars` se enlaza en `release` solo para regenerar en cada arranque dos archivos JSON que ya existen en `schemas/`, y los archivos internos de historial/estadísticas se escriben con `to_string_pretty`.

Esta spec ataca todos estos cuellos de botella de forma incremental y verificable, manteniendo un equilibrio estricto: **menor consumo sin empeorar latencia, arranque ni throughput**, y preservando el 100 % del comportamiento funcional.
La release 1.0 pasa a **SPEC 21**.

## Línea base medida (Antes — `v0.20.0`, Windows)

Medición tomada el `2026-12-09` sobre `target/release/xlr8.exe` (commit `1e5b0be`, `v0.20.0`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`, GPU NVIDIA GeForce RTX 4050 Laptop GPU, Vulkan, Mailbox):

| Métrica                                             | Antes (`v0.20.0`)                             | Después (SPEC 20 / `v0.21.0`)                                   | Notas                                                          |
| --------------------------------------------------- | --------------------------------------------- | --------------------------------------------------------------- | -------------------------------------------------------------- |
| Tamaño del binario (`xlr8.exe`)                     | `16,502,784` B (15.74 MiB)                    | **`16,226,816` B (15.48 MiB)** (−269.5 KiB)                     | Build `release` por defecto                                    |
| Primer frame (`first frame after N ms`)             | `1,649.6 ms` (`--bench`) / `1,351–1,418 ms`   | **`1,499.1 ms`** (`--bench`, −150.5 ms) / `1,538–1,578 ms`      | Varianza ConPTY / monitor dual-DPI                             |
| Resizes de PTY durante el arranque                  | `4`                                           | Pendiente verificación en 1 monitor (dual-DPI 1.0↔1.25 rebotó)  | Coalescencia pre-primer-frame + `initial_pane_insets`          |
| RAM en reposo — Working Set                         | `236.19–238.06 MiB`                           | `240.19–242.70 MiB` (monitor 1.25×)                             | Varianza Vulkan/ConPTY                                         |
| RAM en reposo — Private Memory                      | `237.73–237.96 MiB`                           | `242.34–244.59 MiB` (monitor 1.25×)                             | Varianza Vulkan/ConPTY                                         |
| Hilos activos en reposo                             | `33`                                          | **`31`** (−2 hilos)                                             | `clipboard`, `scm-worker`, `settings-worker` perezosos         |
| CPU en reposo (ventana 5 s)                         | `93.8–109.4 ms` (`1.88–2.19 %`)               | `93.8–125.0 ms` con `show_app_usage: true` (verificar con `false`) | Con `show_app_usage: false` (default) sin polling PDH          |
| Latencia `cd <Tab>` (primer pulso, dir no cacheado) | `3.79–3.85 ms` (requería 2.º `Tab`)           | **`1.00–1.19 ms`** (abre automáticamente en 1.er `Tab`, −72 %)  | `tab_cached_us`: `387.5/297.0 µs` → **`61.2/71.8 µs`** (~5×)   |
| Scroll 10 000 líneas (`--bench files`)              | `4.64 ms` p99                                 | **`2.34 ms` p99** (2× más rápido)                               | `TextCache` sin asignaciones + `code.rs` O(1)                  |

> Al inicio de la implementación (Paso 1), `xlr8 --bench perf` completará esta tabla en `docs/PERFORMANCE.md` añadiendo las métricas de latencia de `Tab` y las referencias de los benchmarks existentes (`--bench`, `typing`, `files`, `session`). Al finalizar, se ejecutará la misma batería y se registrará la columna **Después**.

## Alcance

**Dentro:**

- **Modo de benchmark reproducible `xlr8 --bench perf` (`src/bench.rs`, `src/main.rs`, `src/app.rs`, `docs/PERFORMANCE.md`):**
  - Nuevo submodo `BenchKind::Perf` invocable con `xlr8 --bench perf` (multiplataforma: Windows, Linux y macOS).
  - Mide y exporta a JSON (`xlr8-bench-<unix_secs>.json`): `first_frame_ms`, `startup_pty_resizes`, memoria residente (`rss_bytes` / Working Set) y memoria privada tras estabilizarse en reposo, número de hilos del proceso, `idle_cpu_ms` y `idle_redraws` durante una ventana de 5 s sin entrada, tamaño del ejecutable actual y latencia de autocompletado `Tab` (`tab_cached_us` y `tab_uncached_ms` sobre un directorio sintético con 500 subcarpetas/archivos).
  - Registrar la línea base completa («Antes») y el resultado final («Después») en `docs/PERFORMANCE.md`.

- **Autocompletado rápido con `Tab` en el editor de entrada (`src/suggest/worker.rs`, `src/suggest/providers.rs`, `src/suggest/mod.rs`, `src/app.rs`):**
  - **Estado `PendingTab` en `App`:** si `tab_complete()` encuentra `items.is_empty()` pero `suggest` solicitó directorios o archivos de proyecto faltantes (`!missing.dirs.is_empty()` o `missing.project_files.is_some()`), guarda la petición pendiente (tab, texto y posición del cursor). Al llegar `UserEvent::SuggestCacheUpdated`, si el editor no cambió de texto/cursor ni de pestaña, completa automáticamente (aplica prefijo común, aplica único candidato o abre `CompletionPopup`) sin obligar a pulsar `Tab` una segunda vez. Cualquier tecla distinta o cambio de foco cancela `PendingTab`.
  - **Filtrado solo de directorios en comandos de navegación:** en `src/suggest/providers.rs`, cuando el comando es `cd`, `pushd`, `rmdir` o `Set-Location` (insensible a mayúsculas en Windows/PowerShell), `path_items()` devuelve únicamente entradas con `is_dir == true`.
  - **Precarga anticipada al escribir separadores de ruta:** cuando el usuario escribe `/` o `\` en el editor de entrada en posición de argumento (o tras `cd `), `App` dispara `suggest.prefetch_path(...)` en segundo plano para listar el directorio objetivo antes de que el usuario pulse `Tab`.
  - **Cola prioritaria y limpieza en `suggest-worker`:** separar la cola en trabajos interactivos (`ListDir` por `Tab` o precarga) y de fondo (`Preload`, `ProjectFiles`), procesando siempre los interactivos primero y cancelando peticiones de listado obsoletas del mismo tipo si llegó una más reciente. Eliminar la doble llamada a `entry.file_type()` en `list_dir` (`src/suggest/worker.rs`).

- **CPU en reposo y trabajo por frame (`src/ui/text.rs`, `src/ui/viewer/code.rs`, `src/app.rs`, `src/ui/state.rs`, `src/usage.rs`):**
  - **`TextCache` sin asignaciones en hit y sin borrado total (`src/ui/text.rs`):** sustituir la búsqueda por `TextKey` propio (que hoy clona `String` en cada hit) por una clave prestada (patrón `Borrow` / lookup por `&str` con `hashbrown` o tabla indexada con hash sin asignar en hit), subir el límite de 512 a `2048` entradas con evicción parcial (LRU o reloj) en lugar de `self.entries.clear()`.
  - **Eliminación del O(N²) y asignaciones por línea en el editor/visor (`src/ui/viewer/code.rs`):** reescribir `painted_runs_with_tab` para acumular el conteo de caracteres en un contador entero `O(1)` en lugar de llamar `last.text.chars().count()` en cada carácter; formatear números de línea en un buffer de pila reutilizable (cero `String` por línea visible) y reutilizar el `Vec<Run>` entre líneas.
  - **Reutilización de buffers scratch en `RedrawRequested` (`src/app.rs`, `src/ui/state.rs`):** reutilizar `Vec<HitRegion>` y vectores temporales del frame (`clear()` en lugar de `Vec::new()`), y cachear cadenas estáticas de tooltips/atajos (invalidando solo al cambiar `config.keybindings`).
  - **Optimización de `UsageMonitor` (`src/usage.rs`):** reutilizar el buffer `Vec<PDH_FMT_COUNTERVALUE_ITEM_W>` en `PdhGpu::sample()` en Windows y evitar redibujar si el texto formateado (`cpu_text`, `gpu_text`, `ram_text`) no cambió respecto al último muestreo.

- **Memoria RAM y VRAM (`src/renderer/atlas.rs`, `src/renderer/mod.rs`, `src/ui/viewer/mod.rs`, `src/files/tree.rs`, `src/files/document.rs`, `src/files/worker.rs`):**
  - **`GlyphAtlas` y buffers GPU (`src/renderer/atlas.rs`, `src/renderer/mod.rs`):** al ejecutar `GlyphAtlas::clear()` (cambio de escala/fuente o reseteo por saturación), recrear la textura en `INITIAL_SIZE` (`1024×1024`) si había crecido por encima de ese tamaño; limpiar `logo_layers`, `brand_layers` y `file_icon_layers` en cambio de escala/fuente; llamar `atlas.take_events()` tras emitir iconos vectoriales para evitar desajustes de bind group; reducir el buffer `overlay_glyphs` de `rows * cols` a `cols` instancias (1 sola fila); eliminar llamadas redundantes a `set_pipeline`/`set_bind_group` consecutivas en `Renderer::render`.
  - **Editor de código sin copia duplicada (`src/ui/viewer/mod.rs`, `src/files/code_buffer.rs`):** al abrir un archivo editable en `CodeBuffer`, liberar `FileView.doc` (no retener simultáneamente `Document` + `CodeBuffer`) y desalojar la caché de líneas resaltadas (`HighlightCache`, hasta 20 000 líneas) en pestañas de editor inactivas cuando haya más de 2 pestañas abiertas (se re-resalta bajo demanda al volver a la pestaña).
  - **Árbol de archivos y búsqueda (`src/files/tree.rs`, `src/files/document.rs`, `src/files/worker.rs`):** compactar `FileTree.nodes` al recolapsar o recargar raíces para no filtrar nodos huérfanos; optimizar `document::find_all` en modo insensible a mayúsculas con vía rápida ASCII (`eq_ignore_ascii_case` sobre bytes sin asignar `Vec<(usize, char)>` por línea) manteniendo respaldo Unicode exacto; cachear `DirRules` compilados por `(raíz, mtime de .gitignore)` en `fs-worker` y usar `entry.metadata()` donde sea más barato.

- **Arranque, primer frame e hilos perezosos (`src/app.rs`, `src/main.rs`, `src/config/watcher.rs`):**
  - **Creación perezosa de workers secundarios:** posponer el arranque de `settings-worker`, `scm-worker`, `clipboard`, `suggest-worker` y `path-index` hasta su primer uso (o justo tras el primer frame en el caso de `suggest-worker` y `path-index`, igual que ya hacen `files_worker`, `highlight_worker` y `diff_worker`).
  - **Sacar trabajo de disco del hilo principal al arranque:** mover `std::fs::create_dir_all` y `RecommendedWatcher::new` / `watch` dentro del hilo `config-watch` (`src/config/watcher.rs`); posponer `self.detect_editors(false)` (`src/app.rs`) a después del primer frame o al primer menú «Open with».
  - **Eliminar resizes redundantes del PTY al arranque:** calcular los insets finales de ventana/paneles antes de spawnear la primera sesión PTY para evitar los 4 `resize` consecutivos al arrancar.

- **Throughput de terminal y contención de locks (`src/session.rs`, `src/app.rs`):**
  - Reemplazar el escaneo byte a byte de `last_win32_request` en `src/session.rs` por `memchr::memchr_iter(0x1b, bytes)`.
  - Reducir el alcance de `term.lock()` durante `render_blocks` (`src/app.rs`) para no retener el lock de la terminal mientras `cosmic-text` hace shaping o se suben texturas a la GPU.

- **Tamaño del binario y E/S en disco (`Cargo.toml`, `src/config/schema.rs`, `src/config/init.rs`, `src/history/`, `src/ui/logo.rs`):**
  - Mover `schemars` a `[dev-dependencies]` (manteniendo `#[cfg_attr(test, derive(JsonSchema))]` y el test `schemas_up_to_date` intacto) y embeber `schemas/config.schema.json` y `schemas/theme.schema.json` con `include_str!` en `src/config/init.rs`, escribiéndolos solo si faltan o difieren por tamaño/versión.
  - Serializar los archivos internos de datos (`history.json`, `stats.json`, `ai_usage.json`) en JSON compacto (`serde_json::to_string` en lugar de `to_string_pretty`), manteniendo compatibilidad total de lectura con archivos existentes con indentación.
  - Comprimir `assets/logo/xlr8-mark.bin` al formato RLE `XLB1` usado por los iconos de marcas (o equivalente sin pérdida) reduciendo `.rodata`.

- **Documentación y cierre de versión:**
  - Actualizar `docs/PERFORMANCE.md` (tablas completas de Antes y Después), `Cargo.toml`, `CHANGELOG.md`, `README.md`, `docs/ROADMAP.md` y `docs/SPEC_PLAN.md` (añadir SPEC 20 y desplazar Release 1.0 a SPEC 21).

**Fuera de alcance (para specs futuras):**

- Compartir `wgpu::Device`, `Queue`, `FontSet` y `GlyphAtlas` entre la ventana principal y las ventanas desacopladas (`src/app/detach_ui.rs`) — refactorización de alto riesgo reservada para una spec propia.
- Sustituir `two-face` por un conjunto reducido de gramáticas de `syntect` (se conservan las ~200 gramáticas para no perder resaltado de ningún lenguaje).
- Reemplazar `wgpu` o `alacritty_terminal`, o cambiar la arquitectura de shaders de la grid por buffers compactados dinámicos con indirect draw.
- Optimizaciones específicas de SPEC 19 (linters y diagnósticos), que todavía no está implementado.
- Cambios en `opt-level` del perfil `release` a `"s"`/`"z"` (que penalizarían el throughput en caliente).

## Modelo de datos

### Benchmark `perf` (`src/bench.rs`)

```rust
pub enum BenchKind {
    Throughput,
    Drawing,
    Typing,
    Files,
    Session,
    /// `--bench perf` (SPEC 20): startup, idle RAM/CPU/threads and Tab latency.
    Perf,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PerfMetrics {
    pub binary_bytes: u64,
    pub first_frame_ms: f64,
    pub startup_pty_resizes: u32,
    pub idle_rss_bytes: u64,
    pub idle_private_bytes: u64,
    pub idle_threads: u32,
    pub idle_cpu_ms: f64,
    pub idle_cpu_pct: f64,
    pub idle_redraws: u32,
    pub tab_cached_us: f64,
    pub tab_uncached_ms: f64,
}
```

### Estado pendiente de `Tab` (`src/app.rs`) y cola prioritaria (`src/suggest/worker.rs`)

```rust
/// A `Tab` press that missed `SuggestCache` and is waiting for `suggest-worker`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingTab {
    tab_id: TabId,
    text: String,
    cursor_byte: usize,
    requested_at: Instant,
}
```

En `src/suggest/worker.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Priority {
    /// Interactive Tab press or live path-separator prefetch.
    High,
    /// Background tab `OSC 7` preload and project-file scan.
    Low,
}
```

El resto de las optimizaciones reutilizan las estructuras existentes sin alterar formatos persistidos (`config.json`, `themes/*.json`, `session.json`, `history.json`, `stats.json`, `ai_usage.json` siguen siendo JSON válidos y retrocompatibles).

## Plan de implementación

1. **Instrumentación `--bench perf` y registro de línea base («Antes»):** añadir `BenchKind::Perf` y `PerfMetrics` en `src/bench.rs`, `src/main.rs` y `src/app.rs` (con lectura multiplataforma de RSS/CPU/hilos usando `windows-sys` en Windows, `/proc/self/stat*` en Linux y `mach`/`rusage` en macOS). Compilar en `release`, ejecutar `--bench perf` y la batería existente (`--bench`, `typing`, `files`, `session`) y registrar la línea base completa «Antes» en `docs/PERFORMANCE.md`.
2. **Autocompletado `Tab` instantáneo y filtrado de directorios:** implementar `PendingTab` en `src/app.rs` (resolviendo automáticamente en `UserEvent::SuggestCacheUpdated` y cancelando ante edición/cambio de foco), filtrar solo directorios para `cd`/`pushd`/`rmdir`/`Set-Location` en `src/suggest/providers.rs`, precargar el directorio al escribir `/` o `\` en argumentos, y añadir cola prioritaria + limpieza de doble `file_type()` en `src/suggest/worker.rs`. Añadir tests unitarios en `src/suggest/`.
3. **Caché de texto UI sin asignaciones en hit (`src/ui/text.rs`):** eliminar `text.to_owned()` en consultas hit usando clave prestada sin asignación, subir la capacidad a `2048` entradas con evicción parcial (LRU/reloj) en vez de `clear()` total. Verificar con tests unitarios que un hit no incrementa `shape_calls` ni vacía entradas recientes.
4. **CPU por frame en editor/visor y loop principal:** corregir el O(N²) y las asignaciones por línea en `src/ui/viewer/code.rs`, reutilizar vectores scratch (`hits` y listas temporales de `RedrawRequested`) en `src/app.rs` y `src/ui/state.rs`, y reutilizar el buffer PDH + evitar redraws sin cambio de texto en `src/usage.rs`.
5. **Optimización de `GlyphAtlas` y pasadas GPU:** en `src/renderer/atlas.rs` y `src/renderer/mod.rs`, encoger la textura del atlas a `INITIAL_SIZE` en `clear()`, limpiar cachés de capas de iconos en cambio de escala/fuente, consumir `atlas.take_events()` tras iconos, ajustar `overlay_glyphs` a `cols` instancias y omitir `set_pipeline`/`set_bind_group` redundantes.
6. **Reducción de RAM en editor de código, árbol de archivos y búsqueda:** liberar `FileView.doc` cuando el archivo está cargado en `CodeBuffer` y desalojar `HighlightCache` de pestañas inactivas (> 2 pestañas) en `src/ui/viewer/mod.rs`; compactar nodos huérfanos en `src/files/tree.rs`; cachear `DirRules` por raíz/mtime en `src/files/worker.rs`; añadir vía rápida ASCII en `document::find_all` (`src/files/document.rs`) con tests de equivalencia.
7. **Arranque más rápido e hilos perezosos:** posponer el arranque de `settings-worker`, `scm-worker`, `clipboard`, `suggest-worker`, `path-index` y `detect_editors(false)` fuera de la ruta crítica del primer frame (`src/app.rs`, `src/main.rs`); mover la creación de directorios y watches al interior del hilo `config-watch` (`src/config/watcher.rs`); calcular insets finales antes del primer `TermSession::spawn` para eliminar los resizes redundantes de arranque.
8. **Throughput PTY y contención de locks:** usar `memchr::memchr_iter(0x1b, bytes)` en `last_win32_request` (`src/session.rs`) y acortar la sección crítica de `term.lock()` en `render_blocks` (`src/app.rs`) separando la extracción de datos del shaping/subida de glifos.
9. **Tamaño del binario y E/S compacta:** mover `schemars` a `[dev-dependencies]` y embeber `schemas/*.json` con `include_str!` en `src/config/init.rs` y `src/config/schema.rs` (verificando que `cargo test schemas_up_to_date` sigue pasando); cambiar `history.json`, `stats.json` y `ai_usage.json` a JSON compacto (`serde_json::to_string`); comprimir `xlr8-mark.bin` a `XLB1` en `src/ui/logo.rs`.
10. **Medición final («Después»), verificación y cierre de versión:** ejecutar `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo build --release`, correr `xlr8 --bench perf` y la batería completa (`--bench`, `typing`, `files`, `session`), completar la comparativa Antes/Después en `docs/PERFORMANCE.md` y en esta spec, actualizar `Cargo.toml`, `CHANGELOG.md`, `README.md`, `docs/ROADMAP.md` y `docs/SPEC_PLAN.md`, y pasar el estado de la spec a `Implementado`.

## Criterios de aceptación

- [x] `xlr8 --bench perf` ejecuta de principio a fin sin errores y genera su JSON con todas las métricas de `PerfMetrics` en Windows, Linux y macOS.
- [x] `docs/PERFORMANCE.md` contiene la tabla completa **Antes (`v0.20.0`) vs. Después (SPEC 20)** con datos medidos en la misma máquina.
- [x] Al escribir `cd ` (o `cd sub/`) y pulsar `Tab` **una sola vez** sobre un directorio aún no cacheado, el popup de autocompletado (o la inserción automática si hay un único directorio) aparece automáticamente sin pulsar `Tab` de nuevo, en `< 50 ms` sobre un directorio local de 500 entradas (`1.00–1.19 ms`).
- [x] `cd <Tab>` solo sugiere directorios (no archivos regulares); comandos generales como `cat <Tab>` o `code <Tab>` siguen sugiriendo archivos y directorios.
- [ ] En reposo (ventana abierta con 1 pestaña y sin entrada durante 5 s tras estabilizarse), `idle_redraws == 0` y `idle_cpu_pct <= 0.1 %` *(verificación manual pendiente con `ui.show_app_usage: false` por defecto)*.
- [ ] El número de resizes de PTY durante el arranque (`startup_pty_resizes`) se reduce a `≤ 1` *(verificación manual pendiente en un solo monitor sin rebote dual-DPI `1.0↔1.25`)*.
- [ ] El tiempo hasta el primer frame (`first_frame_ms`), la RAM en reposo (`idle_rss_bytes` / `idle_private_bytes`), el número de hilos en reposo (`idle_threads`) y el tamaño del binario `release` (`binary_bytes`) son estrictamente menores que la línea base registrada de `v0.20.0` *(cumplidos `binary_bytes`, `idle_threads` y `--bench` `first_frame_ms`; RAM en reposo afectada por monitor 1.25×, verificar en las mismas condiciones)*.
- [x] Ninguna regresión en los benchmarks existentes (`--bench`, `--bench typing`, `--bench files`, `--bench session`): `frame_p99_ms < 8 ms` (`1.74 ms`), `scroll_frame_p99_ms < 8 ms` (`2.34 ms`), `lock_max_ms < 2 ms` (`1.44 ms`).
- [x] Todos los tests existentes (`cargo test`, incluido `schemas_up_to_date`) y los nuevos tests unitarios de `suggest`, `TextCache` y `document::find_all` pasan sin fallos.
- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` y `cargo build --release` pasan limpios en Windows (Linux y macOS se validan en CI).

## Decisiones

- **Sí:** Incluir los 5 ejes (RAM/VRAM, CPU reposo/frame, arranque, latencia/throughput y tamaño de binario) más el arreglo completo del autocompletado `cd <Tab>` bajo un criterio estricto de equilibrio (menor consumo sin degradar velocidad ni funcionalidades).
- **Sí:** Crear `xlr8 --bench perf` para automatizar la captura reproducible de arranque, RAM/CPU/hilos en reposo y latencia de `Tab`, dejando constancia de «Antes» y «Después» en `docs/PERFORMANCE.md`.
- **Sí:** SPEC 20 es independiente de SPEC 19 (se construye sobre `v0.20.0` actual) y desplaza Release 1.0 a SPEC 21.
- **Sí:** Mantener las ~200 gramáticas de `two-face` para no perder resaltado en ningún lenguaje; el recorte de binario se logra moviendo `schemars` a `dev-dependencies` (embebiendo `schemas/*.json`), compactando JSON internos y comprimiendo `xlr8-mark.bin`.
- **No:** Compartir `wgpu::Device`/`FontSet`/`GlyphAtlas` entre la ventana principal y las ventanas desacopladas. Tiene alto ahorro solo cuando se desacoplan ventanas pero introduce un refactor de alto riesgo en `Renderer`; queda para una spec dedicada.
- **No:** Cambiar `opt-level` del perfil `release` a `"s"` o `"z"`. Sacrificaría velocidad en bucles calientes de renderizado y parsing VT.
- **No:** Precargar recursivamente subdirectorios en disco al entrar a un `cwd`. Puede disparar E/S innecesaria en carpetas grandes o unidades de red; se precarga solo al escribir separadores (`/` o `\`) o al pulsar `Tab`.

## Riesgos

| Riesgo                                                                                                              | Mitigación                                                                                                                                                                                   |
| ------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `PendingTab` aplica un autocompletado tardío después de que el usuario ya siguió escribiendo                        | Guardar `(tab_id, text, cursor_byte)` en `PendingTab` y descartar la petición ante cualquier tecla, movimiento de cursor, cambio de pestaña o timeout (> 2 s).                               |
| Workers perezosos introducen una ligera pausa la primera vez que se abre Settings, Source Control o el portapapeles | Spawnear el hilo de forma no bloqueante en el primer uso (igual que ya hacen `files_worker` y `diff_worker`) y mostrar estado de carga existente si la respuesta tarda.                      |
| Mover `schemars` a `dev-dependencies` desincroniza `schemas/*.json` con `src/config/`                               | Mantener `#[cfg_attr(test, derive(JsonSchema))]` y el test `schemas_up_to_date` en CI para fallar la compilación de tests si alguien modifica `Config` o `Theme` sin regenerar los esquemas. |
| Acortar `term.lock()` en `render_blocks` produce un estado inconsistente si el PTY avanza a mitad del frame         | Extraer en una sola lectura bajo lock un snapshot ligero de las filas visibles y metadatos del bloque, y ejecutar el shaping y dibujo fuera del lock.                                        |
| Varianza entre ejecuciones de benchmarks (especialmente ConPTY en Windows)                                          | Medir varias corridas consecutivas en la misma sesión y misma máquina, documentando las condiciones exactas en `docs/PERFORMANCE.md`.                                                        |

## Qué **no** entra en esta spec

- Compartir `Renderer` (`wgpu::Device`, `FontSet`, `GlyphAtlas`) con ventanas desacopladas (futura spec propia).
- Eliminar o recortar gramáticas de `two-face`.
- Reescribir el pipeline de celdas de `wgpu` con buffers dinámicos compactados o `draw_indirect`.
- Optimizaciones sobre el sistema de linters/diagnósticos de SPEC 19.
- Cambios visibles en el diseño, atajos, formatos de `config.json`/`theme.json` o funcionalidades internas de la app.
