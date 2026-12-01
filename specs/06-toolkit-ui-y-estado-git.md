# SPEC 06 — Toolkit de UI, barra superior y estado de git

> **Estado:** Implementado (v0.7.0)
> **Depende de:** SPEC 04, SPEC 05
> **Fecha:** 2026-12-01
> **Objetivo:** Construir el toolkit propio de UI sobre `wgpu` y `cosmic-text`, y dibujar el cromo de la ventana: barra superior, barra de estado con información de git en segundo plano y notificaciones toast.

## Por qué existe esta spec

Hoy xlr8 solo dibuja la grid de celdas de la terminal y una fila overlay monoespaciada (SPEC 02 y 03). Las specs siguientes — pestañas y menú lateral (SPEC 07), bloques (SPEC 08), ajustes (SPEC 10), explorador y visor de código (SPEC 11) — necesitan primitivas de UI propias, rápidas y temables sin depender de frameworks externos como `egui` o `iced`.

Esta spec añade ese toolkit en la misma pasada de `wgpu` reutilizando el motor de fuentes y atlas de SPEC 02 (`cosmic-text` + `swash` + `GlyphAtlas`), activa por primera vez `ui_scale` y todos los tokens `ui.*` de SPEC 04, migra los avisos de configuración a toasts y consume `cwd` y `CommandLogChanged` de SPEC 05 para mostrar el estado de git sin bloquear nunca el render.

Prioridad de xlr8: la UI dibuja en un único pipeline SDF instanciado + el atlas de glifos compartido, las animaciones solo piden redraw mientras están activas, git nunca corre en el hilo de UI ni hace polling, y el `frame_p99_ms` de `--bench` (con las barras visibles) se mantiene dentro del presupuesto de SPEC 02.

## Alcance

**Dentro:**

- **Primitivas de UI en `wgpu`** (`src/ui/primitives.rs`, `src/renderer/shaders/ui_rect.wgsl`, `src/renderer/shaders/ui_glyph.wgsl`):
  - **Rectángulos SDF instanciados** en un solo pipeline (`ui_rect.wgsl`): posición y tamaño en píxeles físicos, radio de esquina (uniforme o por esquina), color de relleno, borde (grosor y color), sombra suave (radio de blur, desplazamiento y color) y rectángulo de recorte (_scissor_/clip en shader para evitar cambios de estado). Soporta también líneas y separadores de 1 px (rectángulo sin radio ni sombra).
  - **Glifos de UI instanciados** (`ui_glyph.wgsl`): reutiliza el `GlyphAtlas` (`R8Unorm`) de SPEC 02 con posicionado libre en píxeles físicos (sin acoplar a la rejilla de celdas de la terminal) y recorte por clip rect.
  - **Texto de UI** (`src/ui/text.rs`): usa `cosmic-text` + `swash` y el mismo `GlyphAtlas` de `Renderer`. Por defecto usa la fuente sans-serif del sistema (`Family::SansSerif`) y permite estilo monoespaciado (la fuente configurada del usuario) para rutas/métricas cuando convenga. Cada texto se modela en un `cosmic_text::Buffer` cacheado por `(texto, familia, tamaño_px, peso, max_width)` y solo se re-modela cuando cambia la entrada o `ui_scale`/DPI; truncado con elipsis (`…`) cuando supera `max_width`.
  - **Iconos** (`src/ui/icons.rs`, `assets/icons/lucide-subset.ttf`): fuente TTF de **Lucide** (licencia ISC, aviso en `assets/icons/LICENSE.md`) subseteada solo a los glifos usados en xlr8 (~20–30 iconos: terminal, perfiles, carpeta, globo/navegador, ajustes, rama de git, flechas ahead/behind, cierre, aviso/error/info, etc.), embebida con `include_bytes!` y cargada en el `FontSystem` de `cosmic-text`. Se rasteriza en el mismo `GlyphAtlas` a cualquier `ui_scale` y DPI.

- **Layout, interacción y animaciones** (`src/ui/layout.rs`, `src/ui/state.rs`, `src/ui/anim.rs`):
  - **Layout simple inmediato:** filas (`Row`), columnas (`Column`), `Padding`, `gap`, alineación (`Start`, `Center`, `End`), `Spacer` flexible y medición previa de texto/iconos. Sin árbol retenido ni motor de restricciones pesado.
  - **Hit-testing e interacción:** cada elemento interactivo registra un `HitRegion { id, rect, cursor, tooltip, enabled }`. Gestión de estados `Hovered`, `Pressed`, `Focused` y `Disabled` en `UiState`. Cambio automático del icono del cursor del ratón (`CursorIcon::Default`, `Pointer`, `Text`) en `winit`.
  - **Tooltips:** al mantener el puntero sobre un elemento con tooltip durante 400 ms (`ControlFlow::WaitUntil`), aparece un recuadro flotante (`surface_elevated`, borde `border`, sombra suave, texto `foreground`) ajustado dentro de los límites de la ventana; desaparece al mover fuera o pulsar.
  - **Animaciones mínimas:** transiciones suaves de color en hover (120 ms) y aparición/desaparición de toasts y tooltips (150 ms, curva ease-out). `UiState::next_frame_at()` devuelve `Some(Instant)` solo mientras hay animaciones activas o un tooltip/toast pendiente; en reposo devuelve `None` (0 % CPU, 0 frames).
  - **Temado y escala en caliente:** todas las medidas lógicas se multiplican por `config.ui_scale * window.scale_factor()`. Cambiar `theme` o `ui_scale` en `config.json` actualiza colores, fuentes de UI, métricas de barras y el área del grid en caliente, sin reiniciar.

- **Integración con el viewport del terminal** (`src/renderer/mod.rs`, `src/app.rs`, `src/pointer.rs`):
  - El área del grid descuenta la altura de la barra superior (`top_inset`) y de la barra de estado (`bottom_inset`), manteniendo el `padding` configurado entre las barras y la grid.
  - El hit-testing del puntero traduce coordenadas al grid restando `top_inset`; los clics y hovers sobre las barras o toasts los consume `UiState` y no llegan al PTY ni a la selección del terminal.
  - `xlr8 --bench` renderiza con el cromo completo (barra superior + barra de estado) para verificar que el presupuesto de `frame_p99_ms` de SPEC 02 se cumple con la UI activa.

- **Barra superior** (`src/ui/topbar.rs`):
  - Altura lógica base: 34 px (escalada por `ui_scale`). Fondo `ui.surface` con separador inferior de 1 px en `ui.border`.
  - **Título principal:** prioridad `título OSC 0/2 (si existe y no está vacío)` → `cwd abreviado` → `nombre del perfil activo`. Truncado con elipsis si no cabe.
  - **Botones de acción a la derecha:** iconos de **Archivos** (SPEC 11), **Navegador** y **Ajustes** (SPEC 10), visibles en estado deshabilitado (atenuados, sin efecto al clic) con tooltip descriptivo (p. ej. `"Files — coming soon"`, `"Browser — coming soon"`, `"Settings — coming soon"`).
  - **Integración con el SO:**
    - **macOS:** barra de título transparente integrada (`with_titlebar_transparent(true)` y `with_fullsize_content_view(true)` en `winit`), reservando margen izquierdo (~78 px lógicos) para los botones nativos (traffic lights) y permitiendo arrastrar la ventana desde el espacio libre de la barra superior (`Window::drag_window()`).
    - **Windows y Linux:** se mantiene la barra de título nativa del SO, con la barra superior de xlr8 justo debajo.

- **Barra de estado** (`src/ui/statusbar.rs`):
  - Altura lógica base: 26 px (escalada por `ui_scale`). Fondo `ui.surface` con separador superior de 1 px en `ui.border`.
  - **Izquierda:**
    - **Perfil / shell:** icono según `ShellKind` (o `profile.icon` si coincide con un icono conocido de Lucide) + nombre del perfil activo.
    - **Cwd abreviado:** sustituye el directorio home por `~` y, si excede el ancho disponible, acorta segmentos intermedios a su inicial (p. ej. `~/d/xlr8`) preservando siempre el último segmento; tooltip con la ruta completa.
  - **Derecha (bloque de git — se oculta completamente fuera de un repo o si `git` no está en `PATH`):**
    - Icono de rama + nombre de la rama actual (o hash corto `@a1b2c3d` en detached HEAD, o estado especial como `rebase`/`merge`).
    - **Ahead / behind:** `↑N` / `↓M` respecto al upstream (solo se muestran los > 0).
    - **Marca de cambios sin commitear:** indicador visual (`•` en `ui.warning`) cuando hay cambios staged, unstaged o archivos untracked.
    - **Diff respecto a HEAD:** `+N` en `ui.git_added` y `−M` en `ui.git_deleted` (solo se muestran si > 0).

- **Worker de git** (`src/git.rs`):
  - Hilo dedicado `git-worker` que recibe peticiones de consulta por un canal (`mpsc`) y responde por `EventLoopProxy<UserEvent>` con `UserEvent::GitStatusUpdated`.
  - **Backend:** CLI de `git` (`git status --porcelain=v2 --branch` para rama/detached/upstream/ahead-behind/dirty y `git diff --numstat HEAD` para `+N −M` staged + unstaged frente a HEAD; en un repo sin commits aún, fallback a `git diff --cached --numstat`). Se ejecuta con `GIT_OPTIONAL_LOCKS=0` para no bloquear operaciones de git del usuario y con `CREATE_NO_WINDOW` en Windows para no parpadear consolas.
  - **Disparadores (sin polling continuo):**
    1. Arranque inicial (con el cwd del perfil).
    2. Al terminar cada comando (`OSC 133;D` vía `CommandLogChanged`).
    3. Al cambiar el cwd (`OSC 7` vía `CommandLogChanged`).
    4. Al recuperar el foco de la ventana (`WindowEvent::Focused(true)`).
  - **Debounce, cancelación y timeout:** debounce de 150 ms tras el último disparador; cada petición lleva una generación (`u64`) y si llega una nueva mientras corre una vieja, el resultado obsoleto se descarta; timeout de 2 s por subproceso (se mata el proceso si excede el tiempo y se conserva el último estado válido o se oculta con `log::debug`).

- **Notificaciones toast** (`src/ui/toast.rs`):
  - Pila vertical de hasta 4 toasts en la esquina inferior derecha, flotando por encima de la barra de estado (con margen de 12 px lógicos).
  - Tipos: `Info` (`ui.accent`), `Warning` (`ui.warning`) y `Error` (`ui.error`), cada uno con su icono, mensaje (máximo 2 líneas con truncado) y botón `×` de cierre manual.
  - Auto-cierre a los 5 s (pausado mientras el cursor está encima del toast).
  - **Migración desde SPEC 04/05:** los avisos y errores de `config.json`, `themes/*.json` y `--profile <inexistente>` pasan de `Prompt::Notice` en la fila overlay a toasts. La fila overlay de SPEC 03 queda reservada exclusivamente para la barra de búsqueda interactiva y el aviso de pegado multilínea.

- **Documentación y cierre:**
  - `assets/icons/LICENSE.md` con la licencia ISC de Lucide y las instrucciones/script para regenerar el subset TTF.
  - Actualizar `README.md` (con capturas de la nueva interfaz), `CHANGELOG.md` (`0.7.0`), `docs/ROADMAP.md` y `docs/PERFORMANCE.md` (bench con UI activa).

**Fuera de alcance (para specs futuras):**

- Pestañas, botón `+`, selector de perfiles y menú lateral (SPEC 07).
- Bloques de comandos y editor de entrada propio (SPEC 08).
- Pantalla de ajustes y activación de los botones de Ajustes / Archivos / Navegador (SPEC 10, SPEC 11).
- Primitiva de imágenes RGBA pequeñas (se añade cuando una spec la requiera).
- Decoraciones de ventana personalizadas (`decorations(false)`) en Windows y Linux (a `docs/ROADMAP.md`).
- Opciones en `config.json` para ocultar barra superior o barra de estado (a `docs/ROADMAP.md`).
- Conteo de líneas dentro de archivos untracked en `+N −M`.
- Polling por filesystem (`notify`) sobre `.git/` mientras la ventana está sin cambios de comandos ni foco.

## Modelo de datos

Módulos nuevos `src/ui/` y `src/git.rs`, shaders nuevos en `src/renderer/shaders/`, y cambios en `src/renderer/mod.rs`, `src/app.rs`, `src/event.rs` y `src/pointer.rs`:

```rust
// src/ui/primitives.rs
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct RectInstance {
    pub pos: [f32; 2],          // esquina superior izquierda, px físicos
    pub size: [f32; 2],         // ancho y alto, px físicos
    pub color: [f32; 4],        // relleno RGBA sRGB normalizado
    pub border_color: [f32; 4], // borde RGBA
    pub clip: [f32; 4],         // [x, y, w, h] en px físicos
    pub radius: [f32; 4],       // radios [tl, tr, br, bl], px físicos
    pub border_width: f32,      // px físicos
    pub shadow_blur: f32,       // radio de blur, 0 sin sombra
    pub shadow_offset: [f32; 2],
    pub shadow_color: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct UiGlyphInstance {
    pub pos: [f32; 2],          // esquina superior izquierda del glifo, px físicos
    pub size: [f32; 2],         // tamaño en px físicos
    pub uv_min: [f32; 2],       // coordenadas normalizadas en GlyphAtlas
    pub uv_max: [f32; 2],
    pub color: [f32; 4],
    pub clip: [f32; 4],
}

/// Lista de primitivas emitidas para un frame de UI, en orden de pintado (z-order).
pub struct UiDrawList {
    pub rects: Vec<RectInstance>,
    pub glyphs: Vec<UiGlyphInstance>,
    pub hits: Vec<HitRegion>,
}

// src/ui/layout.rs
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Padding { pub top: f32, pub right: f32, pub bottom: f32, pub left: f32 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align { Start, Center, End }

// src/ui/icons.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Terminal,
    Folder,
    Globe,
    Settings,
    GitBranch,
    ArrowUp,
    ArrowDown,
    Close,
    Info,
    Warning,
    Error,
}

// src/ui/text.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiFont { Sans, Mono, Icon }

pub struct TextCache { /* HashMap<TextKey, ShapedText> con límite LRU simple */ }

// src/ui/state.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WidgetId {
    TopbarAction(TopbarAction),
    StatusCwd,
    StatusGit,
    ToastBody(u64),
    ToastClose(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TopbarAction { Files, Browser, Settings }

#[derive(Debug, Clone)]
pub struct HitRegion {
    pub id: WidgetId,
    pub rect: Rect,
    pub cursor: winit::window::CursorIcon,
    pub tooltip: Option<String>,
    pub enabled: bool,
}

pub struct UiState {
    pub hovered: Option<WidgetId>,
    pub pressed: Option<WidgetId>,
    pub focused: Option<WidgetId>,
    pub hover_since: Option<Instant>,
    pub cursor_pos: Option<[f32; 2]>,
    pub anims: AnimationMap,
    pub toasts: ToastManager,
}

// src/ui/toast.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind { Info, Warning, Error }

pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub created_at: Instant,
    pub expires_at: Instant,
    pub paused: bool,
}

pub struct ToastManager {
    toasts: Vec<Toast>, // máximo 4 visibles
    next_id: u64,
}

// src/git.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitStatus {
    pub branch: String,          // nombre de rama o "@<hash>" en detached HEAD
    pub detached: bool,
    pub ahead: u32,
    pub behind: u32,
    pub dirty: bool,             // staged, unstaged o untracked
    pub added: u32,              // líneas añadidas frente a HEAD
    pub deleted: u32,            // líneas borradas frente a HEAD
}

pub struct GitWorker {
    tx: mpsc::Sender<GitRequest>,
    next_gen: u64,
}
impl GitWorker {
    pub fn spawn(proxy: EventLoopProxy<UserEvent>) -> Self;
    pub fn request(&mut self, cwd: PathBuf);
}

// src/event.rs (añadido a UserEvent)
pub enum UserEvent {
    // … los de SPEC 03, 04 y 05 …
    GitStatusUpdated {
        generation: u64,
        cwd: PathBuf,
        status: Option<GitStatus>, // None = fuera de repo o git no disponible
    },
}
```

Archivos de recursos nuevos:

- `assets/icons/lucide-subset.ttf` — fuente TTF subseteada de Lucide (embebida con `include_bytes!`).
- `assets/icons/LICENSE.md` — licencia ISC de Lucide y lista de glifos incluidos.

## Plan de implementación

1. **Insets del viewport en `Renderer` y `App`:** añadir `ViewportInsets { top, bottom }` (píxeles físicos) al cálculo de `TermSize::from_pixels`, al shader/uniforms de la grid (`Globals` con origen `[x, y]` en lugar de solo `padding`) y a la traducción de coordenadas en `src/pointer.rs`. Sin UI dibujada todavía (`top = 0, bottom = 0`); verificar que todos los tests existentes pasan.
2. **Pipeline de rectángulos SDF (`ui_rect.wgsl`) y glifos libres (`ui_glyph.wgsl`):** crear `src/ui/primitives.rs` y los dos shaders instanciados (esquinas redondeadas con antialiasing SDF, borde, sombra suave y clip rect; glifos muestreando el `GlyphAtlas` existente con clip rect). Integrar una pasada `render_ui(&UiDrawList)` al final del mismo `RenderPass` en `Renderer`. Tests unitarios de empaquetado/layout de instancias `Pod`.
3. **Texto de UI y fuente de iconos (`src/ui/text.rs`, `src/ui/icons.rs`):** añadir `assets/icons/lucide-subset.ttf` y `assets/icons/LICENSE.md`, cargar la fuente en `FontSet::new`, exponer shaping/rasterizado proporcional (`Family::SansSerif`, monoespaciada e iconos) sobre el mismo `GlyphAtlas` y crear `TextCache` con truncado con elipsis. Tests: cache hit sin re-shaping, elipsis cuando `text_width > max_width`, invalidación al cambiar `ui_scale`.
4. **Layout, hit-testing, tooltips y animaciones (`src/ui/layout.rs`, `src/ui/state.rs`, `src/ui/anim.rs`):** implementar helpers de `Row`/`Column`/`Padding`/`Align`, registro de `HitRegion`, gestión de `Hovered`/`Pressed`/`Disabled`, cambio de `CursorIcon`, temporizador de tooltip (400 ms) con ajuste a bordes de ventana, y mapa de animaciones con `next_frame_at()`. Tests unitarios de layout, hit-testing, clamping de tooltip y `next_frame_at() == None` en reposo.
5. **Sistema de toasts (`src/ui/toast.rs`):** implementar `ToastManager` (pila de hasta 4, auto-cierre 5 s, pausa en hover, cierre manual `×`, animación de entrada/salida) y dibujar los toasts sobre la esquina inferior derecha. Migrar los avisos de `config.json`, temas y `--profile <inexistente>` de `Prompt::Notice` a toasts (eliminando `Prompt::Notice` de la fila overlay). Tests unitarios de expiración, pausa en hover y límite de pila.
6. **Barra superior (`src/ui/topbar.rs`) e integración macOS:** dibujar la barra superior (título con prioridad `OSC 0/2 → cwd abreviado → perfil`, botones deshabilitados de Archivos, Navegador y Ajustes con tooltip). En macOS activar `with_titlebar_transparent(true)` y `with_fullsize_content_view(true)`, reservar margen izquierdo para traffic lights y llamar a `window.drag_window()` al pulsar en zona libre. Conectar `top_inset` escalado por `ui_scale * scale_factor`.
7. **Barra de estado (`src/ui/statusbar.rs`) y abreviación de cwd:** dibujar la barra de estado (icono y nombre del perfil, cwd abreviado con `~` y acortamiento de segmentos con tooltip de ruta completa, y bloque de git a la derecha cuando `GitStatus` es `Some`). Conectar `bottom_inset` escalado por `ui_scale * scale_factor`. Tests unitarios de abreviación de rutas (Windows y Unix, home, rutas largas).
8. **Worker de git (`src/git.rs`):** implementar `GitWorker` en hilo dedicado con debounce de 150 ms, cancelación por generación, `GIT_OPTIONAL_LOCKS=0`, `CREATE_NO_WINDOW` en Windows, timeout de 2 s y parsers puros para `git status --porcelain=v2 --branch` y `git diff --numstat HEAD` (con fallback `--cached` sin commits). Conectar disparadores en `App` (arranque, `CommandLogChanged` en `D` y `cwd`, `WindowEvent::Focused(true)`). Tests unitarios de parseo (rama normal, detached HEAD, ahead/behind, dirty, untracked, numstat binario `-\t-`) y test de integración con un repo git temporal real (commit, modificación, archivo untracked, cambio de rama, fuera de repo).
9. **Recarga en caliente de tema y `ui_scale`, y verificación de rendimiento:** asegurar que `App::apply_settings` actualiza `ui_scale` (recalculando `top_inset`, `bottom_inset`, `TextCache`, tamaño de `Term` y PTY) y los colores de UI al instante. Ejecutar `xlr8 --bench` en release con el cromo completo y registrar los resultados en `docs/PERFORMANCE.md`.
10. **Cierre de release (`v0.7.0`):** pasar `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release`; actualizar `Cargo.toml` a `0.7.0`, `CHANGELOG.md` con `## [0.7.0]` y enlaces de comparación, `README.md` (con capturas de la nueva UI), `docs/ROADMAP.md` (06 → Implementado + fuera de alcance) y cambiar el estado de esta spec a `Implementado`.

## Criterios de aceptación

Calidad y rendimiento:

- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan.
- [ ] El CI pasa en `windows-latest`, `ubuntu-latest` y `macos-latest`.
- [x] `xlr8 --bench` en release (con barra superior y barra de estado visibles) mantiene `frame_p99_ms` dentro del presupuesto de SPEC 02 (`4.47 ms` < `8 ms`, registrado en `docs/PERFORMANCE.md`).
- [ ] Con la terminal quieta 30 s (sin animaciones ni toasts activos), el log `debug` registra 0 frames y el uso de CPU en reposo es ~0 %.

Toolkit de UI, tema y escala:

- [x] Rectángulos redondeados con borde y sombra suave (SDF), separadores, texto proporcional/monoespaciado cacheado e iconos Lucide se renderizan en la misma pasada `wgpu` sin artefactos de recorte ni dependencias de frameworks de UI.
- [ ] Cambiar `theme` o `ui_scale` (p. ej. `0.8`, `1.0`, `1.5`) en `config.json` actualiza colores, tamaños de barras, fuentes de UI, iconos y dimensiones del grid en caliente (< 100 ms), sin reiniciar.
- [ ] Hover sobre elementos interactivos cambia el cursor del ratón, anima el estado hover y muestra el tooltip tras 400 ms dentro de los límites de la ventana.
- [ ] Los clics y arrastres sobre la barra superior, la barra de estado y los toasts no generan selección ni envían eventos de ratón al terminal.

Barra superior y barra de estado:

- [ ] La barra superior muestra el título OSC 0/2 cuando existe, el cwd abreviado si no hay título, o el nombre del perfil; los botones de Archivos, Navegador y Ajustes aparecen deshabilitados con tooltip descriptivo.
- [ ] En macOS la barra superior se integra con la barra de título transparente respetando el margen de los traffic lights y permitiendo arrastrar la ventana; en Windows y Linux funciona bajo la barra de título nativa.
- [ ] La barra de estado muestra el icono y nombre del perfil, el cwd abreviado (con `~` y tooltip de ruta completa) y el bloque de git cuando el cwd está dentro de un repositorio.
- [ ] Fuera de un repositorio git (o sin `git` en `PATH`), el bloque de git se oculta limpiamente sin errores ni hueco vacío.

Estado de git:

- [x] Existen tests unitarios del parser (`porcelain=v2` y `numstat`) y un test de integración con un repositorio git temporal real que verifica: rama inicial, cambio de rama, archivo modificado (`+N −M` y marca dirty), commit limpio (desaparecen dirty y `+N −M`), archivo untracked (marca dirty) y directorio fuera de repo (`None`).
- [ ] El estado de git se actualiza automáticamente tras ejecutar comandos (`OSC 133;D`), al cambiar de directorio (`cd`) y al recuperar el foco de la ventana, sin polling continuo.
- [x] Un comando `git` lento o colgado no bloquea el hilo de UI ni el render; se cancela tras 2 s y las consultas obsoletas se descartan.

Toasts:

- [ ] Un error de sintaxis o un campo inválido en `config.json`, un tema inválido o `--profile "No existe"` muestran un toast en la esquina inferior derecha con icono, color de severidad y botón de cierre manual.
- [x] Los toasts se apilan (máximo 4), se cierran automáticamente a los 5 s y pausan el temporizador mientras el puntero está encima.

Documentación y release:

- [x] `assets/icons/LICENSE.md` documenta la licencia ISC de Lucide y los iconos subseteados.
- [x] `Cargo.toml` en `0.7.0`, `CHANGELOG.md` con `## [0.7.0]`, `README.md`, `docs/ROADMAP.md` y `docs/PERFORMANCE.md` actualizados, y esta spec en `Implementado` (capturas en `README.md` pendientes de toma manual).

Verificación automática (2026-12-01, Windows, `v0.7.0`):

- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (`390 passed, 0 failed, 3 ignored`) y `cargo build --release` pasan.
- `xlr8.exe --bench` en release (Vulkan, Mailbox, grid `112×31` con barra superior + barra de estado activas): `frame_mean_ms = 2.04 ms`, `frame_p99_ms = 4.47 ms`, registrado en `docs/PERFORMANCE.md`.
- Pendientes de verificación manual / CI: CI en los tres SO, capturas para `README.md`, comprobación visual interactiva (hover/tooltips, recarga en caliente de `theme`/`ui_scale`, toasts al editar `config.json`, git en vivo tras comandos/`cd`/foco, integración de titlebar transparente en macOS y reposo 30 s en Process Explorer).

## Decisiones

- **Sí:** reutilizar `cosmic-text` + `swash` + `GlyphAtlas` de SPEC 02 para el texto de UI y los iconos, con un shader `ui_glyph.wgsl` de posicionado libre. Cero dependencias nuevas, un solo atlas en GPU y misma pasada de render.
- **No:** añadir `glyphon` aparte para la UI. Duplicaría `FontSystem`, atlas y pipelines cuando el motor de texto de SPEC 02 ya cubre exactamente lo necesario.
- **Sí:** fuente TTF de Lucide (licencia ISC) subseteada y embebida con `include_bytes!`. Pesa unos pocos KiB, se rasteriza nítida a cualquier `ui_scale` y comparte pipeline con el texto de UI.
- **No:** primitiva de imágenes RGBA pequeñas o rasterizado SVG en runtime (`resvg`/`tiny-skia`) en esta spec. Añaden peso y complejidad sin consumidor real todavía; se añadirán cuando una spec las pida.
- **Sí:** CLI de `git` (`git status --porcelain=v2 --branch` + `git diff --numstat HEAD`) en un hilo dedicado con debounce, timeout y cancelación. Cero dependencias pesadas (no engorda binario ni compilación), 100 % compatible con worktrees, submódulos, `.gitconfig` y `fsmonitor`.
- **No:** `gix` (gitoxide). Añade cientos de crates al árbol, alarga los tiempos de compilación y tiene casos borde pendientes en `status`/`diff` frente al CLI oficial.
- **Sí:** barra de título transparente integrada en macOS y barra nativa del SO en Windows y Linux. Evita reimplementar `WM_NCHITTEST`, snap y botones de ventana en tres plataformas dentro de una spec que ya introduce todo el toolkit de UI.
- **No:** `decorations(false)` en Windows y Linux en SPEC 06. Queda para una spec dedicada en `docs/ROADMAP.md`.
- **Sí:** botones de acción de la barra superior (Archivos, Navegador, Ajustes) visibles en estado deshabilitado con tooltip. Validan layout, iconos, hover y tooltips sin ofrecer interacciones falsas.
- **Sí:** prioridad de título `OSC 0/2 → cwd abreviado → perfil`. Respeta títulos de aplicaciones interactivas (vim, ssh, servidores) y garantiza que la barra nunca quede vacía.
- **Sí:** migrar avisos de config/temas/perfil a toasts y dejar la fila overlay solo para búsqueda y aviso de pegado. Cumple el contrato dejado abierto en SPEC 04 sin romper la confirmación interactiva del pegado multilínea.
- **Sí:** sans-serif del sistema (`Family::SansSerif`) para UI y monoespaciada del usuario para métricas/rutas cuando convenga, sin añadir claves nuevas a `config.json`.
- **Sí:** incluir barra superior y barra de estado en `--bench`. El presupuesto de p99 debe cumplirse en el modo real de uso, no en un modo reducido.

## Riesgos

| Riesgo                                                                                                      | Mitigación                                                                                                                                                                                                         |
| ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| El `GlyphAtlas` se llena más rápido al mezclar glifos de terminal, texto de UI e iconos                     | `GlyphAtlas` ya crece dinámicamente hasta `min(8192, max_texture_dimension_2d)` y se limpia con daño completo si llega al límite; `TextCache` evita rasterizar tamaños arbitrarios fuera de los fijos del toolkit. |
| `git status` o `git diff` tarda segundos en monorepos gigantes                                              | Hilo separado con debounce de 150 ms, cancelación por generación y timeout de 2 s que mata el proceso hijo; `GIT_OPTIONAL_LOCKS=0` evita bloquear al usuario.                                                      |
| En Windows, lanzar `git.exe` desde un binario GUI hace parpadear una ventana de consola                     | Aplicar `CREATE_NO_WINDOW` (`0x08000000`) mediante `CommandExt::creation_flags` en `#[cfg(windows)]`.                                                                                                              |
| Repositorio git recién inicializado sin commits (`git diff --numstat HEAD` falla porque `HEAD` no existe)   | Detectar el código de salida / estado sin HEAD en `porcelain=v2` (`# branch.oid (initial)`) y usar `git diff --cached --numstat` como fallback.                                                                    |
| En macOS, el área arrastrable de la barra superior entra en conflicto con clics en botones o traffic lights | Reservar explícitamente el margen izquierdo de los traffic lights y disparar `drag_window()` solo cuando el clic no cae en ninguna `HitRegion` interactiva.                                                        |
| Animaciones de hover o toasts dejan wakeups colgados consumiendo CPU en reposo                              | `UiState::next_frame_at()` devuelve `None` en cuanto `anims` está vacío y no hay tooltips/toasts pendientes; verificado por test unitario y por el criterio de 0 frames en 30 s.                                   |
| Un `ui_scale` extremo (p. ej. `3.0`) en una ventana pequeña deja 0 filas para el grid                       | Mantener el mínimo de 1×1 celda en `TermSize::from_pixels` (como SPEC 02) y acotar la altura combinada de las barras para que nunca exceda la altura de la superficie.                                             |

## Qué **no** está en esta spec

- Pestañas, menú lateral y selector de perfiles en UI (SPEC 07).
- Bloques de comandos y editor de entrada propio (SPEC 08).
- Pantalla de ajustes y activación de los botones de Archivos, Navegador y Ajustes (SPEC 10 y SPEC 11).
- Primitivas de imagen RGBA pequeñas.
- Ventana sin bordes (`decorations(false)`) con botones propios en Windows y Linux.
- Claves en `config.json` para ocultar barra superior o barra de estado.

Cada uno, si llega, va en su propia spec (ver `docs/ROADMAP.md`).
