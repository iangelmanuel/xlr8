# SPEC 10 — Centro de configuración

> **Estado:** Implementado
> **Depende de:** SPEC 04, SPEC 08
> **Fecha:** 2026-12-01
> **Objetivo:** Una pantalla de ajustes dentro de xlr8 que permite cambiar cualquier opción de `config.json`, explorar, editar y compartir temas, editar el JSON con validación en vivo y exportar o importar la configuración, aplicando todo en caliente por el camino de recarga de SPEC 04.

## Por qué existe esta spec

Hoy toda la personalización exige abrir `config.json` o `themes/*.json` en un editor externo, y exportar o importar solo es posible con `--export-settings` / `--import-settings`.
El usuario quiere un menú de ajustes completo, un espacio para explorar temas, un apartado que muestre el JSON editable y un botón para descargar la configuración y migrarla o compartirla.

SPEC 04 dejó la recarga en caliente (`watcher` → `SettingsReloaded` → `apply_settings`), `write_atomic` y el paquete `xlr8-settings.json`.
SPEC 06/07 dejaron el toolkit de UI, el botón `Settings` de la barra superior (hoy "coming soon") y la detección de conflictos de atajos.
SPEC 08 dejó `InputEditor`, que esta spec reutiliza como editor de JSON.

Prioridad de xlr8: abrir la pantalla de ajustes tarda menos de 50 ms, ninguna lectura ni escritura de disco ocurre en el hilo de UI, y la pantalla cerrada no cuesta nada (ni memoria retenida de sus páginas ni redibujados).

## Alcance

**Dentro:**

- **Pantalla de ajustes (`src/ui/settings/mod.rs`):**
  - Overlay a ventana completa sobre la terminal: columna de categorías a la izquierda, contenido con scroll a la derecha y caja de búsqueda arriba. `Esc` (sin captura de atajo ni edición activa) o el botón `×` cierran.
  - Se abre con la nueva acción `open_settings` (`ctrl+,` en Windows/Linux, `cmd+,` en macOS), con la entrada `Settings` de la paleta y con el botón `Settings` de la barra superior (deja de ser "coming soon").
  - Mientras está abierta, el teclado y el ratón no llegan al PTY ni al editor de entrada; la terminal sigue recibiendo salida y redibujándose debajo solo si es visible (no lo es: el overlay es opaco con `ui.surface`).
  - Las páginas se construyen al abrirse por primera vez; al cerrar el overlay se libera su estado (excepto el borrador sin guardar del editor JSON, ver más abajo).
  - Páginas: `Appearance`, `Themes`, `Terminal`, `Profiles`, `Layout`, `Keybindings`, `History`, `config.json`, `Advanced`.
- **Controles del toolkit (`src/ui/settings/controls.rs`):** interruptor, campo numérico con flechas y rango, slider, desplegable (`choice`), campo de texto de una línea, lista de textos editable (añadir, editar, borrar), lista clave/valor (para `env`) y botón. Cada fila muestra etiqueta, ayuda (el doc-comment de la clave), la clave JSON en `ui.text_muted` y, si su valor difiere del default, un botón `↺` que restablece la opción.
- **Registro de opciones (`src/ui/settings/fields.rs`):** tabla estática `FIELDS` con una entrada por clave hoja de `config.json` (ruta, página, etiqueta, ayuda, tipo de control, rango). Es la fuente de las páginas y de la búsqueda.
- **Contenido de las páginas:**
  - `Appearance`: `theme` (desplegable + enlace a `Themes`), `font.family` (selector de fuentes), `font.size`, `font.line_height`, `font.weight`, `font.bold_weight`, `ui_scale`, `padding`, `cursor.shape`, `cursor.blink`.
  - `Themes`: galería y editor de temas (ver abajo).
  - `Terminal`: `scrollback_lines`, `default_profile`, `behavior.copy_on_select`, `behavior.paste_warn_multiline`, `behavior.word_separators`, `behavior.option_as_meta` (visible en todos los SO con la nota "macOS only"), `blocks.enabled`, `editor.submit_on_enter`, `editor.max_height_lines`.
  - `Profiles`: lista de perfiles detectados (SPEC 05) y propios; crear, duplicar, borrar (solo propios, confirmación en dos pasos), ocultar/mostrar y marcar como perfil por defecto. Formulario con `name`, `command`, `args` (lista de textos), `env` (lista clave/valor con valor vacío = `null`), `cwd`, `icon` (desplegable de iconos de `Icon`), `integration` y `hidden`. Editar un perfil detectado crea en `profiles` una entrada con su mismo nombre (regla de SPEC 05).
  - `Layout`: `layout.mode` (`tabs`, `sidebar`, `both`), `layout.sidebar_width`, `layout.sidebar_open`.
  - `Keybindings`: editor de atajos (ver abajo).
  - `History`: `history.enabled`, `history.max_entries`, y botones `Pause history` / `Resume history`, `Clear history`, `Reset statistics` y `Open statistics` que invocan las acciones existentes de SPEC 09 (las destructivas con confirmación en dos pasos en el propio botón).
  - `config.json`: editor JSON (ver abajo).
  - `Advanced`: `version` (solo lectura), `Export settings…`, `Import settings…`, `Open config folder`, `Reset all settings`.
- **Escritura de cambios (`src/config/patch.rs`, `src/ui/settings/worker.rs`):**
  - Cada cambio desde un control genera un `ConfigPatch` (fijar valor o borrar clave). Si el nuevo valor es igual al default, el parche borra la clave.
  - El hilo `settings-worker` lee `config.json` como árbol `serde_json::Value`, aplica el parche, escribe con `write_atomic` y deja que el `watcher` de SPEC 04 dispare `SettingsReloaded`. No hay segundo camino de aplicación.
  - `serde_json` activa la feature `preserve_order`: el orden de las claves del usuario se conserva; las claves nuevas van al final de su objeto.
  - Escritura con 2 espacios de sangría y salto de línea final; si `config.json` no existe se crea con `{ "version": 1 }` más la clave cambiada.
  - Coalescencia: los parches pendientes de la misma ruta se fusionan y el worker escribe como máximo una vez cada 50 ms. Los sliders envían el parche al soltar; los campos numéricos, en cada paso.
  - Si `config.json` tiene un error de sintaxis, el parche no se aplica y aparece un toast `"config.json has a syntax error — fix it in the config.json page"`.
- **Selector de fuentes (`src/renderer/fonts.rs`, `src/ui/settings/font_picker.rs`):**
  - `Fonts::monospace_families()` recorre la `fontdb::Database` ya cargada y devuelve las familias con alguna cara `monospaced`, ordenadas y sin duplicados. Se calcula la primera vez que se abre el selector y se cachea hasta el siguiente arranque.
  - Desplegable con filtro por texto; la primera opción es `System default` (`null`). Solo la familia seleccionada o bajo el puntero se previsualiza con su propia fuente en una línea de muestra; la lista usa la fuente de la UI.
- **Galería de temas (`src/ui/settings/themes.rs`, `src/config/theme.rs`):**
  - Tarjetas en cuadrícula, una por tema incluido y de usuario, con nombre, autor, etiqueta `Built-in` o `User`, y una vista previa dibujada con primitivas: fondo, tres líneas de una sesión de ejemplo (prompt, comando, salida con colores ANSI), cursor, una selección y las 16 muestras ANSI.
  - Los temas de usuario se leen y validan en `settings-worker` al abrir la página; hasta que llegan se dibujan tarjetas vacías del mismo tamaño. Los incluidos se parsean en memoria.
  - Clic en una tarjeta aplica el tema (parche `theme`). El tema activo lleva borde `ui.accent`.
  - Acciones por tarjeta: `Duplicate` (todas), `Edit`, `Rename`, `Delete` (solo de usuario; borrar con confirmación en dos pasos), `Export…` (todas).
  - `Import theme…`: diálogo de abrir, validación con `parse_theme` en el worker y copia a `themes/<slug>.json`. Si ya existe un tema con ese nombre, el importado se renombra a `"<nombre> (2)"`, `(3)`… Un archivo inválido muestra un toast con el error y no escribe nada.
  - `Duplicate` crea `"<nombre> copy"` en `themes/<slug>.json` y abre el editor.
  - `Rename` cambia `name` y el archivo; si era el tema activo, también parchea `theme`.
  - `Delete` de un tema activo cambia `theme` a `xlr8 Dark` antes de borrar el archivo.
  - `Export…`: diálogo de guardar con nombre sugerido `<slug>.json`; escribe el tema completo (todas las claves).
- **Editor de temas (`src/ui/settings/theme_editor.rs`, `src/ui/settings/color_picker.rs`):**
  - Solo temas de usuario. Campos: `name`, `author`, `variant`, y una fila por color: `foreground`, `background`, `cursor`, `cursor_text`, `selection_background`, `selection_foreground` (con opción `none`), los 4 de búsqueda, los 16 ANSI y los 10 tokens `ui`.
  - Selector de color: campo hexadecimal `#rrggbb`, muestra del color y tres sliders H/S/V. Un hex inválido marca el campo en `ui.error` y no aplica nada.
  - Vista previa grande del tema arriba del formulario.
  - Cada cambio se aplica al instante en memoria (`apply_settings` con el tema editado si es el activo) y se escribe en `themes/<slug>.json` desde el worker con debounce de 300 ms. La recarga posterior del `watcher` es idempotente.
- **Editor de atajos (`src/ui/settings/keybindings.rs`, `src/bindings.rs`):**
  - Lista de todas las acciones de `Action` con su nombre legible, su clave (`new_tab`) y su combinación efectiva en el SO actual (`format_combo_label`). Caja de búsqueda propia que filtra por nombre, clave o combinación.
  - `Redefine` entra en modo captura: la siguiente pulsación con al menos un modificador (o una tecla de función) se registra; `Esc` cancela; `Backspace` asigna `null` (desactivado). Las teclas sin modificador se rechazan con el aviso `"Add a modifier"` excepto `F1`–`F24`.
  - Conflicto: si la combinación ya la usa otra acción en el SO actual, la fila muestra `"Used by <acción>"` con `Reassign` (asigna y pone `null` a la otra acción) o `Cancel`.
  - Escribe en `keybindings.<os>` (`windows`, `linux` o `macos`) por defecto; un conmutador `Apply to all platforms` en la cabecera de la página escribe en `keybindings.all`.
  - `↺` por acción borra su override en el mapa que corresponda.
  - Los avisos de conflictos ya existentes (SPEC 07) se muestran en la cabecera de la página.
- **Editor JSON de `config.json` (`src/ui/settings/json_page.rs`, `src/editor/json.rs`, `src/editor/render.rs`):**
  - Reutiliza `InputEditor` para el modelo de texto (edición, selección, deshacer, portapapeles) con un modo de vista de documento: ocupa el alto de la página, tiene gutter con números de línea, scroll vertical y horizontal y sin límite de líneas.
  - Resaltado JSON con un lexer propio (`json.rs`): claves, cadenas, números, `true`/`false`/`null` y puntuación, con tokens del tema.
  - Validación en vivo: 150 ms después de la última tecla el texto va al worker, que ejecuta `parse_config` (mismas reglas que la recarga). Los errores de sintaxis (línea/columna de `serde_json`) y los avisos (`ConfigWarning.path`, mapeado a la línea de su clave) se devuelven como `Diagnostic`.
  - Diagnósticos marcados con un punto en el gutter (`ui.error` o `ui.warning`) y subrayado en la línea; un panel bajo el editor lista los mensajes y clic en uno lleva a su línea.
  - Guardado explícito con `Ctrl+S` (`Cmd+S` en macOS) o el botón `Save`. Con error de sintaxis el guardado se rechaza; con avisos se guarda (igual que la recarga de SPEC 04).
  - Indicador `●` de cambios sin guardar. Al cerrar el overlay o salir de la página con cambios sin guardar, una barra pregunta `Save` / `Discard` / `Cancel`.
  - Si `config.json` cambia en disco (desde otro editor o desde otra página) con el editor sin cambios, se recarga el texto solo. Con cambios sin guardar aparece una barra `"config.json changed on disk"` con `Reload` / `Keep mine`.
  - `Ctrl+S` es una tecla de la página, no una acción de `Keymap`.
- **Exportar e importar (`src/config/transfer.rs`, `src/ui/settings/transfer.rs`):**
  - `Export settings…`: casillas `Include history` e `Include statistics` (desmarcadas cada vez que se abre), diálogo de guardar con nombre sugerido `xlr8-settings.json` y exportación en el worker. Resultado en toast (ruta, número de temas, omitidos).
  - `transfer::export` gana `ExportOptions { history: bool, stats: bool }`. `--export-settings` sigue incluyendo ambos si existen (comportamiento de SPEC 09).
  - `Import settings…`: diálogo de abrir; el worker valida el paquete sin escribir (`transfer::inspect`) y la página muestra un resumen: config incluida, número de temas (y cuáles sobrescriben temas de usuario existentes), historial y estadísticas incluidos, y avisos. `Import` escribe con `transfer::import` (que guarda `config.json.bak` antes de sobrescribir); `Cancel` no escribe nada.
  - Un tema del paquete con el nombre de un tema incluido se escribe como tema de usuario y lo sustituye (regla de SPEC 04); con el de un tema de usuario existente, lo sobrescribe y se avisa en el resumen.
  - Los diálogos usan `rfd::AsyncFileDialog`: el diálogo se crea en el hilo de UI (sin bloquear) y su future se espera en el worker. En Linux el backend es `xdg-portal`; si el portal no está disponible, exportar escribe en `data_dir/exports/xlr8-settings-<unix_ts>.json` y lo dice en el toast, e importar muestra un toast de error.
- **Restablecer (`src/ui/settings/mod.rs`):**
  - Por opción: `↺` borra la clave (o el elemento de `profiles`/`keybindings`).
  - Global: `Reset all settings` en `Advanced`, con confirmación en dos pasos en el botón; copia `config.json` a `config.json.bak` y escribe `{ "version": 1 }`. No toca temas, historial ni estadísticas.
- **Abrir la carpeta de configuración:** `Open config folder` abre `config_dir` con el crate `open` desde el worker; si falla, toast con la ruta.
- **Búsqueda en ajustes:** la caja superior filtra `FIELDS` por subcadena sin distinguir mayúsculas sobre etiqueta, ayuda y clave JSON, y también las acciones de `Keybindings` y los nombres de temas. Los resultados se muestran agrupados por página en el área de contenido y son editables ahí mismo; vaciar la caja vuelve a la página anterior. `Ctrl+F` (`Cmd+F`) dentro del overlay enfoca la caja.
- **Paleta (`src/ui/palette.rs`):** nueva entrada `Settings` (acción `open_settings`) y entrada `Theme gallery` que abre el overlay en `Themes`.
- **Cierre de release `v0.11.0`:** `Cargo.toml` (`0.11.0`), `CHANGELOG.md`, `README.md` (sección del centro de configuración con capturas `docs/screenshots/settings.png`, `themes.png`, `config-json.png` y `keybindings.png`, que toma el humano antes del commit), `docs/ROADMAP.md`, `docs/configuration.md`, `docs/themes.md` y `docs/shortcuts.md`.

**Fuera de alcance (para specs futuras):**

- Sincronización en la nube y tienda online de temas.
- Claves nuevas de "Integraciones" (editor y navegador preferidos) y de "comportamiento al cerrar": las añaden SPEC 11 y SPEC 12 junto con su fila en la pantalla de ajustes. La categoría `Integrations` no aparece hasta entonces.
- Editar `themes/*.json` como texto en el editor JSON (el editor JSON es solo para `config.json`).
- Varias combinaciones por acción, acordes y atajos de ratón (siguen en `docs/ROADMAP.md`).
- Selector de color tipo rueda o cuadrado 2D, y cuentagotas.
- Previsualizar cada fuente de la lista con su propia tipografía.
- Restablecer por categoría.
- Deshacer/rehacer de los cambios hechos con controles (fuera del editor JSON).

## Modelo de datos

### Parches de configuración (`src/config/patch.rs`)

```rust
/// Dotted path inside config.json: ["font", "size"], ["keybindings", "windows", "new_tab"].
pub type JsonPath = Vec<String>;

#[derive(Debug, Clone, PartialEq)]
pub enum ConfigPatch {
    Set { path: JsonPath, value: serde_json::Value },
    Remove { path: JsonPath },
    /// Replaces the whole `profiles` array (profile form, add/delete/duplicate).
    SetProfiles(Vec<serde_json::Value>),
    /// "Reset all settings": writes `{ "version": 1 }` after `config.json.bak`.
    ResetAll,
}

/// Applies patches to the parsed config.json tree. Pure; tested without disk.
pub fn apply(root: &mut serde_json::Value, patches: &[ConfigPatch]) -> Result<(), PatchError>;
```

`Remove` de la última clave de un objeto anidado borra también el objeto vacío (`"font": {}` desaparece).

### Registro de opciones (`src/ui/settings/fields.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    Appearance,
    Themes,
    Terminal,
    Profiles,
    Layout,
    Keybindings,
    History,
    ConfigJson,
    Advanced,
}

#[derive(Debug, Clone, Copy)]
pub enum FieldKind {
    Bool,
    Int { min: i64, max: i64, step: i64 },
    Float { min: f64, max: f64, step: f64, slider: bool },
    Choice(&'static [&'static str]),
    Text,
    OptText,           // empty = null
    FontFamily,
    Theme,
    Profile,           // default_profile
    ReadOnly,          // version
    Composite,         // profiles, keybindings: handled by their own page
}

pub struct FieldDesc {
    pub path: &'static str, // "font.size"
    pub page: SettingsPage,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: FieldKind,
}

pub static FIELDS: &[FieldDesc] = &[/* one per leaf key of config.json */];
```

Un test recorre `config_schema()` y comprueba que cada clave hoja de `Config` (con `profiles` y `keybindings` como `Composite`) tiene exactamente un `FieldDesc`. Así, añadir una clave a `Config` sin su control rompe el build de tests.

### Estado del overlay (`src/ui/settings/mod.rs`)

```rust
pub struct SettingsState {
    pub page: SettingsPage,
    pub search: String,
    pub scroll: f32,
    pub focus: Option<WidgetId>,
    pub capture: Option<Action>,           // keybinding capture mode
    pub confirm: Option<ConfirmTarget>,    // two-step confirmations
    pub fonts: Option<Arc<[String]>>,      // cached monospace families
    pub themes: Option<Vec<ThemeCard>>,    // filled by settings-worker
    pub theme_editor: Option<ThemeEditor>,
    pub json: Option<JsonPage>,            // survives closing only if dirty
    pub import_preview: Option<ImportPreview>,
}

pub struct ThemeCard {
    pub theme: Arc<Theme>,
    pub bundled: bool,
    pub file: Option<PathBuf>,
}

pub struct JsonPage {
    pub editor: InputEditor,
    pub saved_text: String,
    pub diagnostics: Vec<Diagnostic>,
    pub disk_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,  // 0-based
    pub col: usize,
    pub severity: Severity, // Error | Warning
    pub message: String,
}
```

`App` gana `settings: Option<SettingsState>` (`None` = cerrado, sin coste).

### Worker (`src/ui/settings/worker.rs`, `src/event.rs`)

```rust
pub enum SettingsJob {
    Patch(ConfigPatch),
    Validate { seq: u64, text: String },
    SaveConfigText(String),
    LoadThemes,
    WriteTheme { file: PathBuf, theme: Theme },          // debounced 300 ms per file
    ImportTheme(PathBuf),
    RenameTheme { from: PathBuf, theme: Theme },
    DeleteTheme(PathBuf),
    ExportTheme { theme: Theme, to: PathBuf },
    ExportSettings { to: PathBuf, options: ExportOptions },
    InspectBundle(PathBuf),
    ImportBundle(PathBuf),
    OpenConfigFolder,
    AwaitDialog(DialogKind, Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>>),
}
```

Nuevas variantes de `UserEvent`:

- `SettingsValidated { seq: u64, diagnostics: Vec<Diagnostic> }` (se ignora si `seq` no es el último enviado).
- `ThemesLoaded { cards: Vec<ThemeCard>, warnings: Vec<String> }`.
- `BundleInspected { path: PathBuf, preview: Result<ImportPreview, String> }`.
- `DialogPicked { kind: DialogKind, path: Option<PathBuf> }`.
- `SettingsJobDone { message: String, error: bool }` (se muestra como toast).

### Exportación (`src/config/transfer.rs`)

```rust
#[derive(Debug, Clone, Copy, Default)]
pub struct ExportOptions {
    pub history: bool,
    pub stats: bool,
}

pub struct ImportPreview {
    pub has_config: bool,
    pub themes: Vec<String>,
    pub overwrites: Vec<String>, // user themes that will be replaced
    pub history: bool,
    pub stats: bool,
    pub warnings: Vec<ConfigWarning>,
}

pub fn export(paths: &Paths, out: &Path, options: ExportOptions) -> Result<ExportReport, TransferError>;
pub fn inspect(paths: &Paths, src: &Path) -> Result<ImportPreview, TransferError>;
```

El formato del paquete no cambia (`format: 2`).

### Atajos y widgets (`src/bindings.rs`, `src/ui/state.rs`, `src/ui/icons.rs`)

| Acción (`config.json`) | Windows / Linux | macOS   | Notas                                    |
| ---------------------- | --------------- | ------- | ---------------------------------------- |
| `open_settings`        | `ctrl+,`        | `cmd+,` | También paleta y botón de barra superior |

`WidgetId` añade `SettingsPage(SettingsPage)`, `SettingsField(u16)` (índice en `FIELDS`), `SettingsButton(SettingsButton)`, `ThemeCard(usize)`, `ThemeCardAction(usize, ThemeAction)`, `KeybindingRow(Action)`, `ProfileRow(usize)`, `JsonDiagnostic(usize)` y `SettingsSearch`.
No hacen falta iconos nuevos: se usan `Settings`, `Plus`, `Search` y los existentes; si falta alguno (`RotateCcw` para `↺`, `Download`, `Upload`, `Folder`), se añade al subset de Lucide como en SPEC 09 verificando que los codepoints existentes no cambian.

### Dependencias (`Cargo.toml`)

- `rfd` con `default-features = false` y `features = ["xdg-portal", "async-std"]` (en Windows y macOS no arrastra GTK; en Linux usa el portal).
- `serde_json` con `features = ["preserve_order"]`.

Convenciones:

- Rutas de opción con punto (`font.size`) en la UI y en `FieldDesc`; como `Vec<String>` en los parches.
- Los colores se escriben siempre en minúsculas `#rrggbb`.
- El hilo de UI nunca lee ni escribe `config.json`, temas ni paquetes: todo pasa por `settings-worker`.

## Plan de implementación

1. **Parches de configuración (`src/config/patch.rs`, `Cargo.toml`):** `ConfigPatch`, `apply` sobre `Value` (fijar, borrar con limpieza de objetos vacíos, `SetProfiles`, `ResetAll`), `preserve_order` en `serde_json`. Tests: orden conservado, borrar al volver al default, crear `config.json` inexistente, rechazo con error de sintaxis.
2. **Registro de opciones (`src/ui/settings/fields.rs`):** `SettingsPage`, `FieldKind`, `FieldDesc` y `FIELDS` para todas las claves actuales. Test de cobertura contra `config_schema()` y test de búsqueda por subcadena.
3. **Worker de ajustes (`src/ui/settings/worker.rs`, `src/event.rs`, `src/main.rs`):** hilo `settings-worker` con cola de `SettingsJob`, coalescencia de parches por ruta (≤ 1 escritura cada 50 ms), debounce de temas (300 ms), validación con `parse_config` y eventos de vuelta. Tests con directorio temporal: un parche escribe `config.json` y el `watcher` produce `SettingsReloaded`.
4. **Esqueleto del overlay (`src/ui/settings/mod.rs`, `src/bindings.rs`, `src/app.rs`, `src/ui/topbar.rs`, `src/ui/palette.rs`):** acción `open_settings`, apertura desde atajo, paleta y barra superior, columna de categorías, scroll, cierre con `Esc`/`×`, bloqueo de entrada al PTY. Medir el tiempo de apertura con log `debug` (`settings opened in N ms`).
5. **Controles del toolkit (`src/ui/settings/controls.rs`):** interruptor, numérico, slider, desplegable, texto, lista de textos, lista clave/valor, botón y `↺`, todos con hit-testing de SPEC 06 y tokens del tema. Tests de lógica de los controles (rangos, pasos, `OptText` vacío = `null`).
6. **Páginas simples (`Appearance` sin fuentes, `Terminal`, `Layout`, `History`):** filas generadas desde `FIELDS` que emiten parches; botones de `History` conectados a las acciones de SPEC 09 con confirmación en dos pasos. Manual: cambiar `font.size` y ver el cambio en < 100 ms.
7. **Selector de fuentes (`src/renderer/fonts.rs`, `src/ui/settings/font_picker.rs`):** `monospace_families()` cacheado, desplegable con filtro, `System default` y vista previa de la familia seleccionada. Test de deduplicado y orden con una `Database` de prueba.
8. **Perfiles (`src/ui/settings/profiles.rs`):** lista de detectados y propios, formulario completo, crear/duplicar/borrar/ocultar/por defecto vía `SetProfiles` y parche de `default_profile`. Tests de la conversión formulario ↔ `ProfileConfig` (env con `null`, args vacíos).
9. **Editor de atajos (`src/ui/settings/keybindings.rs`, `src/bindings.rs`):** lista filtrable, modo captura, rechazo sin modificador, conflictos con `Reassign`/`Cancel`, escritura en `keybindings.<os>` o `keybindings.all`, `↺`. Tests de captura → cadena de combinación (`"ctrl+shift+t"`, `"cmd+,"`) y de detección de conflicto.
10. **Galería de temas (`src/ui/settings/themes.rs`, `src/config/theme.rs`):** carga en el worker, tarjetas con vista previa, aplicar con clic, duplicar, renombrar, borrar (con cambio a `xlr8 Dark` si era el activo). Tests de nombre único `"(2)"` y de slug al renombrar.
11. **Editor de temas y selector de color (`src/ui/settings/theme_editor.rs`, `src/ui/settings/color_picker.rs`):** formulario de todos los colores, hex + HSV, aplicación en memoria al instante y escritura con debounce. Tests de conversión hex ↔ HSV ida y vuelta y de rechazo de hex inválido.
12. **Diálogos nativos, importar/exportar tema y paquete (`src/ui/settings/transfer.rs`, `src/config/transfer.rs`):** `rfd::AsyncFileDialog` creado en el hilo de UI y esperado en el worker, `ExportOptions`, `inspect`, resumen de importación con `Import`/`Cancel`, `config.json.bak`, importar/exportar un tema, fallback de Linux sin portal, `Open config folder` y `Reset all settings`. Tests de `inspect` (sobrescrituras detectadas, nada escrito) y de `export` con y sin historial.
13. **Editor JSON (`src/editor/json.rs`, `src/editor/render.rs`, `src/ui/settings/json_page.rs`):** modo documento de `InputEditor` (gutter, scroll en dos ejes, sin límite de líneas), lexer JSON, validación con debounce de 150 ms y `seq`, mapeo de `ConfigWarning.path` a línea, marcas en gutter y panel de diagnósticos, `Ctrl+S`/`Cmd+S`, barra de cambios sin guardar y de cambio en disco. Tests del lexer, del mapeo ruta → línea y del rechazo de guardado con error de sintaxis.
14. **Búsqueda en ajustes:** caja superior, resultados agrupados y editables, inclusión de atajos y temas, `Ctrl+F`/`Cmd+F`. Test de agrupado por página.
15. **Verificación y cierre de release `v0.11.0`:** medir la apertura en release (< 50 ms), verificar exportar en Windows e importar en Linux o macOS, actualizar `Cargo.toml` (`0.11.0`), `CHANGELOG.md`, `README.md` (con las rutas de capturas en `docs/screenshots/`), `docs/ROADMAP.md`, `docs/configuration.md`, `docs/themes.md` y `docs/shortcuts.md`, y pasar `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release`.

## Criterios de aceptación

- [ ] `Ctrl+,` (`Cmd+,` en macOS), la entrada `Settings` de la paleta y el botón `Settings` de la barra superior abren la pantalla de ajustes; `Esc` la cierra y el teclado vuelve a la terminal.
- [ ] Con la pantalla abierta, ninguna tecla llega al PTY ni al editor de entrada.
- [ ] Abrir la pantalla de ajustes tarda menos de 50 ms en build release (log `settings opened in N ms`, medido en la página `Appearance` y en `Themes`).
- [x] El test de cobertura pasa: cada clave hoja de `Config` tiene un `FieldDesc`, y `profiles` y `keybindings` se editan desde sus páginas.
- [ ] Cambiar una opción desde un control modifica solo esa clave en `config.json`, conserva el orden y el resto de claves del usuario, y el cambio se ve aplicado sin reiniciar.
- [ ] Devolver una opción a su default (control o `↺`) borra la clave de `config.json`.
- [ ] Con `config.json` con error de sintaxis, cambiar un control no escribe nada y muestra el toast de error.
- [ ] El selector de fuentes lista solo familias monoespaciadas instaladas más `System default`, y elegir una cambia `font.family` y la fuente de la terminal.
- [ ] Desde `Profiles` se puede crear un perfil con `command`, `args`, `env` (incluido un valor `null`), `cwd`, `icon`, `integration` y `hidden`, marcarlo por defecto, y aparece en el menú de perfiles.
- [ ] Redefinir un atajo pulsando la combinación escribe en `keybindings.<os>` (o en `keybindings.all` con el conmutador); una combinación ya usada muestra `"Used by <acción>"` y `Reassign` deja la otra acción en `null`.
- [ ] La galería muestra todos los temas incluidos y de usuario con vista previa; clic en una tarjeta cambia el tema activo.
- [ ] `Duplicate` de un tema incluido crea `themes/<slug>.json`; editar un color en el editor cambia la terminal al instante y el archivo en ≤ 1 s.
- [ ] Un hex inválido en el selector de color no aplica nada y marca el campo en `ui.error`.
- [ ] `Import theme…` con un `theme.json` válido lo añade a la galería (renombrado con `(2)` si el nombre existe); con uno inválido muestra el error y no escribe nada.
- [ ] `Export…` de un tema escribe un archivo que, importado en otra instalación, produce un tema idéntico.
- [ ] El editor JSON muestra `config.json` con resaltado y números de línea; un error de sintaxis o una clave con valor fuera de rango aparece marcado en su línea ≤ 300 ms después de dejar de teclear.
- [ ] `Ctrl+S` (`Cmd+S`) guarda y aplica en caliente; con error de sintaxis el guardado se rechaza; cerrar con cambios sin guardar pide `Save` / `Discard` / `Cancel`.
- [ ] Un cambio externo en `config.json` con el editor JSON abierto recarga el texto si no hay cambios, o muestra `Reload` / `Keep mine` si los hay.
- [ ] `Export settings…` abre el diálogo nativo y escribe `xlr8-settings.json`; con las casillas desmarcadas no incluye `history` ni `stats`, y marcadas sí.
- [ ] `Import settings…` muestra el resumen sin escribir nada; `Import` aplica la configuración en caliente y deja `config.json.bak`; `Cancel` no cambia ningún archivo.
- [ ] Un paquete exportado en Windows e importado en Linux o macOS reproduce la misma configuración y los mismos temas (los atajos de `keybindings.windows` no afectan a otro SO, los de `keybindings.all` sí).
- [ ] En Linux sin portal de escritorio, `Export settings…` escribe en `data_dir/exports/` y lo indica en el toast.
- [ ] `Reset all settings` exige confirmación, deja `config.json.bak` y `config.json` con `{ "version": 1 }`, sin tocar temas, historial ni estadísticas.
- [ ] `Open config folder` abre la carpeta de configuración en el gestor de archivos del sistema.
- [ ] Escribir `size` en la búsqueda muestra `font.size` y toda otra opción que contenga `size` en etiqueta, ayuda o clave, agrupadas por página y editables ahí mismo; vaciar la caja vuelve a la página anterior.
- [ ] Ninguna función del hilo de UI lee o escribe `config.json`, temas o paquetes (revisado en code review: todo pasa por `settings-worker`).
- [x] Existen tests unitarios verdes para `ConfigPatch`, la cobertura de `FIELDS`, la búsqueda, `monospace_families`, perfiles, captura y conflictos de atajos, nombres únicos de temas, hex ↔ HSV, `inspect`/`export` con opciones, el lexer JSON y el mapeo ruta → línea.
- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows, Linux y macOS.
- [x] `Cargo.toml` está en `0.11.0`, y `CHANGELOG.md`, `README.md`, `docs/ROADMAP.md`, `docs/configuration.md`, `docs/themes.md` y `docs/shortcuts.md` están actualizados.

## Verificación (cierre v0.11.0)

- Verificado por el agente en Windows: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (639 tests) y `cargo build --release`. Linux y macOS quedan para el CI.
- Pendiente de verificación manual (criterios sin marcar): apertura con atajo, paleta y botón; bloqueo de teclas; tiempo de apertura en release (`RUST_LOG=xlr8=debug`, `settings opened in N ms`, en `Appearance` y `Themes`); cambios aplicados sin reiniciar; selector de fuentes; perfiles; atajos; galería y editor de temas; editor JSON; exportar/importar (diálogo nativo, Windows → Linux/macOS, fallback sin portal); reset global; abrir carpeta; búsqueda.
- "Ninguna función del hilo de UI lee o escribe `config.json`, temas o paquetes": se cumple en todo el código de esta spec. Queda una lectura previa de `themes/` en `open_palette` (`list_available`, SPEC 07), anotada como fix pendiente en `docs/ROADMAP.md`.

## Desviaciones aprobadas

- `App::settings_ui` en vez de `App::settings` (`App::settings` ya existe con los `Settings` cargados).
- `WidgetId::SettingsPart(u16, ControlPart)` para las partes de un control (`−`, `+`, `↺`, pista, opciones, elementos de lista, canales de color).
- `FontSet::monospace_families()` (el tipo real es `FontSet`, no `Fonts`); la caché vive en `FontSet` para sobrevivir al cierre del overlay.
- Perfiles: el hilo de detección guarda solo los detectados y `App` los fusiona con la config actual al usarlos, para que un perfil creado aparezca en el menú sin reiniciar (cambia el "aplica al siguiente arranque" de SPEC 05).
- Editor de temas: el tema editado activo se aplica directamente (`settings.theme` + `renderer.set_theme`), igual que la paleta, en vez de `apply_settings`; la recarga posterior es idempotente.
- `rfd` fijado en 0.16 (última con la feature `async-std`; 0.18 exige Rust 1.92). El diálogo se espera en un hilo corto lanzado por `settings-worker`, que no bloquea su cola; ese hilo hace la exportación, inspección o importación del tema directamente, sin `UserEvent::DialogPicked` ni los trabajos `ExportSettings`/`InspectBundle`/`ImportTheme`/`ExportTheme`. En Linux el worker crea el diálogo y detecta el portal por su archivo `.service`.
- `SettingsJob` gana `LoadConfigText`, `OpenDialog` y `AwaitDialog`; `UserEvent` gana `ConfigTextLoaded` y `BundleInspected`.
- El borrador del editor JSON no se guarda al cerrar: ningún camino cierra con cambios sin pasar por la barra `Save` / `Discard` / `Cancel`.
- El editor JSON asume fuente monoespaciada (columnas × ancho de celda) y cuenta el tabulador como una columna.

## Decisiones

- **Sí:** Una sola spec para todo el centro de configuración. Mantiene el versionado del plan; el tamaño es comparable a SPEC 09.
- **Sí:** Overlay a ventana completa. Reutiliza el patrón de modales de la paleta y del panel de estadísticas sin introducir pestañas no-terminal en `TabManager`.
- **No:** Pestaña especial de ajustes. SPEC 09 ya la descartó por exigir un tipo de pestaña no-terminal.
- **No:** Ventana aparte. Segunda superficie `wgpu`, más memoria y más casos por SO.
- **Sí:** Parche mínimo sobre el árbol JSON con `preserve_order`. El archivo sigue siendo del usuario: conserva su orden y solo contiene lo que cambió. El coste de `preserve_order` (IndexMap) es despreciable para archivos de configuración.
- **No:** Reescribir el `Config` completo. Vuelca todos los defaults y destruye el orden del usuario.
- **Sí:** Aplicar siempre vía disco + `watcher`. Un único camino de aplicación: lo que se ve es lo que hay en `config.json`, igual que al editar a mano. La latencia extra (~25 ms de debounce del watcher) es invisible.
- **Sí (excepción):** El editor de temas aplica en memoria al instante y escribe con debounce. Arrastrar un slider de color sin esperar al disco; la recarga posterior es idempotente.
- **Sí:** Validación con `parse_config`. Mismas reglas que la recarga real; sin dependencias nuevas.
- **No:** Crate `jsonschema`. Pesado y podría aceptar o rechazar cosas distintas de la recarga.
- **Sí:** Registro estático `FIELDS` con test de cobertura contra el esquema. Convierte el criterio "cualquier opción desde la UI" en algo que el CI comprueba.
- **Sí:** Solo claves existentes; `Integrations` y "al cerrar" llegan con SPEC 11/12. Evita claves sin efecto.
- **Sí:** Formulario completo de perfiles. Necesario para que toda opción sea editable desde la UI.
- **Sí:** `rfd` con `xdg-portal` en Linux. Sin dependencia de GTK al compilar ni al ejecutar; fallback a una ruta fija si no hay portal.
- **No:** `rfd` con `gtk3`. Añade `libgtk-3` al CI y a los usuarios.
- **Sí:** Diálogo creado en el hilo de UI y esperado en el worker. El hilo de UI no se bloquea y macOS exige crear diálogos en el hilo principal.
- **Sí:** Selector de color hex + HSV. Suficiente para ajustar un tema sin un widget 2D complejo.
- **Sí:** Guardado explícito del editor JSON. Un archivo a medio escribir nunca se aplica; avisos permitidos como en la recarga.
- **No:** Autoguardado del editor JSON. Aplicaría estados intermedios válidos pero no deseados.
- **Sí:** `↺` por opción + reset global con `.bak`. Granularidad útil sin una tercera vía por categoría.
- **Sí:** Atajos en `keybindings.<os>` por defecto. Cada SO conserva su convención (Ctrl+Shift vs Cmd) al migrar el paquete.
- **Sí:** Teclas sin modificador rechazadas al capturar (salvo `F1`–`F24`). Evita robar teclas normales al shell.
- **Sí:** Temas incluidos solo lectura; se duplican para editar. Los incluidos viven en el binario.
- **Sí:** Casillas de historial y estadísticas desmarcadas al exportar desde la UI. El historial puede contener secretos y el paquete está pensado para compartirse; `--export-settings` conserva su comportamiento.
- **Sí:** Resumen y confirmación antes de importar. Importar sobrescribe `config.json` y temas; el usuario ve qué cambia.
- **Sí:** Lista de fuentes con la fuente de la UI y vista previa solo de la seleccionada. Rasterizar cientos de familias rompería el presupuesto de 50 ms.
- **Sí:** Capturas del README tomadas por el humano en `docs/screenshots/`. El agente no puede garantizar capturas fiables de la ventana GPU.

## Riesgos

| Riesgo                                                                      | Mitigación                                                                                                                                                  |
| --------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rfd` en macOS exige crear el diálogo en el hilo principal                  | El diálogo se crea en el hilo de UI (es el principal en winit) y solo se espera en el worker; se verifica en macOS en el paso 12.                           |
| Las features de `rfd` (`xdg-portal` + ejecutor) cambian entre versiones     | Fijar la versión en `Cargo.toml`; si la feature del ejecutor cambia de nombre se registra como desviación.                                                  |
| Sin portal de escritorio en Linux (WM mínimos)                              | Exportar cae a `data_dir/exports/`; importar muestra un toast con la ruta de la carpeta para copiar el archivo allí a mano.                                 |
| La UI escribe `config.json` mientras el usuario lo edita en el editor JSON  | El editor JSON detecta el cambio en disco y ofrece `Reload` / `Keep mine`; nunca se sobrescribe un borrador sin preguntar.                                  |
| Muchos parches seguidos (campo numérico mantenido pulsado) saturan el disco | Coalescencia por ruta y como máximo una escritura cada 50 ms en el worker.                                                                                  |
| Enumerar fuentes en sistemas con miles de familias supera 50 ms             | Solo al abrir el selector (no al abrir la pantalla) y cacheado; la `Database` ya está cargada en memoria.                                                   |
| `ConfigWarning.path` no se puede mapear a una línea (clave ausente)         | El diagnóstico se marca en la línea de la clave padre más cercana o, si no existe, en la línea 1.                                                           |
| `preserve_order` cambia el orden de claves en otros JSON (`history.json`…)  | Solo afecta al orden de serialización de `Value`; los structs serializan en orden de campos. Los tests existentes de `transfer` y del almacén lo verifican. |
| Una tecla global (`ctrl+,`) choca con una TUI                               | La acción es configurable o desactivable (`null`), como el resto de atajos.                                                                                 |

## Qué **no** entra en esta spec

- Sincronización en la nube y tienda online de temas.
- Claves y filas de editor/navegador preferido y de comportamiento al cerrar (SPEC 11 y SPEC 12).
- Edición de `themes/*.json` como texto.
- Varias combinaciones por acción, acordes y atajos de ratón.
- Selector de color 2D o cuentagotas.
- Vista previa de cada fuente con su propia tipografía.
- Restablecer por categoría.
- Deshacer/rehacer de cambios hechos con controles.

Cada uno de esos puntos, si entra, irá en su propia spec.
