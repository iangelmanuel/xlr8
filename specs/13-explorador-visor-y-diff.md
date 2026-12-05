# SPEC 13 — Explorador de archivos, visor de código y diff

> **Estado:** Implementado
> **Depende de:** SPEC 06, SPEC 07, SPEC 12
> **Fecha:** 2026-12-02
> **Objetivo:** Explorar, leer y revisar los cambios de git del cwd de la pestaña activa sin salir de xlr8, y abrir carpeta o archivo en el editor externo instalado.

## Por qué existe esta spec

Con agentes de IA escribiendo código en la terminal, el usuario necesita ver qué archivos cambiaron y cómo, sin cambiar de ventana.
SPEC 06 dejó el botón «Files — coming soon» en la barra superior y el worker de git.
SPEC 07 reservó las acciones `toggle_files` (`Ctrl+Shift+E`) y `open_in_editor` (`Ctrl+Shift+O`).
SPEC 12 dejó el sistema de diseño (`design.rs`, `widgets.rs`, elevación, scrollbar) que heredan el panel, el visor y el diff.

Decisión cerrada: el visor es de solo lectura; para editar se abre el editor externo.

Se mantiene como una sola spec (v0.14.0 del plan): explorador, visor y diff comparten el worker de git, el lateral y la vista que sustituye a la grid. El plan va por fases commiteables.

Prioridad de xlr8: nada de esto corre en el hilo de UI salvo pintar. Listar directorios, recorrer el repo, leer archivos, resaltar, calcular diffs y detectar editores van en hilos de trabajo. En reposo, CPU 0 %.

## Alcance

**Dentro:**

- **Sección «Files» del menú lateral** (`src/ui/files/panel.rs`):
  - La cabecera del lateral (SPEC 12, punto 8) gana un conmutador de tres secciones con iconos: **Sessions** (lo de hoy), **Files** y **Changes**. El campo de búsqueda filtra la sección activa.
  - El botón de la barra superior (`TopbarAction::Files`) deja de estar deshabilitado: abre el lateral en Files; si ya está en Files, lo cierra. Tooltip con el atajo real.
  - En `layout.mode: "tabs"` (sin lateral), el botón y el atajo abren el lateral igualmente, solo con Files y Changes; al cerrarlo vuelve a ocultarse.
  - Raíz del árbol: el cwd de la pestaña activa (sigue OSC 7 y el cambio de pestaña). Botón «Go to repo root» en la cabecera de Files cuando el cwd está dentro de un repo y no es su raíz.
  - Árbol con carga perezosa: solo se lista una carpeta al expandirla, en el hilo `fs-worker`, con crate `ignore` (respeta `.gitignore`, `.ignore`, `.git/info/exclude` y el excludes global; oculta `.git/`). Los ocultos (punto) se muestran; los ignorados no.
  - Orden: carpetas primero, luego archivos, alfabético sin distinguir mayúsculas.
  - Filas `ROW_COMPACT_H` con sangría `SPACE[4]` por nivel, chevron, icono Lucide coloreado por tipo, nombre e insignia de git a la derecha.
  - Insignias git: `M` (modificado, `warning`), `A` (añadido al índice, `git_added`), `D` (borrado, `git_deleted`), `U` (conflicto, `error`), `?` (untracked, `text_muted`), `R` (renombrado, `accent`). Una carpeta muestra un punto con el color de la insignia más grave de sus descendientes (U > D > M > A > R > ?).
  - Carpeta con más de 5 000 entradas: se muestran las primeras 5 000 y una fila «N more — filter to find» (sin listar el resto).
  - Navegación por teclado con el foco en el árbol: `↑`/`↓`, `→` expande, `←` pliega o sube al padre, `Enter` abre, `Shift+F10` / tecla Menú abre el menú contextual.
  - Estado vacío (componente de SPEC 12) cuando la pestaña no tiene cwd conocido: «No folder — the shell did not report its directory» con enlace a `docs/shell-integration.md`.
- **Filtro por nombre:**
  - Vacío: árbol normal.
  - Con texto: lista plana de rutas relativas que contienen todos los caracteres del filtro en orden (difuso, puntuación como la paleta de SPEC 07), con las coincidencias resaltadas.
  - El índice lo construye `fs-worker` la primera vez que se escribe en el filtro: recorrido completo con `ignore` desde la raíz, tope de 50 000 entradas (fila final «Index truncated at 50 000 files» si se alcanza). Cancelable con una generación: cambiar de raíz o cerrar el lateral descarta el recorrido en curso.
  - Mientras se indexa, se filtra lo ya cargado y la cabecera muestra «Indexing… N files» (sin spinner, se actualiza cada 100 ms como mucho).
- **Watcher acotado** (`src/files/watch.rs`): `notify` no recursivo sobre la raíz y cada carpeta expandida, tope de 256 carpetas (las más recientes; las demás se refrescan al volver a expandirlas). Debounce de 200 ms. Un cambio relista solo esa carpeta y pide al worker de git el estado por archivo. Si `notify` falla, se registra un aviso y el árbol se refresca con los disparadores de SPEC 06 (fin de comando, foco, cd).
- **Sección «Changes»** (`src/ui/files/changes.rs`):
  - Lista de archivos con cambios frente a HEAD: insignia, nombre, carpeta relativa en `CAPTION` y `+N −M` (`git_added`/`git_deleted`) por archivo. Total arriba: «N files · +A −D».
  - Agrupada en «Staged» y «Unstaged» (un archivo con ambos aparece en los dos). Untracked en «Unstaged» con `+N` (líneas contadas si el archivo es texto y < 5 MB; si no, sin número).
  - Clic abre el diff de ese archivo. Fuera de un repo: estado vacío «Not a git repository». Sin cambios: «Working tree clean».
  - El contador de cambios aparece como insignia en el icono Changes del conmutador.
- **Menú contextual** (`src/ui/context_menu.rs`, componente reutilizable de nivel 2): clic derecho en una fila de Files o Changes, o `Shift+F10`/Menú.
  - Archivo: Open, Open diff (solo con cambios), Copy path, Copy relative path, Reveal in file manager, Open in <editor>, Open in <editor> at line (solo desde el visor).
  - Carpeta: Copy path, Copy relative path, Reveal in file manager, Open folder in <editor>.
  - Navegable con teclado; `Esc` lo cierra.
- **Revelar en el explorador del SO** (`src/files/reveal.rs`):
  - Windows: `explorer.exe /select,"<ruta>"`.
  - macOS: `open -R <ruta>`.
  - Linux: D-Bus `org.freedesktop.FileManager1.ShowItems` vía `gdbus call`; si falla o no existe, `open::that_detached(<carpeta padre>)`.
  - Siempre en un hilo, con `CREATE_NO_WINDOW` en Windows; un fallo da un toast `Warning`.
- **Vista de archivo que sustituye a la grid** (`src/ui/viewer/mod.rs`):
  - Ocupa el área de la terminal de la pestaña activa (entre barra de título, lateral y barra de estado; el editor de entrada se oculta). La sesión sigue corriendo detrás y su salida se procesa como siempre.
  - Por pestaña: cada `Tab` guarda su vista abierta. Cambiar de pestaña muestra la vista (o la grid) de la otra.
  - Cabecera de 40 px: icono, ruta relativa (`MONO`, truncada por el medio), insignia git, y botones de icono: conmutar archivo/diff, buscar, Open in editor, Copy path y cerrar.
  - `Esc` (sin búsqueda abierta) o el botón cerrar vuelven a la grid y devuelven el foco a la terminal.
- **Visor de código** (`src/ui/viewer/code.rs`, `src/files/highlight.rs`):
  - Solo lectura. Fuente mono del usuario (`font.family`, `font.size`), números de línea en `text_muted` en un canal a la izquierda, línea actual resaltada con el tinte de seleccionado.
  - Lectura en `fs-worker`. Codificación: UTF-8; con BOM UTF-16 LE/BE se decodifica; otro texto inválido se muestra con `U+FFFD`. Finales `\r\n` y `\r` se normalizan para pintar.
  - Tabuladores a 4 columnas. Líneas de más de 10 000 caracteres se truncan al pintar con un marcador «…» al final (el texto completo se copia igual).
  - Scroll vertical y horizontal con la rueda (Shift+rueda en horizontal) y la scrollbar de SPEC 12; scroll suave según `ui.smooth_scroll`. Solo se modelan y pintan las líneas visibles más un margen de 20.
  - Selección con ratón y `Ctrl+C`/`Cmd+C` copia; `Ctrl+A` selecciona todo. Clic derecho en una línea: menú con Copy, Copy path:line y Open in <editor> at line.
  - `Ctrl+G` (`Cmd+L` en macOS, donde `Cmd+G` es «buscar siguiente») salta a una línea con un campo pequeño en la cabecera.
  - **Búsqueda** (`Ctrl+F` / `Cmd+F`): campo en la cabecera, texto literal sin distinguir mayúsculas (conmutable `Aa`), contador «i / N», `Enter`/`F3` siguiente, `Shift+Enter`/`Shift+F3` anterior. La búsqueda corre en `fs-worker` sobre el texto completo y devuelve hasta 10 000 coincidencias; las visibles se resaltan con `accent_soft` y la actual con `accent`.
  - **Protecciones:**
    - Binario: un byte NUL en los primeros 8 KB. Estado vacío «Binary file · N KB» con botones Open in editor y Reveal.
    - Enorme: más de 5 MB o más de 100 000 líneas. Estado vacío «Large file · N MB» con el botón «Open without highlighting» (texto plano, sin resaltado; búsqueda disponible). Tope duro: 64 MB; por encima solo Open in editor.
    - Archivo borrado o ilegible mientras está abierto: estado vacío con el error de E/S y botón cerrar.
  - El watcher recarga el archivo abierto al cambiar (debounce 200 ms) conservando la línea superior visible.
- **Resaltado de sintaxis con `syntect` + `two-face`:**
  - Conjunto de sintaxis de `two-face` (`syntax::extra_newlines()`), cargado una sola vez y de forma perezosa en el hilo `highlight-worker` al abrir el primer archivo. Hasta que carga, el archivo se ve en texto plano.
  - Detección por extensión, luego por nombre de archivo (`Makefile`, `Dockerfile`…) y luego por la primera línea (shebang). Sin coincidencia: texto plano.
  - Resaltado por rango: el worker guarda un punto de control (`ParseState` + `HighlightState`) cada 256 líneas. Para pintar el rango visible parte del punto de control anterior más cercano. Los tramos resaltados se guardan en una caché LRU por línea (tope 20 000 líneas por archivo). El UI pide el rango visible al hacer scroll y pinta en texto plano lo que aún no llegó (nunca espera).
  - Tope de tiempo: un trozo de resaltado que tarde más de 50 ms en 256 líneas desactiva el resaltado de ese archivo (gramática patológica) y deja un aviso en el log.
  - Colores: tabla fija de ámbitos (scopes) a colores del tema activo, sin temas `.tmTheme`:

    | Ámbito (prefijo)                                        | Color                   |
    | ------------------------------------------------------- | ----------------------- |
    | `comment`                                               | `ui.text_muted`         |
    | `string`, `constant.character`                          | ANSI verde (2)          |
    | `constant.numeric`, `constant.language`                 | ANSI amarillo (3)       |
    | `keyword`, `storage`                                    | ANSI magenta (5)        |
    | `entity.name.function`, `support.function`              | ANSI azul (4)           |
    | `entity.name.type`, `support.type`, `entity.name.class` | ANSI cian (6)           |
    | `variable.parameter`, `entity.other.attribute-name`     | ANSI rojo brillante (9) |
    | `punctuation`, `keyword.operator`                       | `foreground` al 80 %    |
    | `markup.heading`                                        | ANSI azul (4), negrita  |
    | resto                                                   | `foreground`            |

    Tokens opcionales `ui.syntax_*` en el tema sobrescriben cada fila (ver «Modelo de datos»).

- **Diff** (`src/ui/viewer/diff.rs`, `src/files/diff.rs`):
  - Selector en la cabecera con tres modos: **All** (working tree frente a HEAD, por defecto), **Unstaged** (working tree frente al índice) y **Staged** (índice frente a HEAD). Sin commits todavía: All y Staged comparan con vacío.
  - Contenidos: el lado HEAD con `git show HEAD:<ruta>`, el índice con `git show :<ruta>` y el working tree leyendo el archivo. Untracked = archivo nuevo completo; borrado = todo eliminado; renombrado = se compara con la ruta antigua y la cabecera muestra «old → new».
  - Cálculo en `diff-worker` con el crate `similar` (algoritmo Patience por líneas, 3 líneas de contexto). Intra-línea: para cada par de líneas cambiadas emparejadas, diff por palabras (`similar`, `TextDiff::from_words`); si el par tiene más de 4 000 caracteres, sin intra-línea.
  - Archivos binarios o enormes (mismas reglas que el visor): «Binary file changed» o «Large diff · N MB» con Open in editor.
  - Dos vistas conmutables con un botón y `Alt+V`: **inline** (una columna, números de línea antiguo y nuevo, `+`/`−` en el canal) y **side by side** (dos columnas iguales con scroll vertical enlazado, huecos de relleno donde un lado no tiene líneas). Por defecto side by side si el área tiene ≥ 160 columnas de la fuente, inline si no. La elección manual se recuerda durante la sesión de la app (no se persiste).
  - Colores: fondo de línea añadida `diff_added_bg`, borrada `diff_deleted_bg`; palabras cambiadas `diff_added_word`/`diff_deleted_word`. El resaltado de sintaxis se aplica encima del fondo.
  - Contexto plegado: los tramos sin cambios entre hunks se muestran como una fila «⋯ N unchanged lines» que se despliega con clic.
  - Navegación por hunks: `F7`/`Shift+F7` y `]`/`[` (con el foco en la vista) siguiente/anterior; marcas de hunk en la pista de la scrollbar (`git_added`/`git_deleted`/`warning`). La cabecera muestra «Hunk i / N».
  - En el visor de un archivo con cambios, un botón «Diff» conmuta a la vista de diff y viceversa, conservando la línea.
  - Búsqueda (`Ctrl+F`) también en el diff, sobre las líneas visibles del modo actual.
  - El diff se recalcula cuando el watcher o el worker de git informan de un cambio en ese archivo.
- **Estado de git por archivo** (`src/git.rs`): nueva consulta `query_changes(root)` en el mismo `git-worker` de SPEC 06, con sus disparadores, debounce, generación y timeout (5 s en vez de 2 s para esta consulta). Usa `git status --porcelain=v2 -z --untracked-files=all` y `git diff --numstat -z` (staged con `--cached`, unstaged sin él). Alimenta insignias, Changes y la barra de estado.
- **Abrir en editor** (`src/files/editors.rs`):
  - Detección en el hilo `editor-detect` la primera vez que se necesita (abrir el lateral, el menú contextual, `open_in_editor` o la página de ajustes); resultado en caché para la sesión; botón «Rescan» en ajustes.
  - Por PATH (respetando `PATHEXT` en Windows) y por rutas de instalación típicas de cada SO:

    | Id          | Nombre        | PATH                                                          | Rutas típicas (además de PATH)                                                                                                                                                                                                       | Línea                  | Terminal |
    | ----------- | ------------- | ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------- | -------- |
    | `vscode`    | VS Code       | `code`                                                        | Win `%LOCALAPPDATA%\Programs\Microsoft VS Code\bin\code.cmd`, `%ProgramFiles%\Microsoft VS Code\bin\code.cmd`; macOS `/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code`; Linux `/usr/bin/code`, `/snap/bin/code` | `-g {path}:{line}`     | no       |
    | `cursor`    | Cursor        | `cursor`                                                      | Win `%LOCALAPPDATA%\Programs\cursor\resources\app\bin\cursor.cmd`; macOS `/Applications/Cursor.app/Contents/Resources/app/bin/cursor`; Linux `/usr/bin/cursor`, `~/Applications/cursor.AppImage`                                     | `-g {path}:{line}`     | no       |
    | `zed`       | Zed           | `zed`, `zeditor`                                              | Win `%LOCALAPPDATA%\Programs\Zed\bin\zed.exe`; macOS `/Applications/Zed.app/Contents/MacOS/cli`; Linux `~/.local/bin/zed`                                                                                                            | `{path}:{line}`        | no       |
    | `sublime`   | Sublime Text  | `subl`                                                        | Win `%ProgramFiles%\Sublime Text\subl.exe`; macOS `/Applications/Sublime Text.app/Contents/SharedSupport/bin/subl`; Linux `/opt/sublime_text/sublime_text`                                                                           | `{path}:{line}`        | no       |
    | `jetbrains` | JetBrains IDE | `idea`, `rustrover`, `webstorm`, `pycharm`, `goland`, `clion` | Scripts de Toolbox: Win `%LOCALAPPDATA%\JetBrains\Toolbox\scripts`, macOS `~/Library/Application Support/JetBrains/Toolbox/scripts`, Linux `~/.local/share/JetBrains/Toolbox/scripts`                                                | `--line {line} {path}` | no       |
    | `nvim`      | Neovim        | `nvim`                                                        | —                                                                                                                                                                                                                                    | `+{line} {path}`       | sí       |
    | `vim`       | Vim           | `vim`                                                         | —                                                                                                                                                                                                                                    | `+{line} {path}`       | sí       |
    | `helix`     | Helix         | `hx`                                                          | —                                                                                                                                                                                                                                    | `{path}:{line}`        | sí       |

    Cada IDE JetBrains encontrado es una entrada propia (`jetbrains:idea`, `jetbrains:rustrover`…). Carpeta y archivo sin línea: `{path}` solo.

  - Los editores de terminal se abren en una pestaña nueva de xlr8 con el perfil por defecto y el editor como comando, en la carpeta del archivo.
  - `external_editor.preferred` en `config.json`: `"auto"` (primero detectado en el orden de la tabla), un id de la tabla, o `"custom"` con `external_editor.custom`.
  - Sin ningún editor detectado (y `auto`): se abre con la app por defecto del SO (`open::that_detached`) y un toast `Info` «No editor found — opened with the system default. Choose one in Settings › Files».
  - Preferido configurado pero no encontrado: toast `Warning` y se usa `auto`.
  - Los procesos se lanzan sin esperar (`spawn`), en un hilo, sin consola en Windows (`CREATE_NO_WINDOW`), con el cwd en la carpeta objetivo. Los `.cmd` de Windows se lanzan con `Command` (argumentos escapados por la std); si `spawn` falla, toast `Error` con el motivo.
  - Qué abre `open_in_editor`: con una vista de archivo abierta, ese archivo en la línea superior visible (o la de la selección); si no, el cwd de la pestaña activa como carpeta.

- **Atajos y acciones** (`src/bindings.rs`, paleta):
  - `toggle_files` (`Ctrl+Shift+E` / `Cmd+Shift+E`): muestra/oculta el lateral en Files y le da el foco.
  - `open_in_editor` (`Ctrl+Shift+O` / `Cmd+Shift+O`): ver arriba.
  - Nueva `open_changes` (`Ctrl+Shift+G` / `Cmd+Shift+G`): abre el lateral en Changes y el diff del primer archivo; sin cambios, solo la sección.
  - Dentro de la vista (no asignables en `keybindings`, como la navegación de la paleta): `Ctrl+F`, `F3`/`Shift+F3`, `F7`/`Shift+F7`, `]`/`[`, `Alt+V`, `Ctrl+G`/`Cmd+L`, `Esc`.
  - Entradas de paleta: «Toggle Files», «Show Changes», «Open in Editor», «Open Folder in Editor», «Reveal Current Folder», «Diff: Toggle Inline/Side by Side».
  - `docs/shortcuts.md` actualizado.
- **Ajustes:** página nueva **Files** en `SettingsPage`:
  - `external_editor.preferred`: selector con «Auto», los editores detectados (nombre y ruta en `CAPTION`) y «Custom» (este se edita en la página config.json). Botón «Rescan».
  - `files.show_hidden` (interruptor, `true` por defecto): muestra los archivos que empiezan por punto.
  - `files.respect_gitignore` (interruptor, `true` por defecto).
  - `diff.default_view`: «Auto», «Inline», «Side by side».
- **Tema:** tokens opcionales nuevos de diff y sintaxis con derivación, test de contraste del texto sobre los fondos de diff en todos los temas incluidos.
- **Iconos:** el subset Lucide añade `file-text`, `file-json`, `file-image`, `file-archive`, `file-lock`, `file-cog`, `git-compare`, `list-tree`, `external-link`, `folder-search`, `eye`; `assets/icons/LICENSE.md` actualizado. Tabla extensión → (icono, color ANSI) en `src/ui/files/file_icons.rs`.
- **Rendimiento:** `xlr8 --bench files` (ver «Modelo de datos») y resultados en `docs/PERFORMANCE.md`.

**Fuera de alcance (para futuras specs):**

- Editar archivos dentro de xlr8.
- Stage, unstage, descartar o commit desde la UI (ya en `docs/ROADMAP.md`).
- Crear, renombrar, mover o borrar archivos desde el árbol; arrastrar archivos a la terminal.
- Diff frente a otras ramas o commits, historial y blame.
- Vista de imágenes (no hay primitiva de imágenes RGBA).
- Vista previa de Markdown renderizado.
- Splits: la vista sustituye a la grid, no la divide.
- Persistir carpetas expandidas, la sección activa o la vista abierta entre reinicios (SPEC 14 decide qué persiste).
- Búsqueda de texto en todos los archivos del proyecto (grep global).
- Plegado de código y minimapa.
- Logos de marca por lenguaje en el árbol.

## Modelo de datos

### Árbol de archivos (`src/files/tree.rs`)

```rust
pub struct FileTree {
    pub root: PathBuf,
    pub repo_root: Option<PathBuf>,
    pub nodes: Vec<Node>,            // índice = NodeId
    pub generation: u64,             // cambia con la raíz; descarta respuestas viejas
}

pub type NodeId = u32;

pub struct Node {
    pub name: String,
    pub parent: Option<NodeId>,
    pub kind: NodeKind,
    pub git: Option<GitBadge>,       // archivo: su estado; carpeta: el más grave
}

pub enum NodeKind {
    File { size: u64 },
    Dir { state: DirState, children: Vec<NodeId>, truncated: u32 },
    Symlink { target_is_dir: bool },
}

pub enum DirState { Unloaded, Loading, Loaded, Error(String) }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GitBadge { Untracked, Renamed, Added, Modified, Deleted, Conflict } // orden = gravedad

/// Filas visibles aplanadas (carpetas expandidas), recalculadas al expandir o plegar.
pub struct FlatRow { pub node: NodeId, pub depth: u16 }
```

- Los enlaces simbólicos a carpetas se muestran pero no se expanden (evita ciclos).
- `MAX_DIR_ENTRIES = 5_000`, `MAX_INDEX_ENTRIES = 50_000`, `MAX_WATCHED_DIRS = 256` en `src/files/mod.rs`.

### Worker de archivos (`src/files/worker.rs`)

```rust
pub enum FsRequest {
    ListDir { generation: u64, node: NodeId, path: PathBuf, opts: WalkOpts },
    BuildIndex { generation: u64, root: PathBuf, opts: WalkOpts },
    ReadFile { request: u64, path: PathBuf, force_plain: bool },
    Search { request: u64, doc: DocId, needle: String, case_sensitive: bool },
}

pub struct WalkOpts { pub show_hidden: bool, pub respect_gitignore: bool }

// src/event.rs (añadido a UserEvent)
pub enum UserEvent {
    // …anteriores…
    DirListed { generation: u64, node: NodeId, entries: Result<Vec<DirEntryInfo>, String>, truncated: u32 },
    IndexProgress { generation: u64, paths: Vec<String>, done: bool, truncated: bool },
    FileLoaded { request: u64, result: Result<Document, OpenError> },
    SearchDone { request: u64, matches: Vec<(u32, u32, u32)> }, // línea, byte inicio, byte fin
    FsChanged { dirs: Vec<PathBuf> },
    ChangesUpdated { generation: u64, root: PathBuf, changes: Option<Vec<FileChange>> },
    Highlighted { doc: DocId, lines: Vec<(u32, Vec<StyledSpan>)> },
    DiffReady { request: u64, result: Result<DiffModel, OpenError> },
    EditorsDetected(Vec<DetectedEditor>),
}
```

- Un solo hilo `fs-worker` con cola; `ListDir` adelanta a `BuildIndex` (la exploración manual no espera al índice).
- `IndexProgress` llega en lotes de 2 000 rutas.

### Documento y visor (`src/files/document.rs`, `src/ui/viewer/mod.rs`)

```rust
pub type DocId = u64;

pub struct Document {
    pub id: DocId,
    pub path: PathBuf,
    pub text: Arc<str>,
    pub line_starts: Arc<[u32]>,      // offsets de byte; 10 000 líneas ≈ 40 KB
    pub syntax: Option<String>,       // nombre de la sintaxis de syntect
    pub plain: bool,                  // sin resaltado (enorme forzado o fallo)
}

pub enum OpenError {
    Binary { size: u64 },
    TooLarge { size: u64, lines: Option<u32> },
    Io(String),
}

pub enum TabView {
    Terminal,
    File(FileView),
    Diff(DiffView),
}

pub struct FileView {
    pub doc: Option<Document>,        // None mientras carga
    pub request: u64,
    pub scroll_line: f32,
    pub scroll_x: f32,
    pub selection: Option<TextRange>,
    pub search: Option<ViewerSearch>,
}
```

- `Tab` (`src/tabs.rs`) gana `pub view: TabView` (por defecto `Terminal`).
- Con `view != Terminal`, el PTY no cambia de tamaño: la grid conserva sus dimensiones y sigue recibiendo salida.

### Resaltado (`src/files/highlight.rs`)

```rust
#[derive(Clone, Copy)]
pub enum SyntaxColor {
    Comment, String, Number, Keyword, Function, Type, Parameter, Punctuation, Heading, Plain,
}

pub struct StyledSpan { pub byte_start: u32, pub byte_end: u32, pub color: SyntaxColor, pub bold: bool }

pub enum HighlightRequest {
    Open { doc: DocId, text: Arc<str>, line_starts: Arc<[u32]>, syntax: Option<String> },
    Range { doc: DocId, first: u32, last: u32 },
    Close { doc: DocId },
}
```

- `CHECKPOINT_EVERY = 256` líneas; `LINE_CACHE = 20_000` por documento; un documento cerrado libera sus puntos de control.
- `SyntaxColor` se resuelve a `Rgb` en el hilo de UI con el tema activo: cambiar de tema no vuelve a resaltar.

### Cambios y diff (`src/git.rs`, `src/files/diff.rs`)

```rust
pub struct FileChange {
    pub path: String,                 // relativa a la raíz del repo, '/' como separador
    pub old_path: Option<String>,     // renombrado
    pub staged: Option<ChangeKind>,
    pub unstaged: Option<ChangeKind>,
    pub staged_stat: Option<(u32, u32)>,   // (+, −); None = binario
    pub unstaged_stat: Option<(u32, u32)>,
}

pub enum ChangeKind { Added, Modified, Deleted, Renamed, Untracked, Conflict }

pub enum DiffMode { All, Unstaged, Staged }

pub struct DiffModel {
    pub path: String,
    pub old_path: Option<String>,
    pub mode: DiffMode,
    pub old_text: Arc<str>,
    pub new_text: Arc<str>,
    pub hunks: Vec<Hunk>,
    pub rows_inline: Vec<DiffRow>,
    pub rows_split: Vec<(Option<DiffRow>, Option<DiffRow>)>,
}

pub struct Hunk { pub old_start: u32, pub old_len: u32, pub new_start: u32, pub new_len: u32, pub first_row: u32 }

pub enum DiffRowKind { Context, Added, Deleted, Folded { lines: u32 } }

pub struct DiffRow {
    pub kind: DiffRowKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub words: Vec<(u32, u32)>,       // rangos de byte cambiados (intra-línea)
}

pub struct DiffView {
    pub path: PathBuf,
    pub mode: DiffMode,
    pub layout: DiffLayout,           // Inline | SideBySide
    pub model: Option<DiffModel>,
    pub request: u64,
    pub scroll_row: f32,
    pub expanded_folds: Vec<u32>,
    pub search: Option<ViewerSearch>,
}
```

- `diff-worker` es un hilo propio con cola de tamaño 1 por vista: una petición nueva para la misma vista sustituye a la pendiente.
- `git show` con `GIT_OPTIONAL_LOCKS=0`, `CREATE_NO_WINDOW` y timeout de 5 s (reutiliza `run_git`).

### Editores (`src/files/editors.rs`)

```rust
pub struct EditorSpec {
    pub id: &'static str,             // "vscode", "jetbrains:idea", …
    pub name: &'static str,
    pub path_names: &'static [&'static str],
    pub line_args: &'static [&'static str], // con {path} y {line}
    pub terminal: bool,
}

pub struct DetectedEditor { pub id: String, pub name: String, pub program: PathBuf, pub terminal: bool }

pub enum OpenTarget<'a> { Folder(&'a Path), File(&'a Path), FileAt(&'a Path, u32) }

pub fn detect() -> Vec<DetectedEditor>;   // hilo editor-detect
pub fn command_for(editor: &DetectedEditor, target: OpenTarget) -> (PathBuf, Vec<OsString>);
```

### Configuración (`src/config/mod.rs`)

```rust
pub struct Config {
    // …campos actuales; `editor` es el editor de entrada de SPEC 08…
    pub external_editor: ExternalEditorConfig,
    pub files: FilesConfig,
    pub diff: DiffConfig,
}

pub struct ExternalEditorConfig {
    pub preferred: String,            // "auto" (default), id de la tabla, o "custom"
    pub custom: Option<CustomEditor>,
}

pub struct CustomEditor {
    pub program: PathBuf,
    pub args_folder: Vec<String>,     // default: ["{path}"]
    pub args_file: Vec<String>,       // default: ["{path}"]
    pub args_line: Vec<String>,       // default: ["{path}"]
    pub terminal: bool,               // default: false
}

pub struct FilesConfig {
    pub show_hidden: bool,            // default: true
    pub respect_gitignore: bool,      // default: true
}

pub struct DiffConfig {
    pub default_view: DiffDefaultView, // "auto" (default) | "inline" | "side_by_side"
}
```

Ejemplo en `config.json`:

```json
{
  "external_editor": {
    "preferred": "custom",
    "custom": {
      "program": "C:/Tools/MyEditor/editor.exe",
      "args_line": ["--goto", "{path}:{line}"]
    }
  },
  "files": {"show_hidden": true, "respect_gitignore": true},
  "diff": {"default_view": "auto"}
}
```

- Sin subir `version` de `config.json`: todas las claves tienen default. Un id desconocido en `preferred` da un aviso y usa `auto`.
- Argumentos como lista, sin pasar por un shell (sin problemas de comillas).
- `schemas/config.schema.json` regenerado; `docs/configuration.md` documenta las tres secciones.

### Tema (`src/config/theme.rs`)

```rust
pub struct UiTokens {
    // …actuales…
    #[serde(default)] pub diff_added_bg: Option<Rgb>,
    #[serde(default)] pub diff_deleted_bg: Option<Rgb>,
    #[serde(default)] pub diff_added_word: Option<Rgb>,
    #[serde(default)] pub diff_deleted_word: Option<Rgb>,
    #[serde(default)] pub syntax: Option<SyntaxTokens>, // cada campo opcional
}

pub struct SyntaxTokens {
    pub comment: Option<Rgb>, pub string: Option<Rgb>, pub number: Option<Rgb>,
    pub keyword: Option<Rgb>, pub function: Option<Rgb>, pub r#type: Option<Rgb>,
    pub parameter: Option<Rgb>, pub punctuation: Option<Rgb>, pub heading: Option<Rgb>,
}
```

| Token               | Derivación                           |
| ------------------- | ------------------------------------ |
| `diff_added_bg`     | `mix(background, git_added, 0.15)`   |
| `diff_deleted_bg`   | `mix(background, git_deleted, 0.15)` |
| `diff_added_word`   | `mix(background, git_added, 0.35)`   |
| `diff_deleted_word` | `mix(background, git_deleted, 0.35)` |
| `syntax.*`          | la tabla de ámbitos de «Alcance»     |

- Sin subir `version` del tema. El editor de temas los lista como opcionales con `auto`. `schemas/theme.schema.json` y `docs/themes.md` actualizados.
- Test de contraste: `foreground` sobre `diff_*_bg` y `diff_*_word` ≥ 4,5 en todos los temas incluidos.

### Acciones y estado de UI

```rust
// src/bindings.rs
pub enum Action { /* … */ ToggleFiles, OpenInEditor, OpenChanges /* nueva */ }

// src/ui/sidebar.rs
pub enum SidebarSection { Sessions, Files, Changes }

// src/ui/state.rs (WidgetId, añadidos)
SidebarSectionTab(SidebarSection), FileRow(NodeId), ChangeRow(u32),
ViewerAction(ViewerAction), DiffModeSelect(DiffMode), ContextMenuItem(u16),
```

- `SidebarState` gana `section: SidebarSection`, `files: FileTree`, `expanded: HashSet<NodeId>`, `rows: Vec<FlatRow>`, `files_scroll_y` y `changes_scroll_y`. El filtro se guarda por sección.
- `Action::COUNT` pasa a 42; los comentarios «Reserved for SPEC 12/13» se corrigen.

### Benchmark (`src/bench.rs`)

```rust
pub enum BenchKind { Throughput, Drawing, Typing, Files }

pub struct FilesBenchReport {
    pub tree_first_rows_ms: f64,      // abrir Files en el repo sintético hasta pintar las primeras filas
    pub index_50k_ms: f64,            // índice completo de 50 000 archivos (fuera del UI)
    pub open_10k_lines_ms: f64,       // abrir un .rs de 10 000 líneas hasta el primer frame
    pub scroll_frame_p99_ms: f64,     // scroll continuo de principio a fin del archivo
    pub diff_large_ms: f64,           // diff de un archivo de 10 000 líneas con 1 000 cambios
    pub ui_frame_p99_during_index_ms: f64,
}
```

- `xlr8 --bench files` genera en un directorio temporal un repo git con 50 000 archivos en 2 000 carpetas y un `.rs` de 10 000 líneas, y lo borra al acabar.

## Plan de implementación

1. **Dependencias y esqueleto.** `ignore`, `syntect` (sin `default-features`; `parsing`, `regex-fancy`), `two-face` (`syntect-fancy`) y `similar` en `Cargo.toml`. Módulos `src/files/` y `src/ui/files/`, `src/ui/viewer/` vacíos. Medir el tamaño del binario release antes y después en `docs/PERFORMANCE.md`. Build verde en CI.
2. **Configuración y tema.** `ExternalEditorConfig`, `FilesConfig`, `DiffConfig`, tokens `diff_*` y `syntax`, derivación, esquemas, `docs/configuration.md`, `docs/themes.md`. Tests de parseo, defaults, derivación y contraste. Sin efecto visual.
3. **Acciones.** `OpenChanges` con defaults por plataforma, entradas de paleta, test de conflictos de atajos actualizado, `docs/shortcuts.md`. Las acciones aún solo registran en el log.
4. **`fs-worker` y árbol.** `FileTree`, `ListDir` con `ignore`, `DirListed`, aplanado de filas, orden, truncado a 5 000. Tests con un directorio temporal: `.gitignore` respetado, ocultos según `show_hidden`, orden, symlinks no expandidos.
5. **Sección Files en el lateral.** Conmutador de secciones, botón de la barra superior activo, `toggle_files`, modo `tabs`, filas con iconos y colores por extensión (iconos Lucide nuevos), teclado, estado vacío, «Go to repo root».
6. **Estado git por archivo.** `query_changes` en `git-worker`, parser de `porcelain=v2 -z` (ordinarias, renombrados, conflictos, untracked) y `numstat -z`, `ChangesUpdated`, insignias en el árbol con propagación a carpetas. Tests de parser y de integración con un repo temporal real.
7. **Sección Changes.** Agrupación Staged/Unstaged, `+N −M`, totales, insignia del conmutador, estados vacíos. `open_changes` abre la sección.
8. **Watcher.** `src/files/watch.rs` con `notify` no recursivo, tope 256, debounce 200 ms, relistado por carpeta, petición de `query_changes`, fallback sin watcher. Test con un directorio temporal (crear, borrar, renombrar).
9. **Filtro e índice.** `BuildIndex` con progreso por lotes, generación cancelable, tope 50 000, coincidencia difusa con resaltado. Tests de cancelación y truncado.
10. **Menú contextual y revelar.** `src/ui/context_menu.rs`, Copy path/relative path, `src/files/reveal.rs` por SO con fallback. Prueba manual en los tres SO.
11. **Detección de editores y abrir.** `src/files/editors.rs` con la tabla, PATH + rutas típicas, `command_for`, lanzamiento sin consola, editores de terminal en pestaña nueva, `auto`/`custom`, toasts, página de ajustes Files con «Rescan». Tests de `command_for` (cada editor, con y sin línea, carpeta) y de detección con un PATH falso en un directorio temporal.
12. **Vista sustituta y visor plano.** `TabView`, cabecera, `FileLoaded`, detección de binario/enorme y estados vacíos, números de línea, scroll vertical/horizontal, selección y copia, ir a línea, recarga por watcher. `open_in_editor` con archivo y línea. Sin resaltado todavía.
13. **Resaltado.** `highlight-worker`, carga perezosa del `SyntaxSet`, detección de sintaxis, puntos de control cada 256 líneas, caché por línea, tope de 50 ms, mapeo de ámbitos a colores del tema. Tests: mismos tramos resaltando de corrido y desde un punto de control; detección por extensión, nombre y shebang.
14. **Búsqueda en el visor.** Campo, `Search` en el worker, contador, siguiente/anterior, resaltado de coincidencias, mayúsculas conmutables. Tests de búsqueda (multibyte, sin resultados, tope 10 000).
15. **Modelo de diff.** `src/files/diff.rs`: lectura de HEAD/índice/working con `git show`, los tres modos, untracked, borrado, renombrado, repo sin commits, `similar` Patience con contexto 3, plegado, intra-línea por palabras con tope de 4 000 caracteres, filas inline y lado a lado. Tests con textos fijos y con un repo temporal real.
16. **Vista de diff.** `diff-worker`, inline y lado a lado con scroll enlazado, colores, resaltado de sintaxis encima, pliegues desplegables, selector de modo, `Alt+V`, `diff.default_view`, conmutar archivo/diff conservando la línea, búsqueda.
17. **Navegación por hunks.** `F7`/`Shift+F7`, `]`/`[`, «Hunk i / N», marcas en la pista de la scrollbar. Recalcular al cambiar el archivo.
18. **Benchmark.** `--bench files` con el repo sintético; resultados en `docs/PERFORMANCE.md`.
19. **Cierre.** Capturas en `docs/images/spec-13/` (Files, Changes, visor, diff inline y lado a lado, menú contextual, ajustes Files) en xlr8 Dark y xlr8 Light; `README.md` con capturas; `CHANGELOG.md` `## [0.14.0]` con enlaces de comparación; `docs/ROADMAP.md` (13 → Implementado y lo fuera de alcance); versión `0.14.0` en `Cargo.toml`; estado `Implementado`.

## Criterios de aceptación

**Panel de archivos:**

- [ ] El botón Files de la barra superior y `Ctrl+Shift+E` (`Cmd+Shift+E`) abren y cierran el lateral en Files, también con `layout.mode: "tabs"`.
- [ ] El árbol muestra el cwd de la pestaña activa y cambia al cambiar de pestaña o hacer `cd`.
- [x] Un archivo listado en `.gitignore` no aparece; con `files.respect_gitignore: false` sí aparece (test).
- [ ] Una carpeta con 6 000 archivos muestra 5 000 filas y la fila «1000 more — filter to find».
- [ ] El árbol se navega solo con teclado (`↑`, `↓`, `→`, `←`, `Enter`, `Shift+F10`).
- [ ] Crear, borrar y renombrar un archivo desde la terminal en una carpeta expandida actualiza el árbol en menos de 1 s sin acción del usuario.
- [ ] Un archivo modificado, uno añadido, uno borrado, uno untracked, uno renombrado y uno en conflicto muestran `M`, `A`, `D`, `?`, `R` y `U`; su carpeta muestra el punto del más grave (test del parser + prueba manual).
- [ ] Escribir en el filtro encuentra un archivo en una carpeta nunca expandida de un repo de 50 000 archivos.
- [ ] El menú contextual copia la ruta absoluta y la relativa, revela el archivo seleccionado en el explorador del SO (Windows, macOS y Linux con GNOME o KDE) y abre en el editor.

**Changes:**

- [x] Changes lista cada archivo cambiado con `+N −M` correctos frente a `git diff --numstat` y los agrupa en Staged y Unstaged (test de integración con repo temporal).
- [ ] `Ctrl+Shift+G` (`Cmd+Shift+G`) abre Changes y el diff del primer archivo; sin cambios muestra «Working tree clean».
- [ ] Fuera de un repo, Changes muestra «Not a git repository» y el árbol no muestra insignias.

**Visor:**

- [ ] Un `.rs` de 10 000 líneas se abre con números de línea y resaltado de las líneas visibles; el resaltado de una línea es idéntico resaltando de corrido o desde un punto de control (test).
- [ ] Un archivo con NUL en los primeros 8 KB muestra «Binary file» y no se carga entero.
- [ ] Un archivo de 6 MB muestra «Large file» y «Open without highlighting» lo abre en texto plano.
- [ ] Un archivo sin sintaxis conocida se ve en texto plano sin errores.
- [ ] `Ctrl+F` encuentra todas las coincidencias, muestra «i / N» y `Enter`/`Shift+Enter` recorren; `Aa` distingue mayúsculas.
- [ ] Cambiar el archivo desde la terminal recarga el visor manteniendo la línea visible.
- [ ] Cambiar de tema recolorea el visor sin volver a resaltar.
- [ ] `Esc` cierra la vista y la grid vuelve con la salida que llegó mientras tanto.

**Diff:**

- [x] All, Unstaged y Staged muestran lo mismo que `git diff HEAD`, `git diff` y `git diff --cached` para ese archivo (test de integración comparando hunks).
- [ ] Un archivo untracked se ve entero como añadido; uno borrado, entero como eliminado; uno renombrado muestra «old → new».
- [x] En un repo sin commits, All y Staged comparan con vacío sin errores.
- [ ] Inline y lado a lado se conmutan con `Alt+V` y con el botón; en lado a lado las dos columnas hacen scroll juntas.
- [x] Las palabras cambiadas dentro de una línea se marcan con `diff_*_word` (test del modelo).
- [ ] `F7`/`Shift+F7` y `]`/`[` saltan entre hunks y la cabecera muestra «Hunk i / N».
- [ ] «⋯ N unchanged lines» se despliega con clic.
- [ ] El botón Diff/File conmuta entre visor y diff conservando la línea.

**Editor externo:**

- [ ] Con VS Code instalado, `Ctrl+Shift+O` sin vista abierta abre el cwd como carpeta; con el visor abierto, abre el archivo en la línea superior visible.
- [x] `command_for` da los argumentos de la tabla para cada editor, con y sin línea, y para carpeta (test).
- [ ] Un editor instalado fuera del PATH en su ruta típica se detecta (prueba manual en Windows con VS Code de usuario y en macOS con `/Applications`).
- [ ] `external_editor.preferred: "nvim"` abre Neovim en una pestaña nueva de xlr8 en la línea pedida.
- [x] `external_editor.preferred: "custom"` usa `program` y `args_line` sin pasar por un shell (test).
- [ ] Sin editores detectados, abre con la app por defecto del SO y muestra el toast.
- [ ] En Windows no parpadea ninguna consola al abrir editores, revelar o consultar git.
- [ ] La página de ajustes Files muestra los editores detectados con su ruta y «Rescan» vuelve a detectar.

**Configuración y tema:**

- [ ] `external_editor`, `files` y `diff` están en `schemas/config.schema.json` (test `schemas_up_to_date`), en `docs/configuration.md` y en la página Files, y se aplican en caliente.
- [x] Un tema sin los tokens nuevos carga sin avisos y deriva los valores de la tabla (test).
- [x] `foreground` sobre `diff_*_bg` y `diff_*_word` pasa ≥ 4,5 en todos los temas incluidos (test).

**Rendimiento (`xlr8 --bench files`, release, en `docs/PERFORMANCE.md`):**

- [ ] Abrir Files en el repo de 50 000 archivos pinta las primeras filas en menos de 100 ms y ningún frame de UI pasa de 16 ms mientras se construye el índice (`ui_frame_p99_during_index_ms` < 8 ms).
- [ ] Abrir el `.rs` de 10 000 líneas da el primer frame en menos de 150 ms (con el `SyntaxSet` ya cargado) y el scroll de principio a fin mantiene `scroll_frame_p99_ms` < 8 ms.
- [ ] El diff de 10 000 líneas con 1 000 cambios se calcula en el `diff-worker` en menos de 300 ms y el hilo de UI no se bloquea mientras tanto.
- [ ] CPU 0 % en reposo con el lateral en Files, el visor abierto y el watcher activo.
- [ ] `first_frame_ms` no crece más de 10 ms (el `SyntaxSet` no se carga al arrancar) y el binario release crece como mucho 6 MB frente a v0.13.1.
- [ ] `xlr8 --bench` mantiene el frame time p99 < 8 ms con la grid llena.

**Cierre:**

- [ ] `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows y Ubuntu (CI) y el build pasa en macOS.
- [ ] Versión `0.14.0` en `Cargo.toml`, `## [0.14.0] - fecha` con enlaces de comparación en `CHANGELOG.md`, `README.md` con capturas, `docs/ROADMAP.md`, `docs/configuration.md`, `docs/themes.md` y `docs/shortcuts.md` actualizados.

## Desviaciones aprobadas

- **Filas del árbol:** `FlatRow` lleva además `more` (la fila «N more — filter to find» de una carpeta truncada).
- **Página Files:** el selector de editor muestra un nombre por opción; los editores detectados con su ruta (`CAPTION`) se listan debajo, junto a «Rescan» (el desplegable del toolkit tiene una línea por opción).
- **Documento:** sin el campo `syntax` (la sintaxis la detecta `highlight-worker`, que es quien tiene las gramáticas; por eso `HighlightRequest::Open` lleva la ruta) y con `max_columns` (el ancho del scroll horizontal, calculado en `fs-worker`).
- **Puntos de control del resaltado:** `ParseState` más la pila de ámbitos (`ScopeStack`) en lugar del `HighlightState` de syntect, que exige un tema `.tmTheme`. La caché LRU de líneas vive en la vista (hilo de UI); el worker guarda solo los puntos de control. En builds de depuración el tope de 50 ms se multiplica por 20.
- **Búsqueda:** `FsRequest::Search` lleva el texto (`Arc<str>`) y los inicios de línea en lugar de un `DocId` (`fs-worker` no guarda documentos). En el diff busca sobre las filas del modo actual.
- **Diff:** las líneas se comparan sin su `\n`, así que un salto final añadido o quitado no cuenta como cambio. `DiffModel` lleva además los inicios de línea de cada lado. Changes y «Open diff» abren el modo All (el predeterminado).
- **Visor:** abrir un archivo da el teclado al visor. El watcher relista la carpeta del archivo abierto; la recarga conserva el documento si el texto no cambió.
- **«Show diff» en el visor:** aparece cuando el archivo tiene cambios conocidos, y esos se consultan mientras el lateral muestra Files o Changes.
- **Benchmark:** `--bench files` añade un objeto `files` (`FilesBenchReport`) al informe habitual. El paso del índice escribe `file1` en el filtro; el de scroll avanza 10 líneas por frame sin scroll suave.

## Decisiones

- **Sí:** Files y Changes como secciones del lateral existente. Reutilizan ancho, redimensionado, animación y búsqueda de SPEC 07/12.
- **No:** un drawer derecho propio. Resta ancho a la grid por los dos lados y duplica el código del lateral.
- **No:** Sessions y Files apilados en el mismo lateral. Ninguno de los dos tiene espacio útil.
- **Sí:** la vista de archivo y de diff sustituye a la grid de la pestaña. Da todo el ancho al código sin implementar splits.
- **No:** modal de nivel 3. Tapa el cromo y no deja cambiar de pestaña con la vista abierta.
- **No:** panel dividido terminal/visor. Es la mitad de los splits, fuera de alcance desde SPEC 12.
- **Sí:** la vista vive en cada `Tab` y el PTY no cambia de tamaño al abrirla. Volver a la terminal no hace reflow ni manda `SIGWINCH`.
- **Sí:** `syntect` + `two-face`. Rust puro (sin compilador de C en los tres SO), unas 200 gramáticas precompiladas en un solo crate, y un estado de parseo por línea que permite puntos de control y resaltar solo el rango visible. Peso estimado +2–4 MB.
- **No:** `tree-sitter`. Más preciso, pero cada lenguaje es una gramática C que se compila con `cc`, el binario crece mucho con decenas de lenguajes y parsea el archivo entero. Su ventaja (reparseo incremental al editar) no aplica a un visor de solo lectura.
- **No:** un lexer propio como el del editor de entrada. Calidad pobre y mantenimiento por lenguaje.
- **Sí:** colores de sintaxis mapeados a los 16 ANSI y tokens del tema activo, con `ui.syntax.*` opcional. Encaja con cualquier tema de usuario sin mantener temas `.tmTheme`.
- **No:** temas `.tmTheme` de `two-face`. No casan con los temas de xlr8 ni con los de terceros.
- **Sí:** `SyntaxSet` cargado de forma perezosa en un hilo. Cargarlo al arrancar costaría decenas de ms en `first_frame_ms`.
- **Sí:** git CLI para obtener los contenidos y la lista de cambios, y `similar` para calcular el diff. El CLI ya está en SPEC 06 (worktrees, `.gitconfig`, `fsmonitor`); `similar` es Rust puro, ligero, da hunks e intra-línea, y permite construir la vista lado a lado sin parsear el formato unificado.
- **No:** solo git CLI con `git diff` unificado. Habría que calcular el intra-línea aparte igualmente y reconstruir la vista lado a lado desde el parche.
- **No:** `gix`. Descartado en SPEC 06 por peso de compilación y casos borde.
- **Sí:** tres modos de diff (All, Unstaged, Staged), All por defecto. All responde «qué cambió desde el último commit», lo que más interesa tras trabajar con una IA.
- **Sí:** `notify` no recursivo sobre la raíz y las carpetas expandidas, con tope de 256. Un watcher recursivo en un repo de 50 000 archivos agota los límites de inotify en Linux.
- **No:** sin watcher. Se perderían los cambios de un agente que escribe mientras el usuario mira el árbol.
- **Sí:** índice de rutas en segundo plano solo cuando se usa el filtro, con tope de 50 000. El árbol perezoso no paga el recorrido completo si nadie busca.
- **Sí:** menú contextual como componente reutilizable. Accesible por teclado; los botones al hover no caben en filas estrechas.
- **Sí:** clic en archivo con cambios abre el diff desde Changes y el visor desde Files, con botón para conmutar. Cada sección abre lo que su nombre promete.
- **Sí:** `external_editor` en `config.json`, no `editor`. La clave `editor` ya es el editor de entrada de SPEC 08.
- **Sí:** editor personalizado con programa y listas de argumentos, sin shell. Evita problemas de comillas en los tres SO.
- **Sí:** editores de terminal (Neovim, Vim, Helix) en una pestaña nueva de xlr8. Lanzarlos sueltos no tiene terminal donde dibujar.
- **Sí:** sin editores detectados, la app por defecto del SO. Abrir algo es mejor que fallar en silencio.
- **Sí:** página de ajustes Files nueva. Explorador, diff y editor externo no encajan en las páginas existentes.
- **Sí:** iconos Lucide genéricos coloreados por extensión. Sin primitiva de imágenes y sin el coste de logos por lenguaje.
- **No:** persistir carpetas expandidas o la vista abierta. Lo decide SPEC 14 con el resto del estado de sesión.
- **Sí:** el visor es de solo lectura (decisión cerrada del usuario). Editar se hace en el editor externo.

## Riesgos

| Riesgo                                                                                    | Mitigación                                                                                                                              |
| ----------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| `two-face` añade más peso al binario del estimado                                         | Se mide en el paso 1. Si pasa de 6 MB, se usa el conjunto por defecto de `syntect` (`default-syntaxes`) y se registra la desviación.    |
| Gramáticas con expresiones regulares patológicas bloquean el `highlight-worker`           | Tope de 50 ms por trozo de 256 líneas: el archivo pasa a texto plano. El hilo de UI nunca espera al resaltado.                          |
| `notify` en Windows con muchas carpetas abiertas consume handles                          | Tope de 256 carpetas observadas; las más antiguas se sueltan.                                                                           |
| Límites de inotify en Linux (`max_user_watches`)                                          | Watcher no recursivo con tope; si `notify` falla, aviso en el log y refresco por disparadores de SPEC 06.                               |
| `git status --untracked-files=all` es lento en repos enormes                              | Timeout de 5 s, generación y debounce del `git-worker`; se conserva el último estado válido.                                            |
| Lanzar `.cmd` en Windows con argumentos con caracteres especiales (escapado de `cmd.exe`) | La std de Rust escapa o rechaza esos argumentos; si `spawn` falla, toast `Error` con el motivo y la opción de `custom` con el `.exe`.   |
| Linux sin servicio `FileManager1` en D-Bus                                                | Fallback a abrir la carpeta padre con la app por defecto.                                                                               |
| Rutas de instalación de editores cambian entre versiones                                  | Siempre se mira primero el PATH; `custom` cubre el resto; la tabla vive en un solo archivo.                                             |
| Archivos con codificaciones distintas de UTF-8/UTF-16                                     | Se muestran con `U+FFFD`; la búsqueda y el diff trabajan sobre el texto decodificado. Sin detección de codificación (fuera de alcance). |
| El atlas de glifos se llena al pintar mucho código con negrita y colores                  | El color no afecta al atlas (es por instancia); la negrita solo en `markup.heading`. El atlas ya crece y se purga (SPEC 02).            |

## Qué **no** entra en esta spec

- Editar archivos dentro de xlr8.
- Stage, unstage, descartar o commit desde la UI.
- Crear, renombrar, mover o borrar archivos desde el árbol.
- Diff frente a ramas o commits, historial y blame.
- Vista de imágenes y Markdown renderizado.
- Splits.
- Persistir el estado del explorador o de la vista.
- Búsqueda global de texto en el proyecto.
- Plegado de código, minimapa y logos por lenguaje.

Cada uno de esos, si llega, va en su propia spec.
