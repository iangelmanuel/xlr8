# SPEC 18 — Editor de código, explorador completo, tema Vercel Docs e iconos

> **Estado:** Implementado
> **Depende de:** SPEC 04 (configuración y temas), SPEC 10 (centro de configuración), SPEC 13 (explorador de archivos y visor de código), SPEC 14 (sesiones persistentes), SPEC 16 (mosaico y ventana de archivo)
> **Fecha:** 2026-12-09
> **Versión:** v0.20.0
> **Objetivo:** Convertir la ventana de archivo en un editor de código con pestañas internas y ayudas básicas de edición, adoptar el tema de sintaxis de Vercel Docs en `xlr8 Dark` y `xlr8 Light`, y dotar al panel Files de gestión completa de archivos (crear, renombrar, duplicar, borrar, arrastrar y soltar) con iconos a color por lenguaje y carpeta.

## Por qué existe esta spec

Hasta v0.19.0 el visor de código de SPEC 13 es de solo lectura (una decisión cerrada en su momento) y el panel Files solo navega y abre archivos.
En el día a día trabajando con agentes de IA en la terminal, el usuario necesita hacer cambios rápidos en código, crear o reorganizar archivos y carpetas sin salir de xlr8, y reconocer de un vistazo los tipos de archivo y carpetas en el árbol.

Esta funcionalidad nació de una solicitud más amplia que también incluía linters y diagnósticos.
Para mantener el alcance verificable y respetar la arquitectura de xlr8, se partió en dos specs: esta (**SPEC 18**) cubre el editor editable, las ayudas locales de edición, el tema de código Vercel Docs y el explorador completo con iconos a color; **SPEC 19** cubrirá la validación sintáctica (JSON/TOML/YAML) y los linters CLI externos bajo un único sistema de diagnósticos.
La release 1.0 pasa a SPEC 20.

Prioridad de xlr8: nada de disco corre en el hilo de UI.
Las lecturas, escrituras atómicas, operaciones del árbol y borrados a la papelera se ejecutan en `fs-worker`; el resaltado incremental sigue en `highlight-worker`.
En reposo, CPU 0 %.

## Alcance

**Dentro:**

- **Tema de sintaxis Vercel Docs** (`src/config/theme.rs`, `src/files/highlight.rs`, `assets/themes/xlr8-dark.json`, `assets/themes/xlr8-light.json`):
  - Ampliar `SyntaxTokens` y `ResolvedSyntax` con tres tokens opcionales: `tag`, `property` y `operator`.
  - Mantener la versión de tema en `1`: cuando faltan en otros temas, se derivan automáticamente (`tag` de `string`, `property` de `parameter`, `operator` de `punctuation`) para no romper temas de usuario ni de terceros.
  - Ampliar la tabla de ámbitos de `src/files/highlight.rs` (`entity.name.tag` → `Tag`, `variable.other.property` / `support.type.property-name` / `meta.object-literal.key` → `Property`, `keyword.operator` → `Operator`).
  - Definir la sección `ui.syntax` en `assets/themes/xlr8-dark.json` y `assets/themes/xlr8-light.json` con la paleta Geist de Vercel Docs (todos los tokens verificados con contraste legible sobre `#000000` y `#ffffff`):
    - **xlr8 Dark (`#000000`):** `comment: #8f8f8f`, `string: #62c073`, `number: #52a8ff`, `keyword: #f75f8f`, `function: #bf7af0`, `type: #52a8ff`, `parameter: #ff990a`, `tag: #62c073`, `property: #52a8ff`, `operator: #f75f8f`, `punctuation: #a1a1a1`, `heading: #52a8ff`.
    - **xlr8 Light (`#ffffff`):** `comment: #666666`, `string: #067a6e`, `number: #0068d6`, `keyword: #d11a61`, `function: #7820bc`, `type: #0068d6`, `parameter: #a35200`, `tag: #067a6e`, `property: #0068d6`, `operator: #d11a61`, `punctuation: #666666`, `heading: #0068d6`.
  - El resto de temas incluidos (`xlr8 Mono`, `xlr8 Mono Light`, `Catppuccin`, `Dracula`, `Nord`, `Gruvbox`, `Tokyo Night`) no cambian su paleta.

- **Iconos a color para archivos y carpetas** (`assets/file-icons/`, `scripts/file_icons.py`, `src/ui/files/file_icons.rs`):
  - Empaquetar un conjunto curado de iconos vectoriales con licencia permisiva (MIT/ISC/Apache, registradas en `assets/file-icons/LICENSE.md`) en el mismo formato binario `XLB1` por capas de color que usa `src/ui/brands.rs` (con variante dark y light cuando aplica), rasterizados a través del atlas de glifos existente sin nuevas pasadas de GPU.
  - **Archivos por lenguaje y nombre:** Rust (`.rs`, `Cargo.toml`, `Cargo.lock`), TypeScript (`.ts`, `.mts`, `.cts`), JavaScript (`.js`, `.mjs`, `.cjs`), React (`.tsx`, `.jsx`), Python (`.py`), Go (`.go`), HTML (`.html`), CSS/SCSS (`.css`, `.scss`, `.sass`), JSON (`.json`, `.jsonc`), TOML (`.toml`), YAML (`.yml`, `.yaml`), Markdown (`.md`, `.mdx`), Shell (`.sh`, `.bash`, `.zsh`, `.ps1`, `.bat`), SQL (`.sql`), C/C++ (`.c`, `.h`, `.cpp`, `.hpp`), Java/Kotlin (`.java`, `.kt`), Vue/Svelte (`.vue`, `.svelte`), Docker (`Dockerfile`, `docker-compose*`), Git (`.gitignore`, `.gitattributes`), Env (`.env*`), Lockfiles (`package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock*`), Package manifests (`package.json`), Imágenes, Archivos comprimidos, Texto plano y fallback genérico.
  - **Carpetas semánticas (abierta y cerrada):** carpeta base mejorada y variantes reconocibles por nombre para `src`, `components`, `ui`, `tests`/`test`/`__tests__`, `docs`, `assets`/`public`/`images`, `config`/`.github`, `.git`, `node_modules`, `dist`/`build`/`target`/`out`, `scripts`.
  - Los nuevos iconos se muestran en el panel Files, en las pestañas del editor y en las filas de Source Control.

- **Explorador Files con CRUD y drag & drop** (`src/files/ops.rs`, `src/files/worker.rs`, `src/ui/files/panel.rs`, `src/app/files_ui.rs`):
  - **Barra de acciones en la cabecera de Files:** botones para Nuevo archivo, Nueva carpeta, Colapsar todo y Refrescar.
  - **Edición en línea en el árbol:** al crear archivo, crear carpeta o renombrar (`F2`), aparece un campo de texto en la posición exacta del árbol (con el icono del tipo en vivo según el nombre que se escribe). `Enter` confirma; `Esc` o clic fuera cancela. En renombrar, se preselecciona el nombre sin extensión.
  - **Operaciones en `fs-worker` (`src/files/ops.rs`):**
    - Crear archivo (permite rutas anidadas como `foo/bar.rs`, creando carpetas intermedias) y abrirlo automáticamente en el editor.
    - Crear carpeta (también admite rutas anidadas).
    - Renombrar archivo o carpeta (si el archivo o algún descendiente está abierto en el editor, actualiza su ruta en la pestaña sin perder cambios sin guardar).
    - Duplicar archivo o carpeta (`nombre copy.ext` / `nombre copy 2.ext`).
    - Borrar a la papelera del SO por defecto (`Delete` o menú contextual) usando el crate `trash`, con confirmación configurable (`code_editor.confirm_trash`, defecto `true`). Borrado permanente solo con `Shift+Delete` o menú explícito (siempre pide confirmación); si la papelera no está disponible en el sistema, avisa y ofrece borrado permanente con confirmación.
    - Mover archivo o carpeta por **drag & drop** dentro del árbol: arrastrar una fila muestra un fantasma atenuado bajo el puntero y resalta la carpeta destino (o la raíz si se suelta en el espacio libre). Mantener el puntero ~500 ms sobre una carpeta cerrada la expande automáticamente. Impide mover una carpeta dentro de sí misma o de un descendiente, y pide confirmación o muestra error si ya existe un archivo con el mismo nombre en destino.
  - **Menú contextual ampliado en Files:** New File, New Folder, Rename (`F2`), Duplicate, Move to Trash (`Delete`), Delete Permanently (`Shift+Delete`), además de las acciones existentes (Open, Open Diff, Open in editor, Copy path, Copy relative path, Reveal).

- **Editor de código con pestañas internas** (`src/files/code_buffer.rs`, `src/ui/viewer/mod.rs`, `src/ui/viewer/code.rs`, `src/app/viewer_ui.rs`):
  - **Pestañas dentro de la ventana de archivo:** una ventana de editor por grupo (SPEC 16) con una barra de pestañas horizontal arriba. Cada pestaña muestra el icono del archivo, el nombre, un punto `●` cuando tiene cambios sin guardar y botón `×` al pasar el ratón (o clic central para cerrar).
  - Abrir un archivo ya abierto activa su pestaña en lugar de duplicarla. Se pueden reordenar pestañas arrastrando, cambiar con `Ctrl+Tab` / `Ctrl+Shift+Tab` (cuando el editor tiene el foco) y cerrar la pestaña activa con `Ctrl+W` (`Cmd+W` en macOS).
  - **Buffer editable (`CodeBuffer` en `src/files/code_buffer.rs`):**
    - Inserción y borrado de texto Unicode, selección con teclado y ratón (clic, arrastrar, doble clic palabra, triple clic línea, `Shift+clic`), copiar/cortar/pegar, seleccionar todo (`Ctrl+A`).
    - Movimiento por carácter, palabra (`Ctrl+←/→`), inicio/fin inteligente de línea (`Home` alterna entre el primer carácter no-espacio y la columna 0), inicio/fin de documento (`Ctrl+Home`/`Ctrl+End`), `PgUp`/`PgDn`.
    - Deshacer/rehacer (`Ctrl+Z`, `Ctrl+Y` / `Ctrl+Shift+Z`) con agrupación temporal de tecleo continuo (límite 500 estados) y marca exacta del estado guardado (`clean` al volver con `Ctrl+Z` al estado en disco).
    - Preservación del tipo de salto de línea original (`LF` o `CRLF`) y BOM UTF-8 al cargar y guardar.
  - **Ayudas locales de edición:**
    - Auto-cierre de pares `()`, `[]`, `{}`, `""`, `''`, ` ` ``(configurable con`code_editor.auto_close_brackets`), sobre-escritura del carácter de cierre si ya está delante del cursor, borrado conjunto al pulsar `Backspace` dentro de un par vacío, y envolver la selección al teclear un delimitador de apertura.
    - Auto-indentación al pulsar `Enter`: copia la indentación de la línea actual y añade un nivel tras `{`, `[`, `(` o `:` (y separa la llave de cierre en una línea propia cuando el cursor está entre `{|}`).
    - `Tab` / `Shift+Tab`: inserta espacios o tabulación según `code_editor.insert_spaces` y `code_editor.tab_size`; con selección multilínea indenta o desindenta todas las líneas seleccionadas.
    - Comentar / descomentar línea o selección (`Ctrl+/` / `Cmd+/`) según el lenguaje detectado (`//`, `#`, `--`, `<!-- -->`, `/* */`).
    - Resaltado visual del paréntesis, corchete o llave coincidente cuando el cursor está junto a uno.
    - Buscar y reemplazar (`Ctrl+H` / `Cmd+Option+F`; `Ctrl+F` mantiene la búsqueda y ofrece desplegar el campo de reemplazo): reemplazar coincidencia actual (`Enter`) y reemplazar todas (`Ctrl+Alt+Enter` o botón `Replace All`, como un único paso de deshacer).
    - Mover línea arriba/abajo (`Alt+↑` / `Alt+↓`) y duplicar línea (`Shift+Alt+↓`).
  - **Resaltado incremental** (`src/files/highlight.rs`): nueva petición `HighlightRequest::Update` que conserva los checkpoints anteriores a `edited_from_line` y recalcula solo desde el checkpoint previo a la edición para la ventana visible, descartando resultados de versiones viejas del buffer.
  - **Guardado, auto-guardado y conflictos externos:**
    - `Ctrl+S` (`Cmd+S`) guarda de forma atómica (archivo temporal en la misma carpeta + rename) en `fs-worker`, recortando espacios finales si `code_editor.trim_trailing_whitespace` está activo. `Ctrl+Shift+S` guarda todas las pestañas modificadas.
    - Auto-guardado opcional (`code_editor.auto_save`, apagado por defecto; espera `code_editor.auto_save_delay_ms`, defecto 1000 ms tras la última tecla).
    - Si el watcher detecta que un archivo abierto cambió en disco: sin cambios sin guardar, recarga silenciosamente manteniendo la posición de scroll; **con cambios sin guardar**, muestra un banner no bloqueante bajo las pestañas («Changed on disk») con botones `Reload` (descarta ediciones locales) y `Keep Mine` (oculta el banner y sobrescribe al guardar).
    - Si un archivo abierto es borrado en disco mientras tiene cambios locales, muestra un aviso («Deleted on disk — Save to recreate»).
    - Al cerrar una pestaña con cambios sin guardar, o al cerrar xlr8 con pestañas sucias, muestra un diálogo de confirmación (`Save`, `Don't Save`, `Cancel`).
  - **Límite de archivos grandes y vistas de solo lectura:**
    - Los archivos mayores de `LARGE_BYTES` (5 MB) o `LARGE_LINES` (100 000 líneas), así como la ventana de Git Output (SPEC 17), se abren en modo **solo lectura** con una insignia `Read-only` en la barra y sin permitir escritura.
  - **Barra de estado del editor (pie fino de la ventana):** cursor `Ln X, Col Y`, indentación (`Spaces: N` / `Tabs: N`), fin de línea (`LF` / `CRLF`), codificación (`UTF-8`) y lenguaje detectado.

- **Configuración, persistencia de sesión, atajos y Settings:**
  - Nueva sección `code_editor` en `config.json` (`src/config/mod.rs`) — separada de `editor`, que pertenece al editor de entrada de la terminal de SPEC 08 — y nueva sección en Settings (`src/ui/settings/pages.rs`).
  - Persistencia en `session.json` (`src/restore/model.rs`): las pestañas abiertas de la ventana de editor por grupo se guardan (ruta, línea superior y pestaña activa) manteniendo compatibilidad hacia atrás con `session.json` v1. Nunca se guardan buffers sucios sin confirmar.
  - Atajos y paleta (`src/bindings.rs`): `editor_save`, `editor_save_all`, `editor_close_tab`, `editor_find_replace`, `editor_toggle_comment`, `files_new_file`, `files_new_folder` y entradas equivalentes en la paleta de comandos.
  - Documentación: `docs/editor.md` (nuevo), `docs/configuration.md`, `docs/shortcuts.md`, `docs/themes.md`, `schemas/config.schema.json`, `schemas/theme.schema.json`, `README.md`, `docs/ROADMAP.md`, `docs/SPEC_PLAN.md` (añadir SPEC 18 y SPEC 19; release 1.0 pasa a SPEC 20), `CHANGELOG.md`.

**Fuera de alcance (para specs futuras):**

- Validación sintáctica local (JSON/TOML/YAML), linters CLI externos (`eslint`, `biome`, `ruff`, `cargo check`, `tsc`), subrayados de error/aviso y panel de problemas (**SPEC 19**).
- Cliente LSP (autocompletado semántico, go-to-definition, hover, rename symbol).
- Multicursor, plegado de código (folding), minimapa y word wrap blando (soft wrap).
- Vista previa de imágenes o renderizado visual de Markdown.
- Búsqueda y reemplazo global en todo el proyecto (grep en workspace).
- Editar archivos directamente desde la ventana de diff.
- Arrastrar archivos desde el árbol hacia una terminal o desde el explorador del SO hacia xlr8.
- Editar archivos de más de 5 MB o 100 000 líneas (se mantienen en solo lectura).

## Modelo de datos

### Tokens de sintaxis (`src/config/theme.rs`)

```rust
/// Optional syntax colors inside `ui.syntax` (version stays 1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct SyntaxTokens {
    pub comment: Option<Rgb>,
    pub string: Option<Rgb>,
    pub number: Option<Rgb>,
    pub keyword: Option<Rgb>,
    pub function: Option<Rgb>,
    pub r#type: Option<Rgb>,
    pub parameter: Option<Rgb>,
    pub tag: Option<Rgb>,
    pub property: Option<Rgb>,
    pub operator: Option<Rgb>,
    pub punctuation: Option<Rgb>,
    pub heading: Option<Rgb>,
}
```

Derivaciones cuando faltan en un tema:

- `tag` → `string`
- `property` → `parameter`
- `operator` → `punctuation`

### Buffer editable (`src/files/code_buffer.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPos {
    pub line: usize,
    pub byte_col: usize, // byte offset inside the line (always on a char boundary)
}

#[derive(Debug, Clone)]
pub struct CodeBuffer {
    pub lines: Vec<String>,       // lines without '\n' (always >= 1 line)
    pub line_ending: LineEnding,
    pub has_utf8_bom: bool,
    pub cursor: CursorPos,
    pub anchor: Option<CursorPos>,
    pub preferred_col: Option<usize>,
    pub version: u64,             // incremented on every mutation
    pub saved_version: u64,       // version that matches disk
    pub disk_mtime: Option<std::time::SystemTime>,
    pub external_state: ExternalFileState,
    undo: Vec<UndoEntry>,         // capped at 500 entries
    redo: Vec<UndoEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExternalFileState {
    #[default]
    Synced,
    ChangedOnDisk,
    DeletedOnDisk,
}
```

Convenciones:

- `is_dirty()` es `self.version != self.saved_version`.
- `UndoEntry` almacena deltas de rango (`start_line`, `old_lines`, `new_lines`, `cursor_before`, `cursor_after`, `version_before`, `timestamp`) para evitar clonar el archivo entero en cada pulsación; inserciones consecutivas de caracteres en menos de 400 ms sin saltos de línea se fusionan en una sola entrada.
- Al guardar, `serialize_bytes()` une `lines` con `\n` o `\r\n` según `line_ending`, antepone `\u{FEFF}` si `has_utf8_bom` es `true`, y aplica trim de espacios finales si la opción está activa.

### Pestañas de la ventana del editor (`src/ui/viewer/mod.rs`)

```rust
#[derive(Debug)]
pub struct EditorWindow {
    pub tabs: Vec<FileView>,
    pub active: usize,
    pub tab_scroll_x: f32,
    pub drag_tab: Option<TabDrag>,
}
```

Cada `FileView` contiene:

- `path: PathBuf`, `relative: String`, `read_only: bool`
- `buffer: Option<CodeBuffer>` (para archivos editables) o `doc: Option<Document>` (para solo lectura / archivos grandes / Git Output)
- `highlight: HighlightCache` (con `version: u64` para descartar spans desactualizados)
- `search: Option<EditorSearch>` (añade `replace: String`, `replace_open: bool`, `replace_focused: bool`)
- `auto_save_due: Option<Instant>`

### Operaciones de sistema de archivos (`src/files/worker.rs`, `src/files/ops.rs`)

```rust
// Variantes nuevas en FsRequest
WriteFile {
    request: u64,
    path: PathBuf,
    bytes: Vec<u8>,
    version: u64,
},
CreateFile {
    request: u64,
    path: PathBuf,
},
CreateDir {
    request: u64,
    path: PathBuf,
},
RenamePath {
    request: u64,
    from: PathBuf,
    to: PathBuf,
},
DuplicatePath {
    request: u64,
    source: PathBuf,
},
MovePath {
    request: u64,
    source: PathBuf,
    dest_dir: PathBuf,
},
DeletePath {
    request: u64,
    path: PathBuf,
    to_trash: bool,
},
```

Respuestas en `UserEvent`:

- `FileSaved { request: u64, path: PathBuf, version: u64, mtime: Option<SystemTime>, error: Option<String> }`
- `FsOpDone { request: u64, kind: FsOpKind, result: Result<FsOpOutcome, String> }`

### Configuración (`src/config/mod.rs`)

```rust
/// Built-in code editor preferences (SPEC 18). Separate from `editor`,
/// which configures the terminal's multiline input editor (SPEC 08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct CodeEditorConfig {
    /// Spaces per indentation level (clamped to 1..=8).
    #[schemars(range(min = 1, max = 8))]
    pub tab_size: u8,
    /// Insert spaces when pressing Tab (false inserts '\t').
    pub insert_spaces: bool,
    /// Automatically insert matching brackets and quotes.
    pub auto_close_brackets: bool,
    /// Save modified files automatically after a pause.
    pub auto_save: bool,
    /// Milliseconds after the last edit before auto-saving (clamped to 300..=10000).
    #[schemars(range(min = 300, max = 10_000))]
    pub auto_save_delay_ms: u32,
    /// Strip trailing spaces on each line when saving.
    pub trim_trailing_whitespace: bool,
    /// Ask before moving a file or folder to the OS trash.
    pub confirm_trash: bool,
}
```

Valores por defecto: `tab_size: 4`, `insert_spaces: true`, `auto_close_brackets: true`, `auto_save: false`, `auto_save_delay_ms: 1000`, `trim_trailing_whitespace: false`, `confirm_trash: true`.

### Persistencia en `session.json` (`src/restore/model.rs`)

```rust
pub struct EditorTabSnapshot {
    pub path: PathBuf,
    #[serde(default)]
    pub top_line: u32,
}

// En ViewSnapshot::File (compatible con v1):
File {
    path: PathBuf,
    #[serde(default)]
    top_line: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tabs: Vec<EditorTabSnapshot>,
    #[serde(default)]
    active_tab: usize,
},
```

Si `tabs` está vacío (archivo de sesión de v0.14–v0.19), se restaura una sola pestaña con `path` y `top_line`.

## Plan de implementación

1. **Tema de sintaxis Vercel Docs y tokens ampliados.** Añadir `tag`, `property` y `operator` a `SyntaxTokens` / `ResolvedSyntax` (`src/config/theme.rs`) y `SyntaxColor` (`src/files/highlight.rs`), poblar `ui.syntax` en `assets/themes/xlr8-dark.json` y `assets/themes/xlr8-light.json`, y añadir tests de resolución y contraste.
2. **Pack de iconos a color para archivos y carpetas.** Crear `scripts/file_icons.py`, licencias en `assets/file-icons/LICENSE.md` y los `.bin` en formato `XLB1` (dark/light) para lenguajes, archivos especiales y carpetas semánticas; actualizar `src/ui/files/file_icons.rs` para resolver primero el icono a color y caer a Lucide si falta.
3. **Renderizado de iconos a color en el árbol y listas.** Integrar el dibujo por capas del atlas (reutilizando `ui::logo` / `ui::brands`) en `src/ui/files/panel.rs`, `src/ui/scm/` y cabeceras del visor, verificando que los tamaños en px enteros no rompan la alineación ni el rendimiento del scroll.
4. **Operaciones CRUD de sistema de archivos en `fs-worker`.** Añadir la dependencia `trash` en `Cargo.toml`, crear `src/files/ops.rs` con `create_file`, `create_dir`, `rename`, `duplicate`, `move_path`, `delete` (papelera y permanente) y sus guardas de seguridad; cablear en `src/files/worker.rs` y `src/event.rs` con tests unitarios en carpeta temporal.
5. **UI de CRUD en el panel Files.** Añadir botones de cabecera (New File, New Folder, Collapse All, Refresh), fila de entrada en línea para crear/renombrar, atajos `F2` / `Delete` / `Shift+Delete`, menú contextual ampliado y diálogos de confirmación en `src/ui/files/panel.rs` y `src/app/files_ui.rs`.
6. **Drag & drop en el árbol Files.** Implementar arrastre de archivos y carpetas dentro de `src/ui/files/panel.rs` y `src/app/files_ui.rs`: fila fantasma bajo el puntero, resaltado de carpeta destino (o raíz), auto-expansión tras 500 ms sobre carpeta cerrada, prevención de ciclos y despacho de `FsRequest::MovePath`.
7. **Buffer editable `CodeBuffer` con tests exhaustivos.** Crear `src/files/code_buffer.rs` con edición por líneas, cursor/selección, `LF`/`CRLF` y BOM, undo/redo incremental agrupado, auto-indentación, auto-cierre de pares, `Tab`/`Shift+Tab`, comentar/descomentar, mover/duplicar líneas, corchetes coincidentes y reemplazar/reemplazar todo.
8. **Resaltado incremental y guardado atómico.** Añadir `HighlightRequest::Update` con invalidación parcial de checkpoints en `src/files/highlight.rs`, conservar metadatos de fin de línea/BOM en `src/files/document.rs`, y añadir `FsRequest::WriteFile` (escritura atómica) en `src/files/worker.rs`.
9. **Ventana de editor con pestañas internas.** Introducir `EditorWindow` con barra de pestañas (icono, nombre, punto `●`, cerrar `×`, clic central, reordenar arrastrando, scroll horizontal si hay muchas) en `src/ui/viewer/mod.rs` y actualizar `src/app/viewer_ui.rs` y el mosaico para que la ventana de archivo gestione múltiples pestañas.
10. **Renderizado interactivo del editor.** Actualizar `src/ui/viewer/code.rs` para pintar el cursor tipo beam, selección editable, línea activa, resaltado de paréntesis/llaves coincidentes, barra de pie (Ln/Col, indentación, LF/CRLF, UTF-8, lenguaje), insignia `Read-only` y banner «Changed on disk» / «Deleted on disk».
11. **Teclado, ratón, buscar y reemplazar y ciclo de vida del editor.** Cablear en `src/app/viewer_ui.rs` toda la interacción de teclado y ratón sobre `CodeBuffer`, la barra desplegable de buscar y reemplazar (`Ctrl+H`), guardado (`Ctrl+S` / `Ctrl+Shift+S`), auto-guardado opcional, recarga/conflictos del watcher, sincronización de rutas al renombrar/mover desde Files y confirmación al cerrar pestañas o la app con cambios sin guardar.
12. **Configuración, persistencia de sesión, atajos y Settings.** Añadir `CodeEditorConfig` en `src/config/mod.rs`, nuevas acciones en `src/bindings.rs`, pestañas del editor en `src/restore/model.rs` (`session.json`) y la sección **Code Editor** en `src/ui/settings/pages.rs`.
13. **Documentación, esquemas y cierre de release `v0.20.0`.** Regenerar `schemas/config.schema.json` y `schemas/theme.schema.json`, crear `docs/editor.md`, actualizar `docs/configuration.md`, `docs/shortcuts.md`, `docs/themes.md`, `README.md`, `docs/ROADMAP.md`, `docs/SPEC_PLAN.md` y `CHANGELOG.md`, subir `Cargo.toml` a `0.20.0`, verificar todos los criterios de aceptación y marcar la spec como `Implementado`.

## Criterios de aceptación

- [x] En `xlr8 Dark` y `xlr8 Light`, el código resaltado usa los colores de la paleta Vercel Docs definidos en esta spec; todos los demás temas incluidos conservan su paleta sin cambios.
- [x] Un tema de usuario existente (sin `tag`, `property` ni `operator` en `ui.syntax`) carga sin avisos ni errores y deriva los colores automáticamente.
- [x] El árbol Files, las pestañas del editor y las filas de Source Control muestran iconos a color por lenguaje/tipo y carpetas semánticas (`src`, `components`, `tests`, `docs`, `assets`, `.git`, `node_modules`, etc.) con variante adaptada a temas oscuros y claros.
- [ ] Desde el panel Files se puede crear un archivo (incluyendo rutas anidadas como `a/b.rs`) y una carpeta mediante edición en línea; el archivo creado se abre automáticamente en el editor.
- [ ] Desde el panel Files se puede renombrar (`F2`), duplicar y borrar a la papelera del SO (`Delete`, con confirmación configurable); `Shift+Delete` pide confirmación explícita y borra de forma definitiva.
- [x] Arrastrar un archivo o carpeta y soltarlo sobre otra carpeta (o sobre la raíz) lo mueve en disco y actualiza el árbol; soltar una carpeta dentro de sí misma o de un descendiente queda bloqueado sin error destructivo.
- [ ] Renombrar o mover un archivo abierto en el editor actualiza la ruta de su pestaña sin perder cambios sin guardar.
- [x] Abrir varios archivos crea pestañas dentro de la ventana del editor; abrir un archivo ya abierto activa su pestaña; las pestañas muestran `●` cuando tienen cambios sin guardar, se cierran con `×`, clic central o `Ctrl+W`, y se pueden reordenar arrastrando.
- [x] Se puede escribir, borrar, seleccionar con ratón y teclado, copiar/cortar/pegar, deshacer y rehacer (`Ctrl+Z` / `Ctrl+Y`) y guardar con `Ctrl+S`; volver con `Ctrl+Z` al estado guardado quita el indicador `●`.
- [x] Al guardar un archivo `CRLF` (o con BOM UTF-8), se preservan sus saltos de línea y BOM originales.
- [x] Funcionan las ayudas locales: auto-cierre de pares, auto-indentación tras `Enter`, `Tab`/`Shift+Tab` (en línea y selección multilínea), comentar/descomentar con `Ctrl+/`, resaltado de corchetes coincidentes, mover/duplicar líneas y buscar y reemplazar (`Ctrl+H`, individual y Replace All en un paso de undo).
- [x] Si un archivo abierto cambia en disco sin cambios locales, se recarga automáticamente; si tiene cambios sin guardar, aparece el banner «Changed on disk» con `Reload` y `Keep Mine`.
- [ ] Cerrar una pestaña con cambios sin guardar o cerrar xlr8 con archivos modificados pide confirmación (`Save`, `Don't Save`, `Cancel`) antes de descartar cambios.
- [x] Los archivos de más de 5 MB o 100 000 líneas y la ventana de Git Output se abren con la insignia `Read-only` y rechazan ediciones.
- [x] Al cerrar y reabrir xlr8, se restauran las pestañas abiertas del editor (rutas y posición de scroll) desde `session.json`.
- [x] `code_editor` en `config.json` se aplica en caliente y es editable desde Settings › Files › Code Editor.
- [ ] Ninguna escritura a disco ni operación CRUD del árbol bloquea el hilo de UI; en reposo el consumo de CPU sigue en 0 %.
- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows, Linux y macOS.

Los criterios marcados están cubiertos por tests unitarios y de integración (`config::theme`, `config::schema`, `ui::files::file_icons`, `ui::files::panel`, `files::ops`, `files::worker`, `files::code_buffer`, `files::document`, `files::highlight`, `ui::viewer`, `restore::model`, `bindings`, `ui::settings::fields`) y verificación en Windows. Los criterios sin marcar requieren comprobación manual en la GUI (edición en línea en el árbol, papelera del SO, remapeo de pestaña abierta tras renombrar/mover, diálogos interactivos de cierre con cambios sin guardar y medición de CPU en reposo) o CI en Linux y macOS al hacer push.

## Desviaciones aprobadas

- **Settings:** la sección **Code Editor** se ubica dentro de la página existente **Settings › Files** (junto a **Files & Diff** y **External Editor**) para mantener la navegación compacta.
- **MSRV 1.85:** `trash` se fija a `~5.2.9` (la última versión compatible con Rust 1.85; `5.3.0+` exige Rust 1.87).
- **Atajos globales:** las 7 acciones `editor_*` y `files_new_*` se registran sin combinación global por defecto (como `git_*` en SPEC 17) para no interceptar teclas de terminal (`^S`, `^W`, `^H`, `^_`) ni colisionar con `close_tab` (`Cmd+W` en macOS); funcionan nativamente cuando el editor tiene foco, aparecen en la paleta de comandos y son configurables en **Settings › Keybindings**.

## Decisiones

- **Sí:** partir la solicitud en **SPEC 18** (editor, tema Vercel Docs, CRUD/drag & drop e iconos) y **SPEC 19** (validación sintáctica JSON/TOML/YAML y linters CLI bajo un único sistema de diagnósticos). Mantiene el alcance acotado y evita construir infraestructura de diagnósticos dos veces.
- **Sí:** pestañas internas dentro de la ventana de archivo del grupo en lugar de múltiples ventanas en el mosaico. Permite editar varios archivos sin desplazar ni comprimir los terminales.
- **Sí:** buffer propio por líneas (`Vec<String>`) con undo por deltas de líneas en lugar de reutilizar `InputEditor` (string plano que clona todo el texto en cada undo). Escala bien hasta 100 000 líneas con ediciones locales O(1) en la línea y memoria acotada.
- **Sí:** empaquetar los iconos de archivos y carpetas en el formato `XLB1` que ya usa `src/ui/brands.rs`. Reutiliza el atlas monocanal existente con cero pipelines nuevos de GPU y soporte nativo de variantes dark y light.
- **Sí:** usar el crate `trash` para borrar a la papelera del SO por defecto, dejando el borrado permanente para `Shift+Delete`. Reduce el riesgo de pérdida accidental de directorios en proyectos reales.
- **Sí:** clave `code_editor` en `config.json`, separada de `editor`. Evita colisionar con la configuración existente del editor de entrada de la terminal (SPEC 08).
- **Sí:** banner no bloqueante «Changed on disk» (`Reload` / `Keep Mine`) cuando un archivo sucio cambia en disco. Encaja con el flujo de agentes de IA modificando archivos desde la terminal sin interrumpir con un modal.
- **Sí:** aplicar la paleta de código Vercel Docs únicamente a `xlr8 Dark` y `xlr8 Light`. Respeta la identidad de `xlr8 Mono` y de los temas de terceros.
- **No:** incluir validación sintáctica ni linters externos en esta spec. Pasan juntos a SPEC 19.
- **No:** editar archivos mayores de 5 MB o 100 000 líneas. Mantenerlos en solo lectura protege la memoria y la latencia de la UI.
- **No:** auto-guardado activo por defecto. Queda como opción en `config.json` para no disparar recompilaciones o hot-reload inesperados mientras el usuario escribe.
- **No:** cliente LSP completo. Queda fuera del alcance del editor ligero integrado.

## Riesgos

| Riesgo                                                                                                         | Mitigación                                                                                                                                                                                |
| -------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| El watcher dispara un evento de cambio por nuestro propio `Ctrl+S` y muestra un falso banner «Changed on disk» | Registrar la escritura en vuelo y comparar `(mtime, tamaño)` o suprimir el siguiente evento del watcher para esa ruta tras `FileSaved`.                                                   |
| Escritura interrumpida o fallo de disco corrompe un archivo fuente del usuario                                 | Escribir primero a un archivo temporal en el mismo directorio y hacer `rename` atómico; si falla, mantener el archivo original intacto y avisar con toast.                                |
| Arrastrar y mover una carpeta dentro de sí misma o a un destino con colisión de nombre                         | Validar rutas canonizadas en `fs-worker` antes de mover y rechazar ciclos o colisiones con mensaje claro antes de tocar el disco.                                                         |
| Resaltar un archivo grande en cada pulsación degrada la latencia de escritura                                  | Mantener el resaltado en `highlight-worker` con debounce breve (~30 ms) e invalidación parcial desde el checkpoint anterior a la línea editada; descartar respuestas de versiones viejas. |
| El peso de decenas de `.bin` de iconos engorda demasiado el binario                                            | Usar tamaño 64 px (los iconos de árbol se dibujan a 14–16 px) con paleta cuantizada de hasta 16 colores y compresión RLE `XLB1`, manteniendo el total por debajo de ~150 KB.              |
| Incompatibilidad de versión del crate `trash` con MSRV 1.85 o entornos Linux sin papelera                      | Fijar una versión de `trash` compatible con Rust 1.85 en CI (Windows, Linux, macOS) y ofrecer fallback con confirmación a borrado permanente cuando el SO no exponga papelera.            |

## Qué **no** entra en esta spec

- Validación sintáctica (JSON/TOML/YAML), linters CLI (`eslint`, `biome`, `ruff`, `cargo check`, `tsc`), subrayados de diagnósticos y panel de problemas (van en **SPEC 19**).
- Cliente LSP (autocompletado semántico, definiciones, hover).
- Multicursor, plegado de código, minimapa y soft wrap.
- Vista de imágenes y vista previa de Markdown.
- Búsqueda y reemplazo global en todo el workspace.
- Edición dentro de la vista de diff.
- Arrastrar archivos desde el árbol a la terminal o desde el SO a xlr8.
- Edición de archivos mayores de 5 MB o 100 000 líneas.

Cada uno de esos puntos, si entra, irá en su propia spec.
