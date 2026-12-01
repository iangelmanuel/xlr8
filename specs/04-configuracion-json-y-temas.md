# SPEC 04 — Configuración JSON y temas

> **Estado:** Implementado (v0.5.0)
> **Depende de:** SPEC 02
> **Fecha:** 2026-11-30
> **Objetivo:** Cargar las preferencias desde `config.json` y los temas desde `themes/*.json`, aplicarlos en caliente al guardar y poder exportarlos e importarlos como un único `xlr8-settings.json`.

## Por qué existe esta spec

Hoy la fuente (15 px, Cascadia Mono/Consolas/Menlo), el padding (4 px), el cursor, el scrollback (10 000 líneas), la paleta (GitHub Dark en `src/renderer/palette.rs`), los colores de búsqueda, overlay, scrollbar y bell, y los atajos (`src/bindings.rs`) están en código.
SPEC 03 dejó además pendientes de configurar el aviso de pegado, los separadores de palabra, Option como Meta y copiar al seleccionar.

Las specs de UI siguientes (06, 07, 10) leen sus tokens, escala y atajos de aquí, así que el formato tiene que nacer versionado, tolerante a errores y documentado con un JSON Schema.

Todo respeta la prioridad de xlr8: arrancar sin `config.json` no puede costar más de 5 ms, leer y parsear en caliente ocurre fuera del hilo de UI, y la recarga se ve en menos de 100 ms.

## Alcance

**Dentro:**

- **Rutas** (`src/config/paths.rs`, crate `dirs` para home y carpetas conocidas):

  | SO      | Configuración (`config.json`, `themes/`, esquemas) | Datos (session/history/stats, specs futuras)   |
  | ------- | -------------------------------------------------- | ---------------------------------------------- |
  | Windows | `%APPDATA%\xlr8`                                   | `%LOCALAPPDATA%\xlr8`                          |
  | Linux   | `$XDG_CONFIG_HOME/xlr8`, o `~/.config/xlr8`        | `$XDG_DATA_HOME/xlr8`, o `~/.local/share/xlr8` |
  | macOS   | `$XDG_CONFIG_HOME/xlr8`, o `~/.config/xlr8`        | `~/Library/Application Support/xlr8`           |
  - El directorio de datos solo se define (`paths::data_dir()`); esta spec no lo crea ni escribe en él.
  - Si no se puede determinar el home, `log::warn`, xlr8 arranca con los defaults y sin recarga en caliente.

- **`config.json`** (preferencias), con `"$schema"` y `"version": 1`:
  - `font`: `family` (`null` = lista por plataforma actual), `size` (px lógicos, 15), `line_height` (múltiplo, 1.2), `weight` (400) y `bold_weight` (700).
  - `ui_scale` (1.0): se valida y se guarda; no afecta al render hasta SPEC 06.
  - `padding` (px lógicos, 4).
  - `cursor`: `shape` (`"block"` | `"beam"` | `"underline"`, `block`) y `blink` (`false`). DECSCUSR de las apps sigue teniendo prioridad; la config es el estilo por defecto.
  - `scrollback_lines` (10 000).
  - `theme`: nombre del tema activo (`"xlr8 Dark"`).
  - `default_profile` (`null`): se valida y se guarda; lo usa SPEC 05.
  - `behavior`: `copy_on_select` (`false`, en todos los SO; PRIMARY en Linux sigue igual), `paste_warn_multiline` (`true`), `option_as_meta` (`"none"` | `"both"` | `"left"` | `"right"`, `none`; solo macOS, ignorado en el resto) y `word_separators` (los `SEMANTIC_ESCAPE_CHARS` de `alacritty_terminal`).
  - `keybindings`: mapa acción → combinación que solo guarda cambios sobre los defaults de SPEC 03 por plataforma; las secciones `windows`, `linux` y `macos` sobreescriben al mapa general en su SO; `null` desactiva un atajo.
- **`themes/<archivo>.json`** (solo tema), con `"$schema"` y `"version": 1`:
  - `name`, `author`, `variant` (`"dark"` | `"light"`).
  - `ansi`: los 16 colores con nombre (`black` … `bright_white`).
  - `foreground`, `background`, `cursor`, `cursor_text`, `selection_background`, `selection_foreground` (`null` = no cambia el primer plano, como hoy).
  - `search_match`, `search_match_text`, `search_current`, `search_current_text` (hoy constantes de SPEC 03).
  - `ui`: `surface`, `surface_elevated`, `border`, `accent`, `text_muted`, `success`, `error`, `warning`, `git_added`, `git_deleted`.
  - Colores como `"#rrggbb"`. Los campos que faltan salen del tema base de su `variant` (xlr8 Dark o xlr8 Light).
  - Colores derivados (sin token propio): fila overlay = `ui.surface_elevated` con texto `foreground` y error `ui.error`; scrollbar = `ui.text_muted` al 50 % de alfa; flash del bell = `foreground` al 10 % de alfa.
  - Los colores 16–255 (cubo y grises) se siguen calculando; OSC 4/10/11 de las apps siguen ganando al tema.
  - El tema se identifica por `name` (sin distinguir mayúsculas), no por el nombre del archivo. Si un tema de usuario se llama igual que uno incluido, gana el del usuario (`log::info`).
- **Temas incluidos** en el binario (`include_str!` desde `assets/themes/`), 10 en total:
  - Propios: **xlr8 Dark** (la paleta actual, por defecto), **xlr8 Light**, **xlr8 Mono** y **xlr8 Mono Light** (texto y UI en negro/gris/blanco; color solo en los 16 ANSI, algo desaturados, y en éxito/error/aviso/git).
  - De terceros: **Catppuccin Mocha**, **Catppuccin Latte**, **Dracula**, **Nord**, **Gruvbox Dark** y **Tokyo Night**. Antes de incluir cada uno se verifica su licencia en el repositorio oficial; si no es MIT o compatible, se descarta y se registra como desviación. Sus avisos de licencia van en `assets/themes/LICENSES.md`.
- **Parseo tolerante** (`src/config/mod.rs`, `src/config/theme.rs`):
  - JSON estricto (sin comentarios). Un error de sintaxis invalida el archivo entero.
  - Con sintaxis válida, cada campo se lee por separado: tipo incorrecto → default de ese campo + aviso; número fuera de rango → se recorta al rango + aviso; clave desconocida → se ignora + aviso. El resto del archivo se aplica.
  - Rangos: `font.size` 6–72, `font.line_height` 1.0–2.0, pesos 100–900, `ui_scale` 0.5–3.0, `padding` 0–64, `scrollback_lines` 0–100 000.
  - `font.family` no instalada → aviso y lista por plataforma.
  - `theme` inexistente → aviso y xlr8 Dark.
- **Versionado y migración:** `CONFIG_VERSION = 1` y `THEME_VERSION = 1`. Antes de leer los campos, una cadena de migraciones `Value → Value` lleva el documento desde su `version` a la actual (vacía en v1). Sin `version` = 1. Una `version` mayor que la soportada carga igual en modo tolerante, con el aviso `written by a newer xlr8`.
- **JSON Schema** con `schemars`:
  - `schemas/config.schema.json` y `schemas/theme.schema.json` en el repo; un test comprueba que coinciden con los tipos (`UPDATE_SCHEMAS=1 cargo test schemas` los regenera).
  - xlr8 los escribe en el directorio de configuración (`config.schema.json`, `theme.schema.json`) solo si su contenido cambió.
  - `"$schema": "./config.schema.json"` en `config.json` y `"$schema": "../theme.schema.json"` en los temas de usuario.
- **Primer arranque:** en un hilo `config-init`, sin bloquear el arranque: crea el directorio de configuración y `themes/`, escribe los esquemas y, si no existe `config.json`, uno mínimo: `{ "$schema": "./config.schema.json", "version": 1 }`. Escritura atómica (`.tmp` + `rename`). Un fallo se registra con `log::warn` y la app sigue.
- **Arranque:** `main` lee `config.json` y resuelve el tema activo de forma síncrona antes del primer frame (sin tema equivocado en pantalla). Sin `config.json` y sin `themes/`, no se toca más disco que dos `stat`.
- **Recarga en caliente** (`src/config/watcher.rs`):
  - Hilo `config-watch` con `notify` (`RecommendedWatcher`, no recursivo) sobre el directorio de configuración y `themes/`. Se ignoran `.tmp`, `.bak` y los esquemas.
  - Debounce: tras el primer evento, se espera a 25 ms sin eventos nuevos.
  - El hilo lee y parsea `config.json` y los temas, resuelve los `Settings` y los envía con `UserEvent::SettingsReloaded`. Error de sintaxis → `UserEvent::SettingsError` y se mantienen los últimos `Settings` válidos.
  - El hilo de UI solo compara y aplica. Si los `Settings` resueltos no cambian, no hace nada (ni redraw).
  - Si `notify` no puede arrancar, `log::warn` y xlr8 sigue sin recarga en caliente.
- **Aplicar sin reiniciar** (`App::apply_settings`):
  - Fuente (familia, tamaño, line-height, pesos) o padding → nuevas métricas de celda, atlas vacío, resize de `Term` y del PTY, daño completo.
  - Tema → paleta nueva, color de limpieza nuevo, daño completo.
  - Cursor → estilo por defecto (`Term::set_options`) y parpadeo.
  - `scrollback_lines` y `word_separators` → `Term::set_options`. Reducir el scrollback descarta las líneas más antiguas.
  - Atajos → `Keymap` nuevo.
  - `option_as_meta` → `Window::set_option_as_alt` (winit, solo macOS).
  - `copy_on_select` y `paste_warn_multiline` → flags en `App`.
- **Avisos visibles:** errores y avisos de una recarga van a `log::warn` y a la fila overlay de SPEC 03 durante 5 s (`config.json: <primer aviso> (+N more)`, texto en `ui.error`), con un único redraw al ocultarse. Si la fila está ocupada (búsqueda o aviso de pegado), el mensaje solo va al log. SPEC 06 lo cambia por un toast.
- **Atajos configurables** (`src/bindings.rs`):
  - Acciones: `copy`, `paste`, `copy_or_interrupt`, `open_search`, `scroll_page_up`, `scroll_page_down`, `scroll_top`, `scroll_bottom`.
  - Combinación: `"ctrl+shift+c"`; modificadores `ctrl`, `shift`, `alt` (alias `option`), `cmd` (alias `super`); teclas `a`–`z`, `0`–`9`, `f1`–`f24`, `pageup`, `pagedown`, `home`, `end`, `insert`, `delete`, `up`, `down`, `left`, `right`, `enter`, `tab`, `escape`, `space`, `backspace`, `plus`, `minus` y signos de un carácter (`,`, `.`, `/`…). Sin distinguir mayúsculas.
  - Coincidencia exacta de modificadores, comparando la tecla sin modificadores (`key_without_mods`), así que Ctrl+Alt (AltGr) no dispara un atajo Ctrl.
  - Combinación inválida o acción desconocida → aviso y se mantiene el default. Dos acciones con la misma combinación → aviso; gana la primera en el orden de la lista anterior.
  - `Keymap` = `HashMap<(KeyId, ModMask), Action>`: una búsqueda O(1) por pulsación.
  - Las reglas de SPEC 03 siguen igual (scroll solo fuera de `ALT_SCREEN`, Ctrl+C sin selección va al PTY).
- **Exportar/importar** (`src/config/transfer.rs`):
  - Formato de `xlr8-settings.json`: `{ "format": 1, "app_version": "0.5.0", "config": <config.json tal cual>, "themes": [<cada tema de themes/>] }`.
  - Exportar: `config` es el contenido de `config.json` (o `{ "version": 1 }` si no existe); `themes` son todos los archivos válidos de `themes/` (incluidos los que sobreescriben un tema incluido). Un `config.json` con error de sintaxis aborta el export.
  - Importar: valida todo antes de escribir (sintaxis, `format`, config y cada tema con `name`). Si algo falla, no toca nada. Si todo es válido: `config.json` → `config.json.bak`, cada tema se escribe en `themes/<slug(name)>.json` y el archivo que ocupe ese nombre o tenga ese `name` pasa a `.bak`. Escrituras atómicas. Los avisos de campos se imprimen pero no abortan.
  - Si xlr8 está abierto, el watcher aplica lo importado.
- **CLI:** `--export-settings <ruta>` y `--import-settings <ruta>` hacen la operación sin abrir ventana, imprimen el resultado (stdout) o el error (stderr) y salen con código 0 o 1. En Windows (binario GUI en release) se llama a `AttachConsole(ATTACH_PARENT_PROCESS)` para que la salida se vea en la consola que lo lanzó. Son excluyentes entre sí y con `--bench`.
- **Documentación:** `docs/configuration.md` (rutas, cada clave con tipo, default y rango, atajos y su sintaxis, recarga, export/import, ejemplos) y `docs/themes.md` (formato de tema, tokens, temas incluidos, cómo crear, sobreescribir y compartir un tema).
- **Dependencias nuevas:** `schemars`, `notify` y `dirs`; feature `Win32_System_Console` en `windows-sys`.

**Fuera de alcance (para specs futuras):**

- Pantalla de ajustes, galería de temas, editor JSON integrado y diálogos nativos de archivos (SPEC 10).
- Toasts (SPEC 06): hasta entonces, fila overlay y log.
- Perfiles de shell detectados y uso de `default_profile` (SPEC 05).
- Atajos de pestañas, paleta de comandos y detección de conflictos en UI (SPEC 07).
- Usar `ui_scale` en el render (SPEC 06).
- Comentarios en JSON (JSONC), varias combinaciones por acción, atajos de ratón y acordes (a `docs/ROADMAP.md`).
- Zoom de fuente con atajos (Ctrl+= / Ctrl+-) (a `docs/ROADMAP.md`).
- Cambiar automáticamente de tema con el modo claro/oscuro del SO (a `docs/ROADMAP.md`).
- Opacidad o imagen de fondo, y paleta 16–255 en el tema.
- Ver fuentes instaladas después de arrancar xlr8 (requiere reiniciar).
- Exportar historial y estadísticas (no existen aún; SPEC 09/10).

## Modelo de datos

Módulo nuevo `src/config/` y cambios en `bindings`, `renderer`, `session`, `event` y `main`:

```rust
// src/config/paths.rs
pub struct Paths {
    pub config_dir: PathBuf,   // config.json, themes/, *.schema.json
    pub data_dir: PathBuf,     // session/history/stats (specs futuras)
}
impl Paths {
    pub fn detect() -> Option<Self>;
    // Pura, para tests: el entorno y el home se inyectan.
    fn resolve(os: Os, env: impl Fn(&str) -> Option<OsString>, home: &Path) -> Self;
    pub fn config_file(&self) -> PathBuf;   // config_dir/config.json
    pub fn themes_dir(&self) -> PathBuf;    // config_dir/themes
}

// src/config/mod.rs
pub const CONFIG_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Config {
    pub version: u32,
    pub font: FontConfig,
    pub ui_scale: f32,
    pub padding: f32,
    pub cursor: CursorConfig,
    pub scrollback_lines: usize,
    pub theme: String,
    pub default_profile: Option<String>,
    pub behavior: BehaviorConfig,
    pub keybindings: KeybindingsConfig,
}

pub struct FontConfig {
    pub family: Option<String>,
    pub size: f32,
    pub line_height: f32,
    pub weight: u16,
    pub bold_weight: u16,
}

pub struct CursorConfig { pub shape: CursorShapeConfig, pub blink: bool }
pub enum CursorShapeConfig { Block, Beam, Underline }           // "block" | "beam" | "underline"

pub struct BehaviorConfig {
    pub copy_on_select: bool,
    pub paste_warn_multiline: bool,
    pub option_as_meta: OptionAsMeta,                            // "none" | "both" | "left" | "right"
    pub word_separators: String,
}

/// "keybindings": { "copy": "ctrl+shift+c", "open_search": null,
///                  "macos": { "copy": "cmd+c" } }
pub struct KeybindingsConfig {
    pub all: BTreeMap<String, Option<String>>,
    pub windows: BTreeMap<String, Option<String>>,
    pub linux: BTreeMap<String, Option<String>>,
    pub macos: BTreeMap<String, Option<String>>,
}

/// Aviso no fatal de parseo: ruta JSON del campo y mensaje.
pub struct ConfigWarning { pub path: String, pub message: String }

pub enum ConfigError {
    Io(PathBuf, std::io::Error),
    Syntax { file: PathBuf, line: usize, column: usize, message: String },
}

/// Parseo tolerante: sintaxis estricta, campos por separado.
pub fn parse_config(text: &str, warnings: &mut Vec<ConfigWarning>) -> Result<Config, serde_json::Error>;
/// Cadena de migraciones hasta CONFIG_VERSION.
fn migrate_config(value: Value, warnings: &mut Vec<ConfigWarning>) -> Value;

/// Todo lo que la app aplica: config, tema resuelto y atajos.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub config: Config,
    pub theme: Theme,
    pub keymap: Keymap,
}

/// Lectura síncrona del arranque (config.json + tema activo).
pub fn load_startup(paths: Option<&Paths>) -> (Settings, Vec<ConfigWarning>);
/// Lectura completa (watcher e import): Err solo por sintaxis o I/O.
pub fn load(paths: &Paths) -> Result<(Settings, Vec<ConfigWarning>), ConfigError>;

// src/config/theme.rs
pub const THEME_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);                          // serde: "#rrggbb"

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Theme {
    pub version: u32,
    pub name: String,
    pub author: String,
    pub variant: Variant,                                         // "dark" | "light"
    pub ansi: AnsiColors,                                         // black, red, …, bright_white
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub cursor_text: Rgb,
    pub selection_background: Rgb,
    pub selection_foreground: Option<Rgb>,
    pub search_match: Rgb,
    pub search_match_text: Rgb,
    pub search_current: Rgb,
    pub search_current_text: Rgb,
    pub ui: UiTokens,
}

pub struct UiTokens {
    pub surface: Rgb, pub surface_elevated: Rgb, pub border: Rgb, pub accent: Rgb,
    pub text_muted: Rgb, pub success: Rgb, pub error: Rgb, pub warning: Rgb,
    pub git_added: Rgb, pub git_deleted: Rgb,
}

/// Temas embebidos: (nombre, JSON). Se parsean bajo demanda.
pub const BUNDLED: &[(&str, &str)];
/// Parseo tolerante; los campos que faltan salen del tema base de `variant`.
pub fn parse_theme(text: &str, warnings: &mut Vec<ConfigWarning>) -> Result<Theme, serde_json::Error>;
/// Busca `name` en themes/ (gana el usuario) y luego en BUNDLED.
pub fn resolve(name: &str, themes_dir: Option<&Path>, warnings: &mut Vec<ConfigWarning>) -> Theme;

// src/config/watcher.rs
pub const DEBOUNCE: Duration = Duration::from_millis(25);
pub fn spawn(paths: Paths, proxy: EventLoopProxy<UserEvent>) -> Option<JoinHandle<()>>;

// src/config/transfer.rs
pub const SETTINGS_FORMAT: u32 = 1;
#[derive(Serialize, Deserialize)]
pub struct SettingsBundle {
    pub format: u32,
    pub app_version: String,
    pub config: Value,                                            // config.json tal cual
    pub themes: Vec<Value>,
}
pub fn export(paths: &Paths, out: &Path) -> Result<ExportReport, TransferError>;
pub fn import(paths: &Paths, src: &Path) -> Result<ImportReport, TransferError>;

// src/config/schema.rs
pub fn config_schema() -> String;                                 // schemars, JSON con formato estable
pub fn theme_schema() -> String;

// src/bindings.rs (reemplaza default_binding)
pub struct Keymap { map: HashMap<(KeyId, ModMask), Action> }
impl Keymap {
    pub fn defaults(platform: Platform) -> Self;                  // tabla de SPEC 03
    pub fn from_config(cfg: &KeybindingsConfig, platform: Platform, warnings: &mut Vec<ConfigWarning>) -> Self;
    pub fn lookup(&self, key: &Key, mods: Mods) -> Option<Action>;
}
pub fn parse_combo(s: &str) -> Result<(KeyId, ModMask), String>;

// src/renderer/palette.rs (las constantes pasan a datos)
pub struct Palette {
    pub ansi: [[u8; 3]; 16],
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor: [u8; 4], pub cursor_text: [u8; 4],
    pub selection_bg: [u8; 4], pub selection_fg: Option<[u8; 4]>,
    pub match_bg: [u8; 4], pub match_fg: [u8; 4],
    pub current_match_bg: [u8; 4], pub current_match_fg: [u8; 4],
    pub bar_bg: [u8; 4], pub bar_fg: [u8; 4], pub bar_error_fg: [u8; 4],
    pub scrollbar: [u8; 4],
    pub bell_flash: [u8; 4],
}
impl From<&Theme> for Palette { … }

// src/renderer/fonts.rs
pub struct FontParams { pub family: Option<String>, pub size: f32, pub line_height: f32, pub weight: u16, pub bold_weight: u16 }
impl FontSet {
    pub fn new(scale: f32, params: &FontParams) -> Self;          // escaneo de fuentes, solo al arrancar
    pub fn set_params(&mut self, params: &FontParams) -> bool;    // sin re-escanear; true si cambian las métricas
}

// src/event.rs
pub enum UserEvent {
    // … los de SPEC 03 …
    SettingsReloaded { settings: Box<Settings>, warnings: Vec<ConfigWarning>, changed_at: Instant },
    SettingsError(String),
}
```

Archivos de datos nuevos:

- `assets/themes/xlr8-dark.json`, `xlr8-light.json`, `xlr8-mono.json`, `xlr8-mono-light.json`, `catppuccin-mocha.json`, `catppuccin-latte.json`, `dracula.json`, `nord.json`, `gruvbox-dark.json`, `tokyo-night.json` y `LICENSES.md`.
- `schemas/config.schema.json` y `schemas/theme.schema.json`.

Ejemplo de `config.json`:

```json
{
  "$schema": "./config.schema.json",
  "version": 1,
  "font": {"family": "JetBrains Mono", "size": 14, "line_height": 1.25},
  "theme": "Catppuccin Mocha",
  "behavior": {"copy_on_select": true},
  "keybindings": {
    "open_search": "ctrl+f",
    "macos": {"open_search": "cmd+f"}
  }
}
```

## Plan de implementación

1. Dependencias (`schemars`, `notify`, `dirs`) y `src/config/paths.rs` con `Paths::resolve` puro. Tests por SO con entorno simulado: `XDG_CONFIG_HOME` definido y sin definir en Linux y macOS, `APPDATA`/`LOCALAPPDATA` en Windows, datos de macOS en `Library/Application Support`.
2. `src/config/mod.rs`: tipos de `Config` con defaults, parseo tolerante por campo, rangos con recorte, claves desconocidas, migración y `version` mayor. Tests: archivo vacío `{}` = defaults; tipo incorrecto en `font.size` → default + aviso y el resto aplicado; `font.size: 500` → 72 + aviso; clave desconocida → aviso; error de sintaxis → `Err` con línea y columna; `"version": 99` → carga + aviso.
3. `src/config/theme.rs`: `Rgb` (`"#rrggbb"`), `Theme`, parseo tolerante con relleno desde el tema base de su `variant`, `BUNDLED` con **xlr8 Dark** (exactamente los colores actuales de `palette.rs`) y **xlr8 Light**, y `resolve` (usuario antes que incluido, sin distinguir mayúsculas). Tests: xlr8 Dark coincide con las constantes de v0.4.0; un tema solo con `name` y `variant: "light"` da xlr8 Light con ese nombre; color mal formado → aviso; un tema de usuario con `name: "xlr8 dark"` gana.
4. `src/config/schema.rs` con `schemars`, `schemas/*.json` en el repo y test `schemas_up_to_date` (`UPDATE_SCHEMAS=1` los regenera). `"$schema"` se acepta sin aviso en config y temas.
5. `Palette` desde `Theme` en el renderer: las constantes de color de `palette.rs` y el color de limpieza pasan a `Palette`; `indexed()` usa `Palette.ansi`. `main` llama a `load_startup` y pasa `Settings` a `App`. Con la config por defecto, la imagen es idéntica a v0.4.0. Medir `load_startup` sin directorio de config (`log::debug` con el tiempo).
6. Fuente, padding, cursor, scrollback y separadores desde `Config` al arrancar: `FontParams` en `FontSet::new` (familia, tamaño, line-height, pesos para la consulta a fontdb; bold sintético si la cara no tiene `bold_weight`), `padding_px` con `config.padding`, `CursorConfig` en `default_cursor_style` y parpadeo, `scrollback_lines` y `word_separators` en `alacritty_terminal::term::Config`. Tests de `cell_metrics` con `line_height` 1.0 y 1.5; prueba manual con `"font": { "size": 20 }`.
7. `Keymap`, `parse_combo` y `Keymap::from_config` en `src/bindings.rs`; `App` usa `Keymap::lookup`. Tests: los defaults reproducen la tabla de SPEC 03 en PC y Mac; `"ctrl+shift+c"`, `"CMD+F"`, `"shift+pageup"`, `"ctrl+plus"`; combinación inválida → aviso y default; `null` desactiva; sección `macos` gana al mapa general solo en Mac; conflicto → aviso y gana la primera acción; Ctrl+Alt+C no dispara `copy_or_interrupt`.
8. Comportamiento: `copy_on_select` (copiar al soltar el botón con selección no vacía), `paste_warn_multiline` en lugar de la constante, `option_as_meta` con `WindowAttributesExtMacOS::with_option_as_alt` al crear la ventana (`cfg(target_os = "macos")`).
9. Hilo `config-init`: crea directorios, escribe esquemas si cambiaron y el `config.json` mínimo si no existe, con escritura atómica. Test en un directorio temporal: dos ejecuciones seguidas no reescriben nada.
10. `src/config/watcher.rs`: `notify` + debounce de 25 ms + `load` en el hilo `config-watch` y `UserEvent::SettingsReloaded`/`SettingsError`. Test de la lógica de debounce con instantes simulados (ráfaga de 5 eventos en 20 ms → una recarga).
11. `App::apply_settings`: diff contra los `Settings` actuales y aplicación por partes (fuente/padding → métricas, atlas, resize de `Term` y PTY; tema → `Palette` y daño completo; cursor, scrollback y separadores → `Term::set_options`; atajos; `set_option_as_alt`; flags de comportamiento). Sin cambios → nada. `log::debug` con el tiempo desde `changed_at` hasta el fin de la aplicación.
12. Aviso en la fila overlay (`Prompt::Notice`, 5 s, plazo `Timed` como el bell y la scrollbar de SPEC 03) para `SettingsError` y avisos de recarga; solo log si la fila está ocupada.
13. `src/config/transfer.rs`: `export` e `import` con validación completa antes de escribir, `.bak` y escrituras atómicas. Tests en directorios temporales: ida y vuelta export → import en un directorio vacío reproduce `config.json` y los temas; un bundle con un tema sin `name` no modifica nada; importar sobre una config existente deja `config.json.bak`; un tema importado que choca por `name` con otro archivo deja ese archivo como `.bak`.
14. CLI en `main`: `--export-settings <ruta>`, `--import-settings <ruta>`, exclusión con `--bench`, `AttachConsole` en Windows (`cfg(windows)`), códigos de salida. Tests del parser de argumentos.
15. Temas restantes: xlr8 Mono, xlr8 Mono Light y los seis de terceros, previa verificación de licencia (enlace y tipo en `LICENSES.md`). Test: todos los `BUNDLED` parsean sin avisos, sus nombres son únicos y su `name` coincide con la entrada de `BUNDLED`.
16. `docs/configuration.md` y `docs/themes.md` con todas las claves, defaults, rangos, sintaxis de atajos, rutas por SO, recarga, export/import y ejemplos.
17. Medir: test `#[ignore] config_startup_perf` (`load_startup` sin directorio de config < 5 ms en release), latencia de recarga desde el log `debug` al cambiar el tamaño de fuente, y `xlr8 --bench` en release; añadir los resultados a `docs/PERFORMANCE.md`.
18. Cierre de release: `Cargo.toml` a `0.5.0`, `CHANGELOG.md` sección `## [0.5.0]` con enlaces, `README.md` (configuración, temas, atajos configurables y CLI), `docs/ROADMAP.md` (04 → Implementado; ideas fuera de alcance) y estado `Implementado` en esta spec con las desviaciones aprobadas.

## Criterios de aceptación

Verificación manual en Windows con PowerShell 7. Linux y macOS se verifican por CI (compilación, clippy y tests).

Calidad y rendimiento:

- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan.
- [ ] El CI pasa en `windows-latest`, `ubuntu-latest` y `macos-latest`.
- [x] `cargo test --release -- --ignored config_startup_perf` pasa: `load_startup` sin directorio de configuración tarda < 5 ms, registrado en `docs/PERFORMANCE.md`.
- [x] Al guardar `config.json` cambiando `font.size`, el log `debug` muestra < 100 ms desde el evento del archivo hasta la config aplicada, registrado en `docs/PERFORMANCE.md`.
- [x] `xlr8 --bench` en release da un `mb_per_s` ≥ 95 % y un `frame_p99_ms` ≤ 105 % de los de v0.4.0 en `docs/PERFORMANCE.md`.
- [x] Con el prompt quieto 30 s tras una recarga, Process Explorer muestra 0,00 % de CPU y el log `debug` no registra frames.
- [x] `schemas_up_to_date` pasa: los esquemas del repo coinciden con los tipos.

Rutas y primer arranque:

- [x] Existen tests de `Paths::resolve` para Windows, Linux y macOS (con y sin `XDG_CONFIG_HOME`) y pasan.
- [x] Sin directorio de configuración, xlr8 arranca con xlr8 Dark, crea `%APPDATA%\xlr8\config.json` mínimo, `themes/`, `config.schema.json` y `theme.schema.json`.
- [ ] Al abrir `config.json` en VS Code, el autocompletado y la validación del esquema funcionan (claves, enums y rangos).

Config y temas:

- [ ] Con la config por defecto, la imagen de xlr8 es idéntica a v0.4.0 (misma paleta, fuente, padding y cursor).
- [x] Existen tests del parseo tolerante (defaults, tipo incorrecto, recorte de rango, clave desconocida, sintaxis, `version` mayor) y pasan.
- [ ] Cada clave de `config.json` documentada en `docs/configuration.md` tiene efecto al arrancar (salvo `ui_scale` y `default_profile`, que solo se validan).
- [x] Los 10 temas incluidos parsean sin avisos y se pueden activar con `"theme"`; `assets/themes/LICENSES.md` lista la licencia y el enlace de cada tema de terceros.
- [x] Un tema de usuario con el mismo `name` que uno incluido lo sustituye.
- [x] Un tema de usuario parcial (solo `name`, `variant` y `background`) carga, con el resto de colores del tema base.
- [ ] Con `"behavior": { "copy_on_select": true }`, seleccionar con el ratón copia al portapapeles en Windows.
- [ ] Con `"behavior": { "paste_warn_multiline": false }`, pegar 3 líneas en `cmd.exe` no muestra el aviso.
- [ ] Con `"behavior": { "word_separators": " " }`, el doble clic sobre `a/b.c` selecciona `a/b.c` completo.

Recarga en caliente:

- [ ] Cambiar `"theme"` y guardar repinta con el tema nuevo sin reiniciar, incluidos fondo, selección, búsqueda, overlay y scrollbar.
- [x] Cambiar `font.size`, `font.family`, `font.line_height` o `padding` y guardar recalcula la grid; `tput cols; tput lines` (WSL) o `$Host.UI.RawUI.WindowSize` (PowerShell) devuelve el tamaño nuevo.
- [x] Editar el tema activo en `themes/` y guardar lo aplica al momento.
- [ ] Guardar `config.json` con un error de sintaxis mantiene la config anterior, registra `warn` con línea y columna y muestra el aviso en la fila overlay durante 5 s.
- [ ] Guardar `"theme": "No existe"` muestra el aviso y aplica xlr8 Dark.
- [x] Guardar `config.json` sin cambios efectivos no produce ningún frame (log `debug`).
- [ ] Cambiar `scrollback_lines` de 10 000 a 100 y guardar deja como mucho 100 líneas de historial.

Atajos:

- [x] Existen tests de `parse_combo` y `Keymap` (defaults de SPEC 03, overrides, secciones por SO, `null`, conflictos, AltGr) y pasan.
- [ ] Con `"keybindings": { "open_search": "ctrl+f" }`, Ctrl+F abre la búsqueda y Ctrl+Shift+F ya no; quitarlo y guardar restaura Ctrl+Shift+F sin reiniciar.
- [ ] Con `"keybindings": { "copy_or_interrupt": null }`, Ctrl+C con selección envía `^C` y no copia.

Exportar/importar:

- [x] Existen tests de ida y vuelta, de bundle inválido sin escrituras y de copias `.bak`, y pasan.
- [x] `xlr8 --export-settings C:\tmp\s.json` desde PowerShell imprime la ruta escrita y sale con código 0, sin abrir ventana.
- [x] `xlr8 --import-settings C:\tmp\s.json` con xlr8 abierto aplica la config y los temas importados en la ventana abierta y deja `config.json.bak`.
- [x] `xlr8 --import-settings` con un archivo inválido imprime el error, sale con código 1 y no modifica ningún archivo.

Documentación y release:

- [x] `docs/configuration.md` y `docs/themes.md` existen con el formato, cada clave/token y ejemplos.
- [x] `Cargo.toml` en `0.5.0`, `CHANGELOG.md` con `## [0.5.0]`, `README.md` y `docs/ROADMAP.md` actualizados, y esta spec en `Implementado`.

Verificación automática (2026-12-01, binario de release, `APPDATA` apuntando a un directorio temporal, sin teclado ni ratón):

- Primer arranque, latencia de recarga, guardado sin cambios, bench, export/import desde PowerShell, import con xlr8 abierto (aplica y deja `config.json.bak`) e import inválido (código 1, ningún archivo cambia).
- Reposo tras una recarga: 0 ms de CPU del proceso en 30 s y ningún frame en el log `debug` durante 32 s.
- Cambio de `font.family`, `line_height` y `padding`: nuevas métricas de celda y resize del `Term` y del PTY en el log.
- Cambio del tema activo en `themes/`: se aplica.
- Con evidencia en el log pero sin comprobar en pantalla:
  - Cambio de `"theme"`: se aplica.
  - Error de sintaxis: `warn` con `line 1, column 37: trailing comma` y se mantiene la config. Falta ver la fila overlay.
  - `"theme": "No existe"`: `warn` y se aplica xlr8 Dark. Falta ver la fila overlay.
  - `scrollback_lines: 100`: se aplica. Falta contar el historial.

Quedan sin marcar el CI y lo que necesita mirar la ventana o usar teclado y ratón: VS Code, imagen, comportamiento, atajos, overlay e historial.

## Desviaciones aprobadas

- **Flash del bell:** sigue la regla de colores derivados (`foreground` al 10 %, `#c9d1d9` en xlr8 Dark), no el blanco al 10 % de v0.4.0. Es la única diferencia visual con v0.4.0 con la config por defecto. `cursor_text` (`#0d1117`) coincide con lo que ya se dibujaba bajo el cursor de bloque.
- **Tokyo Night:** procede de tokyonight.nvim (folke), con licencia Apache-2.0, porque el repositorio original de VS Code (enkia) no tiene un LICENSE accesible. Se considera compatible; `assets/themes/LICENSES.md` incluye el texto completo de Apache-2.0. Gruvbox declara MIT/X11 en su README y no tiene archivo LICENSE.
- **OSC 4/10/11:** hasta v0.4.0 se recibían pero no se aplicaban; ahora ganan al tema como dice el alcance (solo en las celdas; el padding usa el fondo del tema).
- **`Paths::detect` en Windows** solo consulta el home (`SHGetKnownFolderPath`, ~4 ms) si faltan `%APPDATA%` o `%LOCALAPPDATA%`, para cumplir el presupuesto de 5 ms (medido: ~0,5 ms). `Paths::resolve` mantiene su firma pura.
- **`Prompt::Notice`** no captura el teclado: las teclas siguen yendo al PTY mientras el aviso está visible, y la búsqueda o el aviso de pegado lo sustituyen.
- **Errores de argumentos de la CLI** salen con código 1, igual que los de export/import. `ctrl++` se acepta como `ctrl+plus`.
- **Nombres:** `paths::Os::Macos` (clippy rechaza `MacOs`) y `bindings::Platform` con tres variantes (Windows, Linux, macOS), porque las secciones de `keybindings` son por SO.

## Decisiones

- **Sí:** config en `~/.config/xlr8` también en macOS, y datos en `~/Library/Application Support/xlr8`. La config se versiona en dotfiles como Alacritty, WezTerm y Ghostty; los datos de máquina siguen la convención de Apple.
- **No:** todo en Application Support en macOS. Incómodo para dotfiles y para compartir rutas en la documentación.
- **Sí:** datos en `%LOCALAPPDATA%` en Windows. Historial y sesiones son de la máquina y no deben viajar con el perfil itinerante (`%APPDATA%`).
- **Sí:** crate `dirs` solo para home y carpetas conocidas; la regla de macOS se aplica a mano. `dirs::config_dir()` en macOS devuelve Application Support.
- **Sí:** leer la config de forma síncrona antes del primer frame. Un archivo pequeño se lee en microsegundos y evita un frame con el tema equivocado; la recarga sí va en otro hilo.
- **Sí:** crear un `config.json` mínimo (solo `$schema` y `version`) en un hilo aparte. El usuario tiene dónde editar con autocompletado y los defaults siguen en código, así que mejoran con cada versión.
- **No:** volcar todos los defaults al archivo. Congelaría los defaults de esta versión en la máquina del usuario.
- **Sí:** esquemas locales en el directorio de config, más una copia en `schemas/` vigilada por un test. Funcionan offline y siempre coinciden con la versión instalada.
- **No:** `$schema` apuntando a GitHub. Necesita red y puede no coincidir con la versión instalada.
- **Sí:** JSON estricto. `serde_json` no admite comentarios; JSONC iría a `docs/ROADMAP.md`.
- **Sí:** parseo tolerante por campo, con recorte de rangos. Un error en una clave no debe tirar el resto de la configuración; el aviso dice qué se corrigió.
- **Sí:** un error de sintaxis invalida el archivo y se mantiene la última config válida. Sin árbol JSON no hay forma fiable de saber qué campos son correctos.
- **Sí:** atajos guardados como overrides con secciones `windows`/`linux`/`macos`. El export se puede importar en otro SO sin que Ctrl+Shift choque con Cmd, y el archivo solo contiene lo que el usuario cambió.
- **No:** modificador abstracto (`mod+c`). No permite combinaciones distintas por SO, y Ctrl+Shift frente a Cmd no es una sustitución uno a uno.
- **Sí:** una combinación por acción y `null` para desactivar. Cubre los atajos de SPEC 03; varias combinaciones van a `docs/ROADMAP.md`.
- **Sí:** coincidencia de atajos por la tecla sin modificadores y modificadores exactos. Funciona igual con cualquier distribución de teclado y respeta la regla de AltGr de SPEC 03.
- **Sí:** `Keymap` como `HashMap`. Una búsqueda O(1) por pulsación, sin coste perceptible en la latencia de teclado.
- **Sí:** el tema se identifica por `name` y el del usuario gana al incluido. Permite retocar un tema incluido copiándolo a `themes/` sin renombrarlo.
- **Sí:** campos que faltan en un tema salen del tema base de su `variant`. Un tema compartido de una versión anterior sigue funcionando cuando se añadan tokens nuevos.
- **Sí:** colores de búsqueda como tokens del tema, y overlay, scrollbar y bell derivados de otros tokens. Con un tema claro los colores fijos de SPEC 03 no se leerían; derivar evita multiplicar tokens.
- **Sí:** 10 temas incluidos embebidos con `include_str!` y parseados solo cuando se usan. Unos pocos KB en el binario y cero coste de arranque para los no activos.
- **Sí:** xlr8 Mono y xlr8 Mono Light como temas propios. Pedido explícito: base en negro, gris y blanco con color solo donde aporta información.
- **Sí:** verificar la licencia de cada tema de terceros antes de incluirlo y guardar sus avisos en `assets/themes/LICENSES.md`. MIT exige conservar el aviso de copyright.
- **Sí:** `ui_scale` y `default_profile` se validan y se guardan sin efecto todavía. El formato queda estable para SPEC 05 y 06 sin cambiar la versión de esquema.
- **Sí:** watcher con `notify` sobre los directorios, no sobre los archivos. Los editores que guardan con renombrado (vim, VS Code en algunos casos) cambian el inodo del archivo.
- **Sí:** debounce propio de 25 ms sin crate extra. Un guardado genera varios eventos; 25 ms deja margen de sobra hasta los 100 ms.
- **Sí:** leer y parsear en el hilo del watcher; el hilo de UI solo compara y aplica. Cumple "nada bloquea el hilo de UI".
- **Sí:** no hacer nada si los `Settings` resueltos no cambian. Las escrituras propias (primer arranque, import) y los guardados sin cambios no cuestan frames.
- **Sí:** cambiar de familia sin volver a escanear fuentes. El escaneo es lento y ya se hizo al arrancar; las fuentes instaladas después requieren reiniciar.
- **Sí:** avisos en la fila overlay durante 5 s hasta que existan los toasts. Sin mirar la consola el usuario no sabría por qué no se aplicó su cambio.
- **Sí:** importar reemplaza con copias `.bak` y valida todo antes de escribir. Es predecible y reversible; fusionar sería ambiguo.
- **Sí:** `--export-settings`/`--import-settings` sin ventana, con `AttachConsole` en Windows. Sirven para scripts y el binario de release es GUI y no tendría consola.
- **Sí:** `Option` como Meta con `set_option_as_alt` de winit. Es la API nativa en macOS y se cambia en caliente.

## Riesgos

| Riesgo                                                                                                       | Mitigación                                                                                                                              |
| ------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------- |
| Algún tema de terceros no tiene licencia compatible                                                          | Se verifica antes de incluirlo; si no es compatible se descarta y se registra como desviación.                                          |
| FSEvents (macOS) agrupa eventos con latencia propia y la recarga supera 100 ms                               | El criterio de latencia se mide en Windows; en macOS se documenta la latencia observada y, si hace falta, se ajusta como patch `0.5.x`. |
| Un editor guarda en varios pasos y el watcher lee un archivo a medias                                        | Debounce de 25 ms; si aun así falla la sintaxis se mantiene la config anterior y el siguiente evento la recarga.                        |
| `inotify` sin watches disponibles en Linux o directorio en red                                               | `notify` falla al arrancar: `log::warn` y xlr8 sigue sin recarga en caliente.                                                           |
| Cambiar la fuente en caliente provoca un frame lento (atlas vacío, rasterizado de todos los glifos)          | Es un frame puntual tras una acción del usuario; no afecta al throughput ni al reposo.                                                  |
| Reducir `scrollback_lines` en caliente pierde historial                                                      | Comportamiento esperado de `Term::set_options`; se documenta en `docs/configuration.md`.                                                |
| Los tipos con parseo tolerante y `schemars` se desalinean (el esquema acepta algo que el parser no)          | Test `schemas_up_to_date` y tests de parseo con los ejemplos de `docs/configuration.md`.                                                |
| `AttachConsole` no muestra la salida en algunas terminales de Windows (p. ej. al lanzar desde el Explorador) | Sin consola padre la operación se hace igual y el código de salida es correcto; se documenta.                                           |
| Linux y macOS sin prueba manual de rutas, watcher y Option como Meta                                         | Tests de `Paths::resolve` y del debounce en los tres SO por CI; fallos reportados se arreglan como patch `0.5.x`.                       |
| Pasar la paleta de constantes a datos baja el throughput del render                                          | La paleta se consulta igual que antes (arrays indexados); el criterio de no regresión del bench lo vigila.                              |

## Qué **no** está en esta spec

- UI de ajustes, galería de temas, editor JSON integrado y diálogos de archivos (SPEC 10).
- Toasts (SPEC 06), uso de `ui_scale` (SPEC 06), perfiles y `default_profile` (SPEC 05), atajos de pestañas y paleta (SPEC 07).
- JSONC, varias combinaciones por acción, atajos de ratón y acordes, zoom de fuente con atajos.
- Tema automático según el modo claro/oscuro del SO, opacidad e imagen de fondo, paleta 16–255 en el tema.
- Exportar historial y estadísticas.

Cada uno, si llega, va en su propia spec (ver `docs/ROADMAP.md`).
