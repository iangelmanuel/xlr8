# SPEC 09 — Historial inteligente, autocompletado y estadísticas

> **Estado:** Implementado
> **Depende de:** SPEC 04, SPEC 06, SPEC 07, SPEC 08
> **Fecha:** 2026-12-01
> **Objetivo:** Sugerir comandos en el editor de entrada a partir de un historial persistente que solo aprende de comandos exitosos y de fuentes locales, y registrar estadísticas de uso visibles en un panel, todo en memoria y persistido en JSON exportable.

## Por qué existe esta spec

El usuario quiere un autocompletado "por memoria": que xlr8 aprenda lo que escribe y lo sugiera, pero sin ensuciar las sugerencias con typos ni comandos que fallaron.
SPEC 08 dejó el punto de extensión (`CompletionProvider`, ghost text, `cursor_pixel_rect()`) y los `CommandRecord` con exit code; esta spec los conecta a un historial real, a proveedores locales (PATH, archivos, git, scripts) y a estadísticas.

Prioridad de xlr8: calcular sugerencias cuesta menos de 1 ms por tecla con 50 000 entradas, ninguna lectura de disco ni proceso git ocurre en el hilo de UI, y toda escritura a disco es atómica, con debounce y en segundo plano.
El escritor JSON en segundo plano de esta spec es el que reutilizará SPEC 13 para `session.json`.

Sin IA y sin red: todas las sugerencias salen de datos locales.

## Alcance

**Dentro:**

- **Configuración (`src/config/mod.rs`, `src/config/schema.rs`, `schemas/config.schema.json`):**
  - Nueva sección `"history": { "enabled": true, "max_entries": 10000 }` con recarga en caliente.
  - `enabled: false` detiene el registro de historial **y** de estadísticas (las sugerencias siguen usando lo ya guardado).
  - `max_entries` se acota a `100..=100000`; al bajar el límite en caliente se recorta el historial por menor puntuación.
- **Rutas (`src/config/paths.rs`):** `Paths::history_file()` → `data_dir/history.json` y `Paths::stats_file()` → `data_dir/stats.json`.
- **Hora local (`src/localtime.rs`):** `local_offset_secs(at: SystemTime) -> i32` con APIs del SO (`localtime_r`/`tm_gmtoff` en Unix, `GetTimeZoneInformation` en Windows), fallback UTC. Se usa para agrupar estadísticas por día local.
- **Historial (`src/history/mod.rs`):**
  - Solo se vuelven sugeribles los `CommandRecord` con texto (`OSC 633;E`), `state == Succeeded` y `exit_code == Some(0)`, de cualquier pestaña integrada (modo `Editor` o `Classic` integrado).
  - Fallidos, interrumpidos o sin texto no entran al historial; sí cuentan en estadísticas.
  - **Privacidad:** un comando cuyo texto empieza por espacio o tabulador nunca entra al historial. En modo `Editor` la fuente de verdad es el texto que envió el editor (la pestaña marca el siguiente registro como privado); en `Classic` se usa el texto de `OSC 633;E`.
  - Deduplicación por texto exacto (tras quitar espacios finales). Repetir un comando incrementa `count`, actualiza `last_used` y el uso por proyecto.
  - Los comandos multilínea se guardan; aparecen en el popup y en `Ctrl+R`, nunca como ghost text.
  - **Proyecto:** la raíz del repo git que contiene el `cwd` del comando (primer ancestro con `.git`), resuelta en segundo plano y cacheada por `cwd`. Sin repo, el comando no tiene proyecto.
  - **Ranking (frecencia):** `score = count × peso(edad) × bonus_proyecto`, con `peso` = 4.0 (<1 h), 2.0 (<1 día), 1.0 (<7 días), 0.5 (<30 días), 0.25 (resto) y `bonus_proyecto` = 2.0 si la entrada se usó en el proyecto de la pestaña activa. Empates: `last_used` descendente.
  - Al superar `max_entries` se desaloja en lote el 1 % de menor puntuación global (sin proyecto).
  - **Pausa y borrado:** acciones de paleta `Pause history` / `Resume history` (solo en memoria, sesión actual; `history.enabled` sigue siendo el valor persistente) y `Clear history` (confirmación en dos pasos; vacía memoria y reescribe `history.json` vacío).
- **Estadísticas (`src/history/stats.rs`):**
  - Por cada `CommandRecord` terminado de una pestaña integrada (con historial no pausado): total ejecutados, éxitos, fallos, interrumpidos y suma de duraciones.
  - **Comandos más usados:** por programa (primer token del primer segmento; sin ruta; sin extensión de `PATHEXT` y en minúsculas en Windows), con `count`, éxitos y duración total. Top 10 en el panel.
  - **Directorios más usados:** por `cwd`, top 10.
  - **Comandos más lentos:** top 10 por línea completa con duración, `cwd` y fecha. Los comandos privados (espacio inicial) cuentan en totales, programa y directorio, pero **nunca** guardan su línea.
  - **Tiempo de uso por día:** segundos con la ventana enfocada, por fecha local `YYYY-MM-DD`. Se acumula sin timers: en cada evento de entrada o cambio de foco se suma el intervalo desde la última actividad si la ventana tenía foco y el intervalo es ≤ 5 min (más largo cuenta como inactividad). Retención: 365 días.
  - Mapas acotados: 500 programas y 1 000 directorios (al guardar se descartan los de menor `count`).
  - Acción de paleta `Reset statistics` con confirmación en dos pasos.
- **Almacén en segundo plano (`src/history/store.rs`):**
  - Hilo `history-store` que carga `history.json` y `stats.json` al arrancar y entrega el resultado al hilo de UI con `UserEvent::HistoryLoaded`. Hasta entonces no hay sugerencias de historial ni se bloquea nada.
  - Patrón espejo: el hilo de UI aplica cada cambio a su `History`/`Stats` en memoria y envía el mismo `StoreEvent` al hilo, que mantiene su copia, serializa y escribe. Nunca se serializa en el hilo de UI.
  - Escritura con `write_atomic` (SPEC 04), debounce de 2 s tras el último cambio y como máximo 30 s de retraso con cambios continuos.
  - Antes de escribir compara el `mtime` del archivo con el de su última escritura: si cambió fuera (p. ej. `--import-settings` con xlr8 abierto), recarga y fusiona (historial) o adopta el archivo externo (estadísticas) antes de aplicar sus cambios pendientes.
  - Al cerrar la app: `StoreEvent::Shutdown` fuerza un flush y el hilo de UI espera como máximo 1 s.
  - Archivo corrupto o de `version` desconocida: se renombra a `<nombre>.corrupt-<unix_ts>.json`, se arranca vacío y se muestra un toast de aviso.
  - Escritor genérico reutilizable `JsonWriter` (`src/persist.rs`): cola por ruta con coalescencia, debounce y `write_atomic`, pensado para que SPEC 13 lo use con `session.json`.
- **Ghost text (`src/suggest/mod.rs`, `src/editor/mod.rs`):**
  - `SuggestionEngine` implementa `CompletionProvider` y sustituye a `NullCompletionProvider` en `App`.
  - Solo historial, prefijo exacto sensible a mayúsculas, mejor puntuación con el proyecto de la pestaña activa; nunca la entrada idéntica al texto actual.
  - Condiciones: texto no vacío, de una sola línea, cursor al final, sin selección, popup cerrado y `InputMode::Editor`.
  - `→` o `End` aceptan el ghost completo solo cuando hay ghost visible; si no, mantienen su comportamiento de SPEC 08.
  - `Ctrl+→` (`Option+→` en macOS) acepta hasta el final de la siguiente palabra del ghost cuando hay ghost visible; si no, mueve por palabra como en SPEC 08.
- **Historial con `↑`/`↓` en el editor:** se conecta al historial persistente. La lista es: comandos de la sesión de la pestaña (incluidos los fallidos, para poder corregir un typo) seguidos del historial persistente por `last_used` descendente, deduplicada.
- **Popup de sugerencias con `Tab` (`src/suggest/`, `src/ui/completion_popup.rs`):**
  - Estilo zsh: 1 candidato → se inserta directo; varios → se inserta el prefijo común (si alarga el token) y se abre el popup.
  - Con el popup abierto: `Tab`/`↓` siguiente, `Shift+Tab`/`↑` anterior, `Enter` acepta sin ejecutar, `Esc` cierra, clic acepta, seguir tecleando refiltra; borrar hasta antes del inicio del token lo cierra.
  - Anclado a `cursor_pixel_rect()` (encima del editor), máximo 10 filas visibles con scroll, máximo 50 candidatos. Cada fila muestra etiqueta y una etiqueta de origen en `ui.text_muted` (`history`, `command`, `file`, `dir`, `git`, `branch`, `script`).
  - Sin candidatos: no abre nada y no inserta tabulador.
  - **Contexto:** el analizador reutiliza el lexer de `highlight.rs` para saber el segmento de pipeline y el token bajo el cursor.
  - **Proveedores por contexto:**
    - Primer token del segmento: entradas del historial cuyo texto empieza por todo lo escrito (reemplazan la línea entera), y ejecutables del `PATH` + builtins del `CommandIndex` de SPEC 08 por prefijo.
    - Argumentos: archivos y carpetas del directorio indicado por el token (relativo al `cwd` de la pestaña); carpetas con separador final de la plataforma; rutas con espacios entre comillas según el shell; ocultos solo si el token empieza por `.`.
    - `git <token>`: subcomandos comunes (lista estática). Tras `checkout`, `switch`, `merge`, `rebase`, `branch`, `push`, `pull`, `diff`, `log`: ramas locales y remotas.
    - `npm run`, `pnpm run`, `yarn`, `bun run`: claves de `scripts` de `package.json` del `cwd`.
    - `make`: targets del `Makefile` del `cwd` (líneas `nombre:` sin `.` inicial ni `%`).
    - `cargo`: subcomandos estáticos + claves de `[alias]` de `.cargo/config.toml` del `cwd` o sus ancestros hasta la raíz del proyecto.
- **Trabajador de sugerencias (`src/suggest/worker.rs`, `src/git.rs`):**
  - Hilo `suggest-worker` que lee listados de directorio (máximo 2 000 entradas), `package.json`, `Makefile`, `.cargo/config.toml` y resuelve raíces de proyecto. Cachea por ruta con `mtime`.
  - La pestaña pide precarga al cambiar de `cwd` (`OSC 7`); `Tab` usa la caché y, si falta algo, pide la carga y el popup se actualiza con `UserEvent::SuggestCacheUpdated` si sigue abierto.
  - Las ramas se obtienen con `git for-each-ref --format=%(refname:short) refs/heads refs/remotes` en el hilo de `GitWorker`, cacheadas por raíz de repo y refrescadas con `GitStatusUpdated`.
  - `CommandIndex` publica además una lista ordenada de nombres para búsqueda por prefijo.
- **Búsqueda en historial con `Ctrl+R` (`src/ui/history_search.rs`):**
  - Nueva acción `history_search` (`ctrl+r` en Windows, Linux y macOS), activa solo en `InputMode::Editor`; en `DirectCommand`, `DirectTui` y `Classic` `Ctrl+R` sigue yendo al PTY.
  - Popup anclado sobre el editor con caja de texto y búsqueda difusa (`fuzzy_score` de SPEC 07) sobre todo el historial. Orden: puntuación difusa y después frecencia. Cada fila muestra el comando (primera línea + `↵` si es multilínea), `count` y uso relativo (`3d`).
  - `↑`/`↓` navegan, `Enter` inserta en el editor sin ejecutar, `Esc` cierra restaurando el borrador.
  - Al abrir, la caja se rellena con el texto actual del editor.
  - Refiltro incremental: si la consulta extiende la anterior, solo se filtran los resultados previos.
- **Panel de estadísticas (`src/ui/stats_panel.rs`):**
  - Modal centrado como la paleta (`Esc` o clic fuera cierra), con scroll vertical, dibujado con primitivas del toolkit de SPEC 06 y tokens del tema.
  - Contenido: resumen (comandos ejecutados, tasa de éxito, duración media), barras horizontales de los 10 programas y 10 directorios más usados, barras verticales del tiempo de uso de los últimos 14 días, y lista de los 10 comandos más lentos.
  - Estado vacío: texto `"No statistics yet"`.
  - Se abre con la acción `open_stats` (sin atajo por defecto, configurable), desde la paleta y desde una entrada `Statistics` al pie del menú lateral (nuevo `Icon::Chart`).
- **Paleta (`src/ui/palette.rs`):** nuevas acciones `open_stats`, `pause_history` (la etiqueta alterna `Pause history` / `Resume history`), `clear_history` y `reset_stats`.
  - Confirmación en dos pasos para `clear_history` y `reset_stats`: el primer `Enter` cambia la fila a `"Confirm: clear N entries?"` / `"Confirm: reset statistics?"` y mantiene la paleta abierta; el segundo `Enter` ejecuta; mover la selección o cerrar la paleta cancela.
- **Exportación (`src/config/transfer.rs`):**
  - El paquete `xlr8-settings.json` sube a `format: 2` con campos opcionales `"history"` y `"stats"` (contenido de los archivos tal cual). `--export-settings` los incluye si existen.
  - `--import-settings` acepta `format` 1 y 2. El historial importado se **fusiona** (suma `count`, máximo `last_used`, fusión de proyectos, recorte a `max_entries`). Las estadísticas importadas **reemplazan** `stats.json`, guardando el anterior como `stats.json.bak`.
  - Todo se valida antes de escribir nada, como en SPEC 04.
- **Cierre de release `v0.10.0`:** `Cargo.toml` (`0.10.0`), `CHANGELOG.md`, `README.md`, `docs/ROADMAP.md`, `docs/configuration.md` (sección `history`, formato 2 del paquete) y `docs/shortcuts.md` (`history_search`, `open_stats`, aceptar ghost, `Tab`).

**Fuera de alcance (para specs futuras):**

- UI de ajustes completa, incluidos los controles visuales de `history` (SPEC 10).
- Autocompletado con IA o cualquier sugerencia que use red.
- Flags por subcomando (`git commit --amend`), workspaces de Cargo, `justfile` y otros gestores de tareas.
- Filtros en `Ctrl+R` por proyecto o directorio, y edición o borrado de entradas sueltas del historial.
- Lista de patrones de exclusión configurables (más allá del espacio inicial).
- Sincronización del historial entre máquinas.
- Corregir la hora de la cabecera de bloque (hoy en UTC) a hora local: va a `docs/ROADMAP.md` como fix de patch usando `src/localtime.rs`.

## Modelo de datos

### Configuración (`src/config/mod.rs`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct HistoryConfig {
    /// Record successful commands and usage statistics.
    pub enabled: bool,
    /// Maximum stored history entries (clamped to 100..=100000).
    #[schemars(range(min = 100, max = 100000))]
    pub max_entries: usize,
}
```

Se añade `pub history: HistoryConfig` a `Config` y `"history"` a `CONFIG_KEYS`. Defaults: `enabled = true`, `max_entries = 10000`.

### Historial (`src/history/mod.rs`)

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectUse {
    pub root: PathBuf,
    pub count: u32,
    pub last_used: u64, // unix seconds
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub command: String,
    pub count: u32,
    pub last_used: u64, // unix seconds
    /// At most 4 projects, the least used is dropped.
    pub projects: Vec<ProjectUse>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct HistoryFile {
    pub version: u32, // 1
    pub entries: Vec<HistoryEntry>,
}

pub struct History {
    entries: Vec<HistoryEntry>,
    /// Indices into `entries` sorted by `command` bytes: prefix = binary search range.
    sorted: Vec<u32>,
    by_command: HashMap<Box<str>, u32>,
    max_entries: usize,
    /// Pause from the palette (memory only).
    paused: bool,
}

/// A finished command ready to be recorded (built on the UI thread).
#[derive(Debug, Clone)]
pub struct FinishedCommand {
    pub command: Option<String>,
    pub private: bool,
    pub cwd: Option<PathBuf>,
    pub project: Option<PathBuf>,
    pub state: CommandState,
    pub exit_code: Option<i32>,
    pub duration: Option<Duration>,
    pub finished_at: SystemTime,
}
```

Ejemplo de `history.json`:

```json
{
  "version": 1,
  "entries": [
    {
      "command": "cargo test",
      "count": 42,
      "last_used": 1764547200,
      "projects": [
        {"root": "C:/dev/xlr8", "count": 40, "last_used": 1764547200}
      ]
    }
  ]
}
```

### Estadísticas (`src/history/stats.rs`)

```rust
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Totals {
    pub executed: u64,
    pub succeeded: u64,
    pub failed: u64,
    pub interrupted: u64,
    pub total_duration_ms: u64,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ProgramStat {
    pub count: u64,
    pub succeeded: u64,
    pub total_duration_ms: u64,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct DayStat {
    pub active_secs: u64,
    pub commands: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlowCommand {
    pub command: String,
    pub cwd: Option<PathBuf>,
    pub duration_ms: u64,
    pub finished_at: u64, // unix seconds
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Stats {
    pub version: u32, // 1
    pub totals: Totals,
    pub programs: HashMap<String, ProgramStat>, // max 500
    pub dirs: HashMap<String, u64>,             // max 1000
    pub days: BTreeMap<String, DayStat>,        // "YYYY-MM-DD" local, 365 days
    pub slowest: Vec<SlowCommand>,              // top 10, never private
}
```

### Almacén, eventos y persistencia (`src/history/store.rs`, `src/persist.rs`, `src/event.rs`)

```rust
pub enum StoreEvent {
    Record(FinishedCommand),
    ActiveTime { day: String, secs: u64 },
    SetMaxEntries(usize),
    ClearHistory,
    ResetStats,
    Shutdown,
}

/// Debounced atomic JSON writer, one pending payload per path (reused by SPEC 13).
pub struct JsonWriter { /* tx: mpsc::Sender<WriteJob> */ }
```

Nuevas variantes de `UserEvent`:

- `HistoryLoaded { history: Box<History>, stats: Box<Stats>, warnings: Vec<String> }`.
- `SuggestCacheUpdated { path: PathBuf }`.
- `ProjectRootResolved { cwd: PathBuf, root: Option<PathBuf> }`.
- `GitRefsUpdated { root: PathBuf, refs: Vec<String> }`.

### Sugerencias (`src/suggest/`, `src/editor/mod.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    History,
    Command,
    File,
    Dir,
    Git,
    Branch,
    Script,
}

// Extends the SPEC 08 type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub insert_text: String,
    pub detail: Option<String>,
    pub kind: CompletionKind,
    /// Byte range of the editor text replaced on accept.
    pub replace: Range<usize>,
}

pub struct SuggestionEngine {
    history: History,
    index: CommandIndex,
    cache: SuggestCache, // dir listings, scripts, cargo aliases, git refs, project roots
    worker: SuggestWorker,
}
```

`EditorSnapshot` gana `project: Option<PathBuf>`. `Tab` gana `project_root: Option<PathBuf>`, `next_record_private: bool` y `last_recorded_cmd_id: u64`.

### Atajos, widgets e iconos (`src/bindings.rs`, `src/ui/state.rs`, `src/ui/icons.rs`)

| Acción (`config.json`) | Windows / Linux | macOS    | Notas                                   |
| ---------------------- | --------------- | -------- | --------------------------------------- |
| `history_search`       | `ctrl+r`        | `ctrl+r` | Solo en `InputMode::Editor`             |
| `open_stats`           | `null`          | `null`   | Sin atajo por defecto; paleta y sidebar |
| `pause_history`        | `null`          | `null`   | Solo paleta; alterna pausa/reanudación  |
| `clear_history`        | `null`          | `null`   | Solo paleta; confirmación en dos pasos  |
| `reset_stats`          | `null`          | `null`   | Solo paleta; confirmación en dos pasos  |

`→`, `End`, `Ctrl+→`/`Option+→` y `Tab` son teclas del editor (como el resto de la edición de SPEC 08), no acciones de `Keymap`.

`WidgetId` añade `CompletionItem(usize)`, `HistorySearchItem(usize)`, `StatsPanel` y `SidebarStats`. `Icon` añade `Chart`.

Convenciones:

- Fechas en disco: segundos unix (`u64`); días de estadísticas en fecha local `YYYY-MM-DD`.
- Rutas en JSON con `/` en todas las plataformas al serializar raíces de proyecto y `cwd`.
- El hilo de UI nunca lee archivos, lista directorios ni lanza `git` para sugerencias: solo consulta cachés en memoria.

## Plan de implementación

1. **Configuración, rutas y hora local (`src/config/mod.rs`, `src/config/schema.rs`, `schemas/config.schema.json`, `src/config/paths.rs`, `src/localtime.rs`):** añadir `HistoryConfig` con clamping, regenerar el esquema, añadir `history_file()`/`stats_file()` y `local_offset_secs` con fallback UTC. Tests de parseo, clamping, rutas y fecha local.
2. **Modelo de historial (`src/history/mod.rs`):** `History` con índice ordenado, `record`, deduplicación, proyectos (máx. 4), frecencia, desalojo en lote, consulta por prefijo (`best_prefix`, `prefix_candidates`), lista para `↑`/`↓`, fusión e (de)serialización. Tests unitarios y test de rendimiento con 50 000 entradas que verifica `best_prefix` < 1 ms (prefijo de 1 carácter, build release).
3. **Modelo de estadísticas (`src/history/stats.rs`):** `Stats::record`, extracción de programa por plataforma, top 10 de lentos sin privados, `add_active_time`, recortes (500/1 000/365) y (de)serialización. Tests unitarios.
4. **Escritor y almacén en segundo plano (`src/persist.rs`, `src/history/store.rs`, `src/event.rs`, `src/main.rs`):** `JsonWriter` (coalescencia por ruta, debounce 2 s, máximo 30 s, `write_atomic`), hilo `history-store` con carga inicial, patrón espejo, detección de cambio externo por `mtime`, archivos corruptos y flush al cerrar (espera ≤ 1 s). Tests con directorio temporal.
5. **Registro desde las pestañas (`src/tabs.rs`, `src/app.rs`):** al recibir `CommandLogChanged`, registrar los `CommandRecord` terminados posteriores a `last_recorded_cmd_id` en `History`, `Stats` y el almacén; marcar privado el envío del editor con espacio inicial; sumar tiempo activo en eventos de entrada y foco; respetar `history.enabled` y la pausa. Manual: ejecutar comandos y ver `history.json`/`stats.json` en `data_dir`.
6. **Exportación formato 2 (`src/config/transfer.rs`):** añadir `history`/`stats` opcionales, aceptar `format` 1 y 2, fusionar historial y reemplazar estadísticas con `.bak`, validando todo antes de escribir. Tests de ida y vuelta y de compatibilidad con `format: 1`.
7. **Ghost text e historial `↑`/`↓` (`src/suggest/mod.rs`, `src/editor/mod.rs`, `src/app.rs`):** `SuggestionEngine` como `CompletionProvider`, condiciones del ghost, aceptación con `→`/`End` y por palabra con `Ctrl+→`/`Option+→`, y lista de `↑`/`↓` (sesión + persistente). Tests unitarios de aceptación y condiciones.
8. **Trabajador de sugerencias y raíces de proyecto (`src/suggest/worker.rs`, `src/git.rs`, `src/editor/highlight.rs`):** hilo `suggest-worker` con listados, `package.json`, `Makefile`, `.cargo/config.toml`, raíces de proyecto y caché por `mtime`; `git for-each-ref` en `GitWorker` con caché por repo; lista ordenada en `CommandIndex`; precarga en `OSC 7`. Tests de parseo de `package.json`, `Makefile` y alias de cargo.
9. **Contexto y proveedores (`src/suggest/context.rs`, `src/suggest/providers.rs`):** análisis del token bajo el cursor con el lexer de SPEC 08, proveedores por contexto, rango `replace`, prefijo común, comillas de rutas con espacios por shell. Tests unitarios por proveedor y contexto.
10. **Popup de `Tab` (`src/ui/completion_popup.rs`, `src/app.rs`, `src/ui/state.rs`):** comportamiento estilo zsh, navegación, refiltro, anclaje a `cursor_pixel_rect()`, etiqueta de origen y actualización con `SuggestCacheUpdated`.
11. **Búsqueda `Ctrl+R` (`src/ui/history_search.rs`, `src/bindings.rs`, `src/app.rs`):** acción `history_search` solo en modo `Editor`, búsqueda difusa incremental, inserción sin ejecutar y restauración del borrador con `Esc`. Tests de refiltro incremental.
12. **Paleta, sidebar y panel de estadísticas (`src/ui/palette.rs`, `src/ui/sidebar.rs`, `src/ui/icons.rs`, `src/ui/stats_panel.rs`, `src/bindings.rs`):** acciones `open_stats`, `pause_history`, `clear_history`, `reset_stats` con confirmación en dos pasos, entrada `Statistics` al pie del sidebar e `Icon::Chart`, y modal con resumen, barras y lista de lentos.
13. **Verificación y cierre de release `v0.10.0`:** medir ghost text y popup con 50 000 entradas, verificar en `pwsh`, `bash`, `zsh` y `fish`, actualizar `Cargo.toml` (`0.10.0`), `CHANGELOG.md`, `README.md`, `docs/ROADMAP.md` (incluido el fix de hora local de bloques), `docs/configuration.md` y `docs/shortcuts.md`, y pasar `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release`.

## Criterios de aceptación

- [ ] Un comando con exit code `0` aparece en `history.json` tras ≤ 30 s; uno con exit code distinto de `0` o interrumpido no aparece, pero incrementa `failed`/`interrupted` en `stats.json`.
- [ ] Un comando que empieza por espacio no aparece en `history.json` ni en `slowest`, enviado tanto desde el editor como en modo `Classic` integrado.
- [ ] Ejecutar dos veces el mismo comando deja una sola entrada con `count: 2`.
- [ ] Con `"history": { "enabled": false }` no se añaden entradas ni estadísticas; `Pause history` en la paleta hace lo mismo hasta `Resume history` o reiniciar.
- [ ] `Clear history` y `Reset statistics` exigen un segundo `Enter` y, tras confirmar, vacían memoria y archivo.
- [x] Bajar `max_entries` en caliente recorta `history.json` al nuevo límite.
- [ ] Al escribir el prefijo de un comando del historial aparece su ghost text en `ui.text_muted`; `→` o `End` lo aceptan entero y `Ctrl+→` (`Option+→` en macOS) acepta una palabra; sin ghost, esas teclas se comportan como en SPEC 08.
- [ ] Un comando usado en el repo actual se sugiere antes que uno con igual `count` y edad usado solo en otro repo.
- [ ] `Tab` con un único candidato lo inserta; con varios inserta el prefijo común y abre el popup, que se navega con `Tab`/`Shift+Tab`/`↑`/`↓`, acepta con `Enter` sin ejecutar y cierra con `Esc`.
- [ ] El popup ofrece ejecutables del `PATH` en el primer token, archivos y carpetas del `cwd` en argumentos, subcomandos y ramas tras `git`, scripts de `package.json` tras `npm run`, targets tras `make` y alias tras `cargo`.
- [ ] `Ctrl+R` en modo `Editor` abre la búsqueda difusa, `Enter` inserta sin ejecutar y `Esc` restaura el borrador; en `vim`, `htop` o modo `Classic`, `Ctrl+R` llega al PTY.
- [ ] El panel de estadísticas se abre desde la paleta y desde `Statistics` en el sidebar, y muestra ejecutados, tasa de éxito, duración media, top 10 programas, top 10 directorios, uso de los últimos 14 días y top 10 lentos.
- [ ] Con la ventana enfocada y actividad durante 10 minutos, el día local actual suma ≈ 600 s (±10 %); 10 minutos sin foco no suman nada.
- [x] `--export-settings` produce `format: 2` con `history` y `stats`; `--import-settings` acepta paquetes `format: 1` y `format: 2`, fusiona el historial y deja `stats.json.bak`.
- [ ] Un `history.json` corrupto se renombra a `.corrupt-<ts>.json`, la app arranca y muestra un toast. *(Renombrado y aviso cubiertos por tests del almacén; el toast en la app queda para la verificación manual.)*
- [x] El test de rendimiento verifica `best_prefix` < 1 ms con 50 000 entradas; el arranque no espera a la carga del historial ni a la indexación del `PATH`.
- [x] Ninguna función del hilo de UI lee disco, lista directorios ni lanza `git` para sugerencias (revisado en code review: todo pasa por `suggest-worker`, `GitWorker` o `history-store`).
- [x] Existen tests unitarios verdes para `HistoryConfig`, `History`, `Stats`, `JsonWriter`, el almacén, la exportación formato 2, el ghost text, el contexto y cada proveedor, y el refiltro de `Ctrl+R`.
- [ ] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows, Linux y macOS. *(Verificado en Windows; Linux y macOS pendientes de CI.)*
- [x] `Cargo.toml` está en `0.10.0`, y `CHANGELOG.md`, `README.md`, `docs/ROADMAP.md`, `docs/configuration.md` y `docs/shortcuts.md` están actualizados.

## Decisiones

- **Sí:** Solo exit code `0` entra al historial sugerible. Es el filtro que pidió el usuario contra typos y comandos rotos; los fallidos siguen en estadísticas.
- **Sí:** Historial alimentado por cualquier pestaña integrada (`Editor` y `Classic`). Aprende de todo lo que el usuario ejecuta, no solo de lo que pasa por el editor.
- **Sí:** El texto enviado por el editor decide la privacidad en modo `Editor`. Algunos shells (`HISTCONTROL=ignorespace`) recortan o descartan el texto de `OSC 633;E`; el editor sabe con certeza si había espacio inicial.
- **Sí:** Frecencia tipo zoxide (`count × peso(edad)`) con bonus ×2 por proyecto. Barata de calcular por candidato y predecible.
- **Sí:** `Vec` ordenado + búsqueda binaria para prefijos en vez de trie. Menos memoria y mejor localidad de caché; con 50 000 entradas el rango se puntúa en < 1 ms.
- **No:** Trie. Más memoria por nodo y más código para el mismo coste práctico.
- **Sí:** Patrón espejo con hilo `history-store`. El hilo de UI nunca serializa ni escribe; el coste es duplicar el historial en memoria (~5 MB con 50 000 entradas).
- **No:** Serializar en el hilo de UI y enviar bytes. Serializar 50 000 entradas rompe el presupuesto de latencia.
- **Sí:** `JsonWriter` genérico en `src/persist.rs`. SPEC 13 lo reutiliza para `session.json` sin rehacer debounce ni escritura atómica.
- **Sí:** Ghost text solo desde historial, prefijo exacto y cursor al final. Predecible, barato y no reescribe lo tecleado.
- **No:** Ghost text desde el `PATH` o insensible a mayúsculas. Ruido y riesgo de reescribir lo escrito.
- **Sí:** `Tab` estilo zsh (insertar directo con 1 candidato, prefijo común y popup con varios). Familiar para usuarios de shells modernos.
- **No:** Popup automático al teclear. Más ruido visual y más trabajo por tecla.
- **Sí:** `↑`/`↓` muestra primero la sesión (incluidos fallidos) y luego el historial persistente. Permite corregir el typo recién fallado sin ensuciar el historial sugerible.
- **Sí:** `Ctrl+R` solo en modo `Editor` e inserta sin ejecutar. En `Classic`/TUIs el shell o la app conservan su `Ctrl+R`; insertar evita ejecuciones accidentales.
- **Sí:** `history.enabled` y `max_entries` en `config.json`; pausa desde paleta solo en memoria. Respeta que la UI no escribe `config.json` hasta SPEC 10.
- **Sí:** Una sola pausa para historial y estadísticas. Un único interruptor de privacidad fácil de entender.
- **Sí:** Tiempo de uso = ventana enfocada con corte por inactividad de 5 min, sin timers. Refleja uso real y no añade wakeups en reposo.
- **No:** Suma de duraciones de comandos o tiempo con la app abierta. La primera ignora el tiempo escribiendo/leyendo; la segunda se infla en segundo plano.
- **Sí:** Más usados por programa, más lentos por línea completa. El programa agrupa útilmente; la línea completa identifica qué fue lento.
- **Sí:** Panel de estadísticas como modal centrado. Reutiliza el patrón de la paleta; la sidebar es demasiado estrecha para barras legibles.
- **No:** Pestaña especial para estadísticas. Exige un tipo de pestaña no-terminal en `TabManager`; demasiado alcance.
- **Sí:** Paquete de exportación `format: 2` con campos opcionales, fusión de historial y reemplazo de estadísticas con `.bak`. Compatible con paquetes antiguos y sin perder historial local al importar.
- **Sí:** Hora local con APIs del SO en `src/localtime.rs`. Sin nuevas dependencias; las estadísticas por día deben usar el día del usuario, no UTC.
- **No:** Añadir `chrono` o `time`. Dependencia extra para un único cálculo de offset.
- **Sí:** Proveedores git/scripts estáticos + lectura ligera en segundo plano con caché por `mtime`. Cubre los casos frecuentes sin coste en el hilo de UI.
- **No:** Flags por subcomando, workspaces de Cargo o `justfile`. Mucho alcance para poco valor en esta versión.

## Desviaciones aprobadas durante la implementación

- **`JsonWriter` sin hilo propio** (decidido por el usuario en el paso 4): es un planificador de debounce por ruta (2 s / máx. 30 s) con `write_atomic` que vive en el hilo dueño de los datos (`history-store`; en SPEC 13, el de la sesión). Así se serializa solo cuando toca escribir y la comprobación de `mtime` ocurre justo antes de escribir. Sustituye al `tx: mpsc::Sender<WriteJob>` del modelo de datos.
- **`History` con `keys: Vec<RankKey>`** alineado con `sorted`: claves de ranking contiguas (count, `last_used`, longitud, multilínea, proyectos internados). Con solo `sorted` y punteros a cada entrada `best_prefix` tardaba ~10 ms en release; con las claves contiguas, ~0,3 ms. No hizo falta la mitigación de cortar candidatos.
- **`Tab.private_cmd_id: Option<u64>`** en lugar de `next_record_private: bool`: al enviar desde el editor con espacio inicial se anota el id exacto del siguiente registro (`CommandLog::next_id()`), robusto ante eventos desordenados. `Tab` gana además `history_nav` (lista de `↑`/`↓` cacheada durante el recorrido).
- **Hora local en Windows:** `GetTimeZoneInformation` + `SystemTimeToTzSpecificLocalTime`, para que el offset aplique el horario de verano de la fecha consultada.
- **Separador de carpetas en el popup:** `\` para pwsh/PowerShell en Windows, pero `/` para bash, zsh y fish también en Windows (Git Bash interpreta `\` como escape); si el token ya tiene separador se respeta.
- **`Stats` con `Default` manual** para que `version` sea `1`.
- **`FuzzyQuery`** en `src/ui/palette.rs`: el mismo algoritmo y puntuación que `fuzzy_score`, preparado por consulta y sin reservas por texto. Con `fuzzy_score` directo, `Ctrl+R` sobre 50 000 entradas tardaba ~100 ms; ahora ~18 ms en el peor caso. El test de `Ctrl+R` es una guarda de 50 ms (la spec no fija presupuesto).
- **`prefix_candidates`** selecciona los N mejores en O(n) antes de ordenar: el popup de `Tab` con 50 000 entradas baja de ~11 ms a ~1,2 ms.
- **Icono `Chart`:** subset de Lucide regenerado con `lucide-static` 1.85.0 (`chart-column`, `U+E2A3`), verificando que los 24 codepoints existentes no cambian (25 glifos, 8,1 KiB).
- **`HistoryLoaded` también tras adoptar un archivo cambiado fuera**, para que la UI vea lo importado con xlr8 abierto.
- **Comportamientos no especificados:** `Tab` con el primer token vacío no ofrece candidatos; el popup de `Tab` no hace scroll con la rueda (solo teclado, a `docs/ROADMAP.md`); el primer `Tab` en una carpeta aún sin listar pide el listado y no abre nada; `clear_history`/`reset_stats` asignados a un atajo por el usuario se ejecutan sin la confirmación de la paleta; el historial en el popup aparece solo en el primer token.
- **Lexer puro `lex()`** extraído de `highlight_command` para reutilizarlo en el contexto de completado sin las búsquedas de `CommandIndex`.

## Riesgos

| Riesgo                                                                                      | Mitigación                                                                                                                                          |
| ------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| Un shell recorta el espacio inicial del texto de `OSC 633;E` y un comando privado se filtra | En modo `Editor` el editor marca el registro como privado; en `Classic` se documenta la limitación y se verifica en `pwsh`, `bash`, `zsh` y `fish`. |
| Prefijo de 1 carácter con 50 000 entradas supera 1 ms                                       | Test de rendimiento en release; si falla, cortar el rango tras puntuar un máximo fijo de candidatos ordenados por `count` precalculado.             |
| `--import-settings` con xlr8 abierto y el almacén sobrescribe lo importado                  | El almacén compara `mtime` antes de escribir y fusiona o adopta el archivo externo.                                                                 |
| Listar un directorio grande o en red (`node_modules`, unidades de red) tarda                | Solo en `suggest-worker`, con límite de 2 000 entradas; el popup se abre con lo disponible y se actualiza al llegar la caché.                       |
| Cierre abrupto (crash, kill) pierde los últimos cambios                                     | Debounce de 2 s y máximo 30 s; la escritura atómica nunca deja un archivo a medias.                                                                 |
| `Ctrl+R` choca con el reverse-search del shell                                              | Solo actúa en modo `Editor`, donde el shell no recibe teclas; en el resto llega al PTY. La acción es configurable o desactivable (`null`).          |
| Cálculo de hora local falla en alguna plataforma                                            | Fallback a UTC con log de aviso; las estadísticas siguen funcionando con días UTC.                                                                  |

## Qué **no** entra en esta spec

- UI de ajustes completa y controles visuales del historial (SPEC 10).
- Autocompletado con IA o con red.
- Flags por subcomando, workspaces de Cargo, `justfile` y otros gestores de tareas.
- Filtros por proyecto en `Ctrl+R` y edición o borrado de entradas sueltas.
- Patrones de exclusión configurables.
- Sincronización del historial entre máquinas.
- Corrección de la hora local en la cabecera de bloques (fix de patch en `docs/ROADMAP.md`).

Cada uno de esos puntos, si entra, irá en su propia spec.
