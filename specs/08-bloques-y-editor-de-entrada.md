# SPEC 08 — Bloques y editor de entrada propio

> **Estado:** Implementado
> **Depende de:** SPEC 05, SPEC 07
> **Fecha:** 2026-12-01
> **Objetivo:** Agrupar la salida de cada comando en bloques navegables sobre la grid existente de `alacritty_terminal` y escribir los comandos en un editor multilínea propio fijo en la parte inferior que cede a modo directo mientras corre un proceso o una TUI.

## Por qué existe esta spec

La seña de identidad de xlr8 es una experiencia de terminal moderna sin renunciar a la velocidad ni a la compatibilidad con herramientas interactivas.
Con los `CommandRecord` de SPEC 05 y el layout multi-sesión de SPEC 07 ya en su sitio, esta spec transforma la interacción diaria: cada comando ejecutado forma un bloque claro con metadatos y acciones rápidas, y la edición de comandos deja de depender de las limitaciones de línea única de PSReadLine o readline para pasar a un editor propio multilínea.

Decisión de producto cerrada: el editor propio de xlr8 controla la línea de comandos en el prompt, pero en cuanto un comando está en ejecución o una aplicación activa pantalla alternativa, modo ratón o protocolo kitty (Claude Code, Codex CLI, `vim`, `htop`), el teclado y el ratón pasan directamente al PTY sin intermediarios.

Prioridad de xlr8: los bloques son vistas sobre la grid y el scrollback de `alacritty_terminal` sin duplicar texto ni celdas en memoria, el coloreado de sintaxis nunca bloquea el hilo de UI, teclear en el editor mantiene la latencia de SPEC 02 y un bloque de 100 000 líneas hace scroll fluido.

## Alcance

**Dentro:**

- **Configuración (`src/config/mod.rs`, `src/config/schema.rs`, `schemas/config.schema.json`):**
  - Nuevas secciones en `config.json` con defaults seguros y recarga en caliente:
    - `"blocks"`: `{ "enabled": true }` (permite volver al modo clásico globalmente).
    - `"editor"`: `{ "submit_on_enter": true, "max_height_lines": 8 }` (`submit_on_enter: true` → `Enter` ejecuta y `Shift+Enter` inserta salto de línea; `false` lo invierte; `max_height_lines` acota el crecimiento vertical antes de activar scroll interno, rango `2..=32`).
  - Regeneración de `schemas/config.schema.json` y tests unitarios de parseo y clamping.
- **Integración con shells en modo bloques (`src/shell/integration.rs`, `assets/shell-integration/`):**
  - Cuando `blocks.enabled` es `true` y el perfil se integra, xlr8 inyecta la variable de entorno `XLR8_BLOCKS=1` (que el script limpia del entorno para no propagarla a hijos).
  - Con `XLR8_BLOCKS=1`, los scripts (`xlr8.ps1`, `xlr8.bash`, `zsh/.zshrc`, `xlr8.fish`) sustituyen el prompt del shell por un prompt mínimo de una sola línea que solo emite las marcas `OSC 133;A`, `OSC 133;B` y `OSC 7`. Así se evitan prompts multilínea o artefactos de redraw de starship/oh-my-posh/PSReadLine.
  - Cuando `blocks.enabled` es `false` (o `XLR8_BLOCKS` no está definido), se conserva intacto el prompt original del usuario como en SPEC 05.
  - Como red de seguridad en el renderer, las regiones entre las marcas `A–B` y `B–C` (prompt y eco del comando) se ocultan siempre en vista de bloques.
- **Vista de bloques y scroll virtual (`src/blocks/mod.rs`, `src/blocks/render.rs`, `src/renderer/grid.rs`):**
  - Cada `CommandRecord` se renderiza como un bloque separado visualmente usando los tokens del tema (`ui.surface`, `ui.surface_elevated`, `ui.border`, `ui.accent`, `ui.text_muted`, `ui.success`, `ui.error`, `ui.warning`).
  - **Cabecera de bloque:** muestra `cwd` abreviado, rama de git (capturada como snapshot desde la caché de `Tab.git_status` al iniciar el comando, coste cero), hora de inicio (`HH:MM:SS`), duración formateada (o tiempo transcurrido mientras corre) e insignia de exit code (verde `ui.success` para `0`, roja `ui.error` para fallo, ámbar `ui.warning` para interrumpido/`130`). Debajo de la cabecera se muestra el texto del comando (o indicador si llegó vacío) y a continuación la salida.
  - **Cabecera fija (sticky):** cuando un bloque activo en el viewport es más alto que la ventana y su cabecera queda por encima del borde superior, se fija una copia sticky en la parte superior del área de bloques hasta que el bloque sale del viewport.
  - **Bloque inicial (banner/MOTD):** si hay salida no vacía previa al primer `OSC 133;C`, se muestra como un bloque inicial sin cabecera de comando.
  - **Selección y navegación:** clic en la cabecera selecciona el bloque (resaltado con borde `ui.accent`). Atajos `prev_block` (`Ctrl+↑` en Windows/Linux, `Cmd+↑` en macOS) y `next_block` (`Ctrl+↓` en Windows/Linux, `Cmd+↓` en macOS) navegan entre bloques haciendo scroll automático para encuadrarlos; configurables en `src/bindings.rs`.
  - **Acciones por bloque** (visibles al hacer hover sobre la cabecera o cuando el bloque está seleccionado):
    - **Copiar comando** al portapapeles (con feedback visual breve o icono check).
    - **Copiar salida** leyendo directamente las `AbsLine` del rango `[output..end)` desde `alacritty_terminal::Term` (sin haber duplicado la salida).
    - **Volver a ejecutar (Re-run):** envía el comando directamente al PTY si el shell está en el prompt; si hay un comando corriendo, muestra un toast informativo sin interrumpir el proceso en curso.
    - **Colapsar / expandir:** alterna la visibilidad de la salida del bloque dejando solo la cabecera y el comando, actualizando las alturas virtuales al instante.
  - **Scroll virtual sin copias (`BlockViewport`):** mantiene un vector de offsets acumulados por bloque (cabecera + líneas visibles, `0` líneas si colapsado). En cada frame localiza los bloques visibles en O(log N) mediante búsqueda binaria y proyecta únicamente las filas `AbsLine` visibles de la grid/scrollback de `alacritty_terminal` al `GridRenderer`, soportando bloques de 100 000 líneas con scroll fluido y coste O(filas visibles).
  - **Desalojo del scrollback:** si `CommandLog::is_evicted` indica que parte o toda la salida de un bloque salió del scrollback, el bloque muestra un banner compacto `"Output truncated (evicted from scrollback)"` en lugar de las líneas perdidas, conservando cabecera, comando y botón de volver a ejecutar.
  - **Resize:** al redimensionar la ventana se recalculan las alturas virtuales del `BlockViewport` y se ajustan los rangos respecto al `history_size` actual.
  - **Selección de texto y búsqueda:** la selección con ratón (drag, doble/triple clic, copiar) y la búsqueda (`Ctrl+Shift+F` / `Cmd+F`) siguen funcionando sobre las líneas proyectadas en vista de bloques.
- **Editor de entrada propio (`src/editor/mod.rs`, `src/editor/highlight.rs`, `src/editor/render.rs`):**
  - Panel fijo en la parte inferior (por encima de la barra de estado), separado por `ui.border` y fondo `ui.surface`, que descuenta su altura dinámica de `ViewportInsets.bottom`.
  - **Prompt propio de xlr8:** línea superior compacta dentro del panel del editor con icono de perfil, `cwd` abreviado y rama de git actual (si existe).
  - **Edición multilínea:** `Enter` ejecuta y `Shift+Enter` inserta salto de línea (invertible con `editor.submit_on_enter: false`). La altura crece automáticamente hasta `editor.max_height_lines` y luego hace scroll vertical interno.
  - **Operaciones de edición:** movimiento por carácter y por palabra (`Ctrl+←/→` en Win/Linux, `Option+←/→` en macOS), borrado por palabra (`Ctrl+Backspace`/`Ctrl+Delete`, `Option+Backspace` en macOS), `Home`/`End` (inicio/fin de línea visual/lógica), selección con teclado (`Shift+flechas`, `Ctrl+A`/`Cmd+A`) y con ratón (clic, arrastre, doble clic por palabra, triple clic por línea), portapapeles (copiar, cortar, pegar multilínea), y pila de deshacer/rehacer (`Ctrl+Z`/`Ctrl+Y` o `Ctrl+Shift+Z`, `Cmd+Z`/`Cmd+Shift+Z` en macOS).
  - **Historial en el editor (`↑`/`↓`):** cuando el cursor está en la primera línea, `↑` recorre hacia atrás el historial de la sesión (derivado de `CommandLog`, deduplicado consecutivamente y preservando el borrador actual si el usuario regresa abajo con `↓`); cuando está en la última línea, `↓` avanza hacia el borrador. Detrás de una interfaz limpia que SPEC 09 conectará al historial persistente.
  - **Coloreado básico sin bloqueo (`src/editor/highlight.rs`):** colorea en tiempo real el primer token de cada comando/pipeline (`ui.success` o color de comando si existe, `ui.error` si no existe), strings entre comillas simples/dobles, flags (`-f`, `--flag`) y operadores (`|`, `&&`, `||`, `;`, `>`, `<`). La comprobación de existencia usa un `CommandIndex` en memoria (`HashSet<String>` O(1), <1 µs por tecla) alimentado en un hilo en segundo plano con los ejecutables del `PATH` (respetando `PATHEXT` en Windows) + builtins por `ShellKind`, más comprobación para rutas explícitas (`./`, `/`, `\`).
  - **Envío al PTY:** al ejecutar, xlr8 escribe el comando al PTY terminado en `\r`. Si el comando contiene saltos de línea y el terminal tiene bracketed paste habilitado (`TermMode::BRACKETED_PASTE`), lo envuelve con `ESC [ 200 ~` … `ESC [ 201 ~` antes del `\r` final; si no, envía el texto multilínea adaptado al shell. Limpia el editor y hace scroll al final para mostrar el bloque nuevo.
  - **Punto de extensión para SPEC 09:** trait `CompletionProvider` (`ghost_text(&EditorSnapshot) -> Option<String>`, `completions(&EditorSnapshot) -> Vec<CompletionItem>`) conectado a un `NullCompletionProvider` en SPEC 08. El renderer del editor ya pinta el ghost text en `ui.text_muted` tras el cursor y expone `cursor_pixel_rect()` para anclar el popup de sugerencias de SPEC 09.
- **Modo directo y transiciones (`src/tabs.rs`, `src/app.rs`):**
  - Máquina de estados `InputMode` por pestaña:
    - `Editor`: sesión integrada, `blocks.enabled == true`, en prompt (`OSC 133;A/B` sin comando `Running`), sin pantalla alternativa ni modo ratón/kitty. Todas las teclas van al `InputEditor` (salvo atajos globales de xlr8).
    - `DirectCommand`: comando corriendo en pantalla principal (`OSC 133;C` sin `D`). El editor se atenúa en estado solo-lectura con indicador `"Running · Ctrl+C"` y botón rápido de interrupción; todas las teclas (incluido `Ctrl+C`, entradas para `sudo`, REPLs o confirmaciones `y/n`) van directamente al PTY.
    - `DirectTui`: pantalla alternativa (`TermMode::ALT_SCREEN`), modo ratón (`TermMode::MOUSE_MODE`) o protocolo kitty keyboard activo (`TermMode::KITTY_KEYBOARD_PROTOCOL`). El editor se oculta por completo devolviendo el 100 % de la altura al viewport nativo de `alacritty_terminal`, y teclado y ratón van directos al PTY como en SPEC 03.
    - `Classic`: shell sin integración (`!is_integrated()`) o `blocks.enabled == false`. Comportamiento clásico intacto sin bloques ni editor.
- **Cierre de release `v0.9.0`:**
  - Verificación de rendimiento (latencia de tecleo en editor ≤ presupuesto de SPEC 02, scroll fluido en bloque de 100 000 líneas) y compatibilidad con `pwsh`, `bash`, `zsh`, `fish`, Claude Code, Codex CLI, `vim` y `htop`.
  - Actualizar `Cargo.toml` (`0.9.0`), `CHANGELOG.md`, `README.md` (con GIF demostrando bloques y editor multilínea), `docs/ROADMAP.md`, `docs/configuration.md`, `docs/shortcuts.md` y `docs/shell-integration.md`.

**Fuera de alcance (para specs futuras):**

- Autocompletado inteligente, motor de sugerencias, popup interactivo e historial persistente multi-sesión (SPEC 09; aquí solo se entrega el trait `CompletionProvider`, el render de ghost text y `cursor_pixel_rect()`).
- Persistir bloques, salidas o estado colapsado entre sesiones al cerrar la app (SPEC 13).
- Re-ejecución con edición previa en un diálogo aparte o edición de comandos ya ejecutados dentro de un bloque.
- Reflow histórico completo de líneas antiguas en la grid de `alacritty_terminal` al cambiar el ancho (se recalculan alturas virtuales y rangos acotados al `history_size` actual).
- Resaltado de sintaxis basado en Tree-sitter o gramáticas completas por lenguaje de shell (aquí se cubre léxico básico: comando existente/inexistente, strings, flags y operadores).

## Modelo de datos

### Configuración (`src/config/mod.rs`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct BlocksConfig {
    /// Enable command blocks and the built-in input editor for integrated shells.
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct EditorConfig {
    /// When true, Enter submits and Shift+Enter inserts a newline; false inverts both.
    pub submit_on_enter: bool,
    /// Maximum visible lines before the editor scrolls internally (clamped to 2..=32).
    #[schemars(range(min = 2, max = 32))]
    pub max_height_lines: usize,
}
```

Se añaden `pub blocks: BlocksConfig` y `pub editor: EditorConfig` a `Config` (defaults: `enabled = true`, `submit_on_enter = true`, `max_height_lines = 8`).

### Modo de entrada y metadatos de bloque (`src/blocks/mod.rs`, `src/shell/record.rs`)

```rust
/// Input routing mode for a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    /// Integrated shell at prompt: own input editor active, block view shown.
    Editor,
    /// Command running on main screen (C without D): editor dimmed, keys go to PTY.
    DirectCommand,
    /// Alt screen, mouse reporting or kitty keyboard active: editor hidden, native grid.
    DirectTui,
    /// Non-integrated shell or blocks disabled: classic terminal mode.
    Classic,
}

/// Identifier of a rendered block (0 = pre-command banner, >0 = CommandRecord::id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u64);

/// Per-block UI metadata not owned by the PTY reader thread.
#[derive(Debug, Clone, Default)]
pub struct BlockMeta {
    pub git_branch: Option<String>,
    pub collapsed: bool,
}

/// Layout entry for one block inside the virtual scroll space (logical px).
#[derive(Debug, Clone, Copy)]
pub struct BlockLayoutEntry {
    pub id: BlockId,
    /// Top Y offset in virtual scroll coordinates (px).
    pub y_start: f32,
    /// Total height of this block (header + command + visible output or eviction banner).
    pub height: f32,
    /// Height of the header + command section.
    pub header_height: f32,
    /// First non-evicted output AbsLine rendered in this block.
    pub first_visible_line: Option<AbsLine>,
    /// Number of output lines currently mapped (0 if collapsed or empty).
    pub visible_line_count: u64,
    /// True if any output lines were evicted from alacritty_terminal's scrollback.
    pub truncated: bool,
}

/// Virtual scroll viewport over blocks (O(log N) lookup by Y offset).
pub struct BlockViewport {
    pub entries: Vec<BlockLayoutEntry>,
    pub total_height: f32,
    /// Scroll offset from top (0.0 = top, max = total_height - viewport_height).
    pub scroll_y: f32,
    /// Stick to bottom as new output arrives; broken when user scrolls up.
    pub pinned_to_bottom: bool,
    pub selected: Option<BlockId>,
    pub meta: HashMap<BlockId, BlockMeta>,
}
```

### Editor de entrada y punto de extensión SPEC 09 (`src/editor/mod.rs`, `src/editor/highlight.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    CommandValid,
    CommandInvalid,
    Flag,
    StringLiteral,
    Operator,
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightSpan {
    pub byte_start: usize,
    pub byte_end: usize,
    pub kind: TokenKind,
}

/// Snapshot passed to completion providers (SPEC 09 extension point).
#[derive(Debug, Clone)]
pub struct EditorSnapshot {
    pub text: String,
    pub cursor_byte: usize,
    pub cwd: Option<PathBuf>,
    pub shell: ShellKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub insert_text: String,
    pub detail: Option<String>,
}

/// Extension contract for SPEC 09 (ghost text + popup suggestions).
pub trait CompletionProvider: Send {
    fn ghost_text(&self, snapshot: &EditorSnapshot) -> Option<String>;
    fn completions(&self, snapshot: &EditorSnapshot) -> Vec<CompletionItem>;
}

pub struct NullCompletionProvider;

/// Async PATH executable index + per-shell builtins for O(1) lookup on UI thread.
pub struct CommandIndex {
    executables: Arc<RwLock<HashSet<String>>>,
}

pub struct InputEditor {
    text: String,
    cursor: usize,             // byte offset, always on char boundary
    anchor: Option<usize>,     // selection start if selecting
    undo_stack: Vec<EditSnapshot>,
    redo_stack: Vec<EditSnapshot>,
    history_cursor: Option<usize>,
    draft_backup: String,
    scroll_line: usize,
    cursor_rect: Rect,         // last rendered cursor rect in physical px (for SPEC 09 popup)
}
```

### Atajos y widgets (`src/bindings.rs`, `src/ui/state.rs`)

- Nuevas acciones en `Action`:
  - `prev_block`: `ctrl+up` (Windows/Linux), `cmd+up` (macOS).
  - `next_block`: `ctrl+down` (Windows/Linux), `cmd+down` (macOS).
- Nuevas variantes en `WidgetId`: `BlockHeader(u64)`, `BlockCopyCmd(u64)`, `BlockCopyOut(u64)`, `BlockRerun(u64)`, `BlockToggleCollapse(u64)`, `InputEditor`, `DirectCancel`.

Convenciones:

- El texto del bloque nunca se copia de la grid: `BlockViewport` solo almacena rangos `AbsLine` y lee las celdas directamente de `Term` durante el render o al ejecutar "Copiar salida".
- Todas las medidas visuales del bloque y editor se definen en píxeles lógicos y se escalan por `effective_scale = ui_scale * window_scale`.
- El `CommandIndex` se construye en un hilo en segundo plano al arrancar (`path-index`) y solo se consulta con un lock de lectura no bloqueante (`try_read`) desde el hilo UI; mientras termina la primera indexación, los tokens se pintan como `Plain` sin bloquear.

## Plan de implementación

1. **Configuración y atajos (`src/config/mod.rs`, `src/config/schema.rs`, `schemas/config.schema.json`, `src/bindings.rs`):** añadir `BlocksConfig` y `EditorConfig` a `Config`, regenerar el esquema JSON, añadir `prev_block` y `next_block` a `Action`/`Keymap` con defaults por plataforma y tests unitarios.
2. **Prompt mínimo en scripts de integración (`src/shell/integration.rs`, `assets/shell-integration/`):** pasar `XLR8_BLOCKS=1` cuando `blocks.enabled` está activo, ajustar `xlr8.ps1`, `xlr8.bash`, `zsh/.zshrc` y `xlr8.fish` para emitir un prompt mínimo (solo marcas A, B y OSC 7) si `XLR8_BLOCKS=1` (limpiando la variable para hijos) y conservar el prompt del usuario si no está activo. Verificar con tests de integración de `src/shell/live_tests.rs`.
3. **Modelo del editor de entrada (`src/editor/mod.rs`):** implementar `InputEditor` puro (sin GPU): inserción/borrado, multilínea, movimiento y borrado por palabra, `Home`/`End`, selección por teclado y ratón, pila undo/redo, portapapeles, navegación de historial con `↑`/`↓` preservando el borrador, formateo de bytes para PTY (con bracketed paste en multilínea) y el trait `CompletionProvider` + `NullCompletionProvider`. Cubrir con tests unitarios exhaustivos.
4. **Coloreado de sintaxis e índice de `PATH` asíncrono (`src/editor/highlight.rs`):** implementar el lexer de línea de comandos (primer token por segmento de pipeline, flags, strings, operadores) y `CommandIndex` (escaneo en hilo secundario de `PATH`/`PATHEXT` + builtins de `pwsh`/`bash`/`zsh`/`fish`). Añadir tests unitarios de tokenización y lookup O(1).
5. **Render del editor de entrada y modo atenuado (`src/editor/render.rs`, `src/ui/icons.rs`, `src/ui/state.rs`):** dibujar el panel fijo inferior con prompt propio (perfil, cwd, rama git), texto coloreado, selección, cursor, ghost text en `ui.text_muted`, scroll interno al superar `max_height_lines` y `cursor_pixel_rect()`, además de su variante atenuada para `DirectCommand` (`"Running · Ctrl+C"`).
6. **Modelo de bloques y scroll virtual (`src/blocks/mod.rs`, `src/shell/record.rs`):** implementar `BlockViewport`, cálculo de offsets virtuales O(N) incremental / búsqueda binaria O(log N) para 100 000 líneas, bloque inicial pre-comando, snapshot de `git_branch`, detección de desalojo de scrollback (`is_evicted`), colapsado/expandido, selección de bloque, extracción de salida desde `Term` para copiar y tests unitarios (incluido un test con 100 000 líneas).
7. **Proyección de filas en el renderer GPU (`src/renderer/grid.rs`, `src/renderer/mod.rs`):** añadir la ruta de render por filas proyectadas (`ProjectedRow { abs_line, y_px, clip }`) para que el `GridRenderer` dibuje solo las filas visibles de cada bloque en sus coordenadas virtuales sin copiar la grid y ocultando las regiones `A–C`, manteniendo la ruta nativa intacta para `DirectTui` y `Classic`.
8. **Render de bloques, cabecera sticky y controles (`src/blocks/render.rs`, `src/ui/state.rs`):** dibujar tarjetas de bloque con cabecera (`cwd`, rama git, hora, duración, badge de exit code verde/rojo/ámbar), texto del comando, cabecera sticky en salidas largas, banner de salida truncada por desalojo, borde de selección y botones de acción en hover/selección (copiar comando, copiar salida, volver a ejecutar, colapsar/expandir).
9. **Integración en `Tab` y máquina de estados `InputMode` (`src/tabs.rs`, `src/app.rs`, `src/pointer.rs`, `src/search.rs`):** conectar `InputMode` (`Editor`, `DirectCommand`, `DirectTui`, `Classic`) por pestaña, enrutar teclado y ratón según el modo, ajustar `ViewportInsets.bottom` dinámicamente según la altura del editor (o `0` en `DirectTui`/`Classic`), conectar `Ctrl+↑/↓` (`Cmd+↑/↓` en macOS), acciones de cabecera, selección de texto, rueda del ratón y búsqueda en modo bloques.
10. **Pruebas end-to-end, rendimiento y cierre de release `v0.9.0`:** verificar agrupación en `pwsh`, `bash`, `zsh` y `fish`; verificar `Claude Code`, `Codex CLI`, `vim` y `htop` en modo directo sin regresiones; medir latencia de tecleo en el editor frente a SPEC 02 y fluidez con un bloque de 100 000 líneas; actualizar `Cargo.toml` (`0.9.0`), `CHANGELOG.md`, `README.md` (con GIF), `docs/ROADMAP.md`, `docs/configuration.md`, `docs/shortcuts.md` y `docs/shell-integration.md`, y pasar `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release`.

## Criterios de aceptación

- [ ] En `pwsh`, `bash`, `zsh` y `fish`, cada comando ejecutado se agrupa en un bloque con cabecera (`cwd`, rama git cuando aplica, hora, duración e insignia de exit code en verde/rojo/ámbar), comando y salida; el prompt y eco originales del shell (`A–B` y `B–C`) no se duplican en la salida.
- [ ] En bloques con salida más alta que el viewport, la cabecera permanece fija (sticky) en la parte superior mientras se hace scroll por ese bloque.
- [ ] Hacer clic en la cabecera selecciona y resalta el bloque; `Ctrl+↑`/`Ctrl+↓` (`Cmd+↑`/`Cmd+↓` en macOS) navega entre bloques; los botones de copiar comando, copiar salida, volver a ejecutar y colapsar/expandir funcionan correctamente.
- [x] Un bloque cuyas líneas fueron desalojadas del scrollback muestra el aviso de salida truncada conservando su cabecera, comando y acción de volver a ejecutar, sin crashear ni mostrar basura.
- [x] El editor de entrada fijo abajo soporta edición multilínea (`Shift+Enter` nueva línea, `Enter` ejecuta; invertido cuando `editor.submit_on_enter` es `false`), movimiento/borrado por palabra, selección con ratón y teclado, portapapeles, deshacer/rehacer, `Home`/`End`, historial con `↑`/`↓` en la primera/última línea y coloreado de comandos existentes/inexistentes, strings y flags.
- [x] Al ejecutar un comando multilínea desde el editor se envía al PTY con bracketed paste cuando está activo y se ejecuta correctamente en el shell.
- [x] El editor expone `CompletionProvider` y `cursor_pixel_rect()` y renderiza ghost text en `ui.text_muted` cuando un proveedor devuelve texto (verificado con test unitario).
- [ ] Mientras un comando corre en pantalla principal (`C` sin `D`), el editor se atenúa y todas las teclas (incluido `Ctrl+C`) van al PTY; al entrar en pantalla alternativa, modo ratón o protocolo kitty (`vim`, `htop`, Claude Code, Codex CLI), el editor se oculta y la TUI funciona sin regresiones.
- [x] En perfiles sin integración (p. ej. `cmd.exe`, `integration: "off"`) o con `blocks.enabled: false`, el modo clásico funciona intacto y conserva el prompt del usuario.
- [ ] Un bloque de 100 000 líneas hace scroll fluido sin copiar la salida en memoria, y teclear en el editor mantiene la latencia dentro del presupuesto de SPEC 02.
- [x] Existen tests unitarios verdes para `BlocksConfig`/`EditorConfig`, `InputEditor`, `highlight`/`CommandIndex`, `BlockViewport` (incluyendo 100 000 líneas y desalojo) y `CompletionProvider`.
- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows, Linux y macOS.
- [ ] `Cargo.toml` está en `0.9.0`, y `CHANGELOG.md`, `README.md` (con GIF), `docs/ROADMAP.md`, `docs/configuration.md`, `docs/shortcuts.md` y `docs/shell-integration.md` están actualizados.

## Decisiones

- **Sí:** Scroll virtual por bloques (`BlockViewport`) que proyecta `AbsLine` directamente desde `alacritty_terminal` sin copiar celdas. Permite colapsar bloques, cabeceras sticky y manejar 100 000 líneas en O(log N) sin multiplicar el uso de memoria.
- **No:** Usar `display_offset` directo de `alacritty_terminal` superponiendo cabeceras sobre las líneas A–C. Impide colapsar bloques limpiamente y deja huecos variables cuando el prompt del shell ocupa varias líneas.
- **Sí:** Prompt mínimo en los scripts de integración cuando `XLR8_BLOCKS=1` + ocultado de `A–C` en el renderer como red de seguridad. Evita artefactos de redraw de PSReadLine/starship/oh-my-posh en ConPTY y Unix, y respeta el prompt original si el usuario desactiva bloques.
- **Sí:** Secciones dedicadas `"blocks"` y `"editor"` en `config.json`. Escalables para futuras opciones (SPEC 09/10) y coherentes con `"layout"`, `"font"` y `"cursor"`.
- **Sí:** Snapshot de `git_branch` en `BlockMeta` desde `Tab.git_status` al crearse el comando. Coste cero (sin procesos git adicionales) y refleja la rama real en que corrió cada bloque.
- **Sí:** En `DirectTui` (alt-screen/ratón/kitty) ocultar el editor al 100 %; en `DirectCommand` (`C..D` en pantalla principal) atenuarlo a estado `"Running · Ctrl+C"`. Da espacio completo a TUIs y feedback claro + interacción inmediata (p. ej. `sudo`, REPLs) en comandos largos.
- **Sí:** `CommandIndex` en hilo en segundo plano para el coloreado de comandos existentes. Consulta O(1) (<1 µs) en el hilo UI, cero bloqueos de disco al teclear.
- **Sí:** `Cmd+↑/↓` en macOS y `Ctrl+↑/↓` en Windows/Linux para `prev_block`/`next_block`. Evita conflicto con Mission Control (`Ctrl+↑`) en macOS manteniendo los atajos configurables.
- **Sí:** Botón Re-run envía el comando directo al PTY si el shell está en prompt (o muestra toast si hay comando corriendo). Prioriza velocidad de un clic sin interrumpir procesos activos por accidente.
- **Sí:** Trait `CompletionProvider` + render de ghost text + `cursor_pixel_rect()` desde SPEC 08 con `NullCompletionProvider`. Permite acoplar SPEC 09 sin refactorizar el editor.

## Riesgos

| Riesgo                                                                                                              | Mitigación                                                                                                                                                                                                      |
| ------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ConPTY en Windows reescribe o envuelve el eco de comandos multilínea antes de `OSC 133;C`                           | Usar prompt mínimo con `XLR8_BLOCKS=1`, enviar multilínea con bracketed paste cuando esté activo y ocultar toda la región `A..C` en el renderer.                                                                |
| Una TUI que no usa pantalla alternativa (p. ej. Claude Code / Codex CLI en modo inline) queda atrapada en el editor | `DirectCommand` ya entrega todas las teclas al PTY entre `C` y `D`; además, activar `MOUSE_MODE` o `KITTY_KEYBOARD_PROTOCOL` transiciona inmediatamente a `DirectTui` ocultando el editor.                      |
| Redimensionar la ventana provoca reflow en `alacritty_terminal` y desplaza los rangos `AbsLine` antiguos            | Recalcular alturas virtuales en `BlockViewport` tras cada resize, acotar cada bloque al rango válido `[oldest_available..current_abs]` y nunca indexar fuera de límites del grid.                               |
| Comprobar ejecutables en `PATH` en cada pulsación introduce jitter en latencia                                      | `CommandIndex` escanea `PATH` en un hilo en segundo plano y el hilo UI solo lee el `HashSet` con `try_read` en O(1).                                                                                            |
| Bloque con 100 000 líneas ralentiza el recálculo de layout o el scroll                                              | `BlockViewport` guarda offsets acumulados (una entrada por bloque, no por línea) y resuelve los bloques visibles con búsqueda binaria O(log N); el renderer solo procesa las ~40–80 filas visibles en pantalla. |

## Qué **no** entra en esta spec

- Autocompletado inteligente, motor de sugerencias, popup interactivo e historial persistente multi-sesión (SPEC 09).
- Persistencia de bloques, salidas o estado colapsado en disco entre reinicios (SPEC 13).
- Resaltado de sintaxis completo con Tree-sitter por lenguaje de shell.
- Reflow histórico completo de rangos `AbsLine` antiguos tras cambiar el ancho de ventana.

Cada uno de esos puntos, si llega, irá en su propia spec.
