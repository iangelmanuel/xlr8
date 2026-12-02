# SPEC 07 — Pestañas, menú lateral, atajos y paleta de comandos

> **Estado:** Implementado
> **Depende de:** SPEC 06
> **Fecha:** 2026-12-01
> **Objetivo:** Gestionar múltiples sesiones de terminal en una ventana con barra de pestañas, menú lateral redimensionable en modo «ambos» por defecto, atajos configurables y paleta de comandos con búsqueda difusa.

## Por qué existe esta spec

Trabajar a diario con desarrollo y herramientas de IA implica tener varias sesiones abiertas a la vez (un agente en una, un servidor local en otra, pruebas o git en otra) y cambiar entre ellas con atajos instantáneos.
Esta spec transforma xlr8 de una terminal de sesión única a una multi-sesión sin sacrificar la latencia de la pestaña activa: las sesiones en segundo plano siguen procesando su PTY en sus propios hilos, pero nunca invocan al renderer de la grid.

## Alcance

**Dentro:**

- **Multi-sesión (`src/tabs.rs`, `src/session.rs`, `src/event.rs`):**
  - Cada pestaña tiene su propio `TabId`, `TermSession` (PTY, `Term`, hilos lector y waiter), estado de búsqueda (`SearchState`), `ScrollbarState`, `Timed` (bell), `osc_title`, `custom_title`, estado de actividad/comando terminado en segundo plano, `cwd`, `git_status` y `Profile`.
  - Las pestañas en segundo plano siguen leyendo y procesando bytes del PTY y marcas `OSC 133`/`7`, pero **no** reconstruyen instancias de la grid ni piden redraw por `PtyOutput`; solo actualizan metadatos de cromo (actividad, título, git) cuando cambian.
  - Crear una pestaña ejecuta el arranque del PTY/shell en un hilo dedicado (`tab-spawn`) para no bloquear el hilo de UI; si falla, muestra un toast de error sin afectar las demás pestañas.
  - Nueva pestaña en el `cwd` de la pestaña activa (obtenido vía `OSC 7` de SPEC 05) cuando el perfil no define un `cwd` explícito; si el perfil sí define `cwd` en `config.json`, se respeta; en ausencia de ambos, se usa el directorio home.
  - Cerrar una pestaña (botón `×`, clic central o atajo) mata su proceso hijo y libera su PTY de inmediato; si el proceso sale por sí solo (`PtyExited`), su pestaña se cierra automáticamente.
  - Cerrar la última pestaña cierra la ventana.
- **Barra superior unificada con barra de pestañas (`src/ui/topbar.rs`):**
  - Integra en una única barra superior: botón de mostrar/ocultar menú lateral (`Icon::PanelLeft`, visible en modos `"both"` y `"sidebar"`), zona central con pestañas horizontales (o título de la pestaña activa cuando las pestañas están ocultas), botón dividido `+` / `▾`, y los botones de acción a la derecha (Files, Browser, Settings de SPEC 06). En macOS conserva el margen izquierdo para los semáforos nativos.
  - Cada pestaña muestra: icono del perfil, título (`custom_title` → `osc_title` → `cwd` abreviado → nombre del perfil), indicador de segundo plano (punto con color de acento mientras corre un comando o llega salida en modo clásico; punto verde o rojo al terminar un comando vía `OSC 133;D`, limpiado al activar la pestaña) y botón `×` de cierre.
  - Interacciones: clic izquierdo activa, clic central cierra, doble clic (o atajo `rename_tab`) activa edición inline del título (`Enter` guarda, `Esc` cancela, cadena vacía restaura el título automático), arrastrar y soltar reordena horizontalmente, y desbordamiento con desplazamiento horizontal (rueda del ratón y auto-scroll para mantener visible la pestaña activa).
  - Botón dividido `+` / `▾`: clic izquierdo en `+` abre una pestaña con el perfil por defecto al instante; clic en `▾` (o clic derecho en `+`) despliega el menú de perfiles de SPEC 05.
- **Menú lateral (`src/ui/sidebar.rs`):**
  - Panel izquierdo que resta `ViewportInsets.left` al viewport de la terminal.
  - Redimensionable arrastrando su borde derecho (rango `160..480` px lógicos, limitado al 45 % del ancho de la ventana) y colapsable con transición suave (`AnimationMap`, 150 ms, cero wakeups en reposo).
  - Estructura de secciones extensibles (`SidebarSection`): en SPEC 07 incluye la sección `Sessions` y deja el contrato preparado para acoplar la sección de archivos en SPEC 12.
  - La sección `Sessions` muestra las pestañas en vertical con icono del perfil, título (renombrable con doble clic), `cwd` abreviado, rama de git (si está en un repo), indicador de actividad/comando terminado, botón `×` de cierre, cierre con clic central, reordenado arrastrando verticalmente, scroll vertical y botón dividido `+` / `▾`.
- **Git en segundo plano con caché por `cwd` (`src/git.rs`):**
  - `GitWorker` mantiene una caché por `cwd` y deduplica consultas cuando varias pestañas comparten directorio o repositorio.
  - Se actualiza al cambiar `cwd` (`OSC 7`), al terminar un comando (`OSC 133;D`) en cualquier pestaña y al recuperar el foco de la ventana — sin polling.
- **Modos de layout en `config.json` (`src/config/mod.rs`, `schemas/config.schema.json`):**
  - Objeto `"layout": { "mode": "both", "sidebar_width": 240, "sidebar_open": true }`:
    - `"both"` (por defecto): con el menú lateral abierto se ocultan las pestañas horizontales (la barra superior muestra el título activo como en SPEC 06); al cerrarlo aparecen las pestañas arriba, con transición suave.
    - `"tabs"`: barra de pestañas siempre visible arriba y sin menú lateral (el botón de sidebar no se muestra y el atajo `toggle_sidebar` no abre el panel).
    - `"sidebar"`: nunca se muestran pestañas horizontales; el atajo o botón colapsa y expande el menú lateral.
  - Redimensionar o colapsar interactivamente modifica el estado en memoria de la sesión actual sin escribir `config.json` (SPEC 13 lo persiste en `session.json`). Guardar `config.json` aplica cambios de `layout` en caliente.
- **Menú de perfiles (`src/ui/profile_menu.rs`):**
  - Lista los perfiles visibles de SPEC 05 (detectados + personalizados, omitiendo `hidden: true`) con icono y nombre; navegable con ratón y teclado (`↑`/`↓`/`Enter`/`Esc`), abierto desde `▾`, clic derecho en `+` o el atajo `new_tab_with_profile`.
- **Atajos de teclado configurables (`src/bindings.rs`):**
  - Ampliación de `Action` y `Keymap` con defaults por plataforma (Windows/Linux y macOS), redefinibles o desactivables (`null`) en `config.json`, detección de conflictos con aviso (toast + log) y formateo legible para mostrar en la paleta.
  - Incluye atajos de pestañas, menú lateral, paleta, búsqueda (SPEC 03) y atajos reservados para `toggle_files`, `open_browser` y `open_in_editor` (se activan en SPEC 12 y 13; en SPEC 07 muestran un toast informativo sin fallar).
  - Tests unitarios de resolución de atajos, overrides por plataforma y detección de conflictos.
- **Paleta de comandos (`src/ui/palette.rs`):**
  - Modal centrado (`Ctrl+Shift+P` / `Cmd+Shift+P`, `Esc` o clic fuera para cerrar) con caja de texto y búsqueda difusa (`fuzzy_score`) sobre:
    - Acciones (cada una muestra su atajo actual formateado).
    - Pestañas abiertas (activa la pestaña seleccionada).
    - Perfiles (abre nueva pestaña con ese perfil).
    - Temas (incluidos y de usuario en `themes/`; aplica el tema al instante en memoria sin modificar `config.json`).
  - Navegación con `↑`/`↓`/`Enter` y ratón, con resaltado del elemento seleccionado y scroll si la lista supera la altura máxima.
- **Cierre de release `v0.8.0`:**
  - `docs/shortcuts.md`, actualización de `docs/configuration.md` (`layout` y nuevos `keybindings`), `Cargo.toml` (`0.8.0`), `CHANGELOG.md`, `README.md` y `docs/ROADMAP.md`.

**Fuera de alcance (para specs futuras):**

- Splits o paneles divididos dentro de una pestaña (idea post-1.0 en `docs/ROADMAP.md`).
- Persistir pestañas abiertas, títulos, `cwd` y estado del sidebar al cerrar (SPEC 13, `session.json`).
- Cierre seguro enviando `^C` y diálogo de confirmación ante procesos activos (SPEC 13).
- Explorador de archivos dentro del menú lateral, visor de código/diff y ejecución real de `toggle_files` y `open_in_editor` (SPEC 12).
- Detección de puertos `localhost` y ejecución real de `open_browser` (SPEC 13).
- Guardar cambios de tema o layout en `config.json` desde la UI (SPEC 10).
- Múltiples ventanas independientes por proceso (se mantiene una ventana multi-sesión).

## Modelo de datos

### Configuración (`src/config/mod.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    Tabs,
    Sidebar,
    #[default]
    Both,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
#[schemars(deny_unknown_fields)]
pub struct LayoutConfig {
    /// "both" (default), "tabs", or "sidebar".
    pub mode: LayoutMode,
    /// Initial sidebar width in logical pixels (clamped to 160.0..=480.0).
    #[schemars(range(min = 160.0, max = 480.0))]
    pub sidebar_width: f32,
    /// Whether the sidebar starts open (used in "both" and "sidebar" modes).
    pub sidebar_open: bool,
}
```

Se añade `pub layout: LayoutConfig` a `Config` y `"layout"` a `CONFIG_KEYS`. Defaults: `mode = Both`, `sidebar_width = 240.0`, `sidebar_open = true`.

### Eventos y sesiones (`src/event.rs`, `src/tabs.rs`)

```rust
/// Monotonically increasing identifier of a tab within the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

/// Background indicator shown on inactive tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabActivity {
    #[default]
    None,
    /// A command is running (OSC 133;C without D) or output arrived in classic mode.
    Running,
    /// A command finished in the background (OSC 133;D).
    Finished { ok: bool },
}

pub struct Tab {
    pub id: TabId,
    pub session: TermSession,
    pub profile: Profile,
    pub osc_title: Option<String>,
    pub custom_title: Option<String>,
    pub cwd: Option<PathBuf>,
    pub git_status: Option<GitStatus>,
    pub activity: TabActivity,
    pub last_finished_cmd_id: Option<u64>,
    pub search: SearchState,
    pub scrollbar: ScrollbarState,
    pub bell: Timed,
}

pub struct TabManager {
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
}
```

En `UserEvent`, los eventos de sesión llevan `TabId`:

- `PtyOutput(TabId)`, `PtyExited(TabId)`, `CommandLogChanged(TabId)`, `Title(TabId, String)`, `ResetTitle(TabId)`, `Bell(TabId)`, `ClipboardStore(TabId, ClipboardKind, String)`.
- Nuevos eventos para creación sin bloqueo: `TabSpawned { id: TabId, profile: Profile, session: Box<TermSession>, initial_cwd: Option<PathBuf> }` y `TabSpawnFailed { id: TabId, profile_name: String, error: String }`.
- `GitStatusUpdated { generation: u64, cwd: PathBuf, status: Option<GitStatus> }` se aplica a **todas** las pestañas cuyo `cwd` coincida (actualizando tanto la barra de estado de la pestaña activa como la rama en el menú lateral).

### Atajos de teclado (`src/bindings.rs`)

Acciones añadidas a `Action` (conservando el orden de prioridad en `Action::ALL`):

| Acción (`config.json`)           | Windows / Linux      | macOS              | Notas                                                                                                                         |
| -------------------------------- | -------------------- | ------------------ | ----------------------------------------------------------------------------------------------------------------------------- |
| `new_tab`                        | `ctrl+shift+t`       | `cmd+t`            | Nueva pestaña (perfil por defecto, cwd activo)                                                                                |
| `new_tab_with_profile`           | `ctrl+shift+n`       | `cmd+shift+n`      | Abre el menú de perfiles                                                                                                      |
| `close_tab`                      | `ctrl+shift+w`       | `cmd+w`            | Cierra la pestaña activa                                                                                                      |
| `next_tab`                       | `ctrl+tab`           | `ctrl+tab`         | Pestaña siguiente (cíclico)                                                                                                   |
| `prev_tab`                       | `ctrl+shift+tab`     | `ctrl+shift+tab`   | Pestaña anterior (cíclico)                                                                                                    |
| `select_tab_1` .. `select_tab_9` | `ctrl+1` .. `ctrl+9` | `cmd+1` .. `cmd+9` | Ir a la pestaña 1–9 (`9` va a la 9.ª o última si hay >9? Va a la índice 8 si existe; `select_tab_9` va a la última si hay ≥9) |
| `rename_tab`                     | `f2`                 | `cmd+shift+r`      | Edición inline del título de la pestaña activa                                                                                |
| `toggle_sidebar`                 | `ctrl+shift+s`       | `cmd+shift+s`      | Muestra/oculta el menú lateral                                                                                                |
| `open_palette`                   | `ctrl+shift+p`       | `cmd+shift+p`      | Abre la paleta de comandos                                                                                                    |
| `toggle_files`                   | `ctrl+shift+e`       | `cmd+shift+e`      | Reservado para SPEC 12                                                                                                        |
| `open_browser`                   | `ctrl+shift+b`       | `cmd+shift+b`      | Reservado para SPEC 13                                                                                                        |
| `open_in_editor`                 | `ctrl+shift+o`       | `cmd+shift+o`      | Reservado para SPEC 12                                                                                                        |

Además se mantienen las 8 acciones de SPEC 03/04 (`copy`, `paste`, `copy_or_interrupt`, `open_search`, `scroll_page_up`, `scroll_page_down`, `scroll_top`, `scroll_bottom`). `Keymap::combo_label(action, platform) -> Option<String>` devuelve la combinación formateada para la paleta (p. ej. `Ctrl+Shift+T` o `⌘T`).

### Insets, widgets y animaciones (`src/renderer/grid.rs`, `src/ui/`)

```rust
// src/renderer/grid.rs
pub struct ViewportInsets {
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
}

// src/ui/anim.rs — nuevas variantes de AnimKey
AnimKey::SidebarWidth
AnimKey::TabBarOpacity
AnimKey::OverlayFade

// src/ui/sidebar.rs — secciones extensibles (SPEC 12 añadirá Files)
pub enum SidebarSectionId {
    Sessions,
}

// src/ui/palette.rs — elementos unificados en la paleta
pub enum PaletteKind {
    Action(Action),
    Tab(TabId),
    Profile(String),
    Theme(String),
}
```

`WidgetId` añade variantes para `SidebarToggle`, `Tab(TabId)`, `TabClose(TabId)`, `NewTab`, `NewTabMenu`, `ProfileMenuItem(usize)`, `SidebarResizeHandle`, `SidebarSectionHeader(SidebarSectionId)`, `SidebarTab(TabId)`, `SidebarTabClose(TabId)` y `PaletteItem(usize)`.

Convenciones:

- Todos los anchos/alturas de configuración están en píxeles lógicos y se multiplican por `effective_scale = ui_scale * window_scale` en el render.
- El menú lateral solo ocupa espacio cuando `layout.mode != LayoutMode::Tabs`; su ancho animado es `0.0` al estar cerrado y `sidebar_width * effective_scale` al estar abierto.
- Cuando `sidebar_open` cambia durante la animación, el tamaño del PTY se actualiza al estabilizarse el ancho (al terminar la animación o al soltar el arrastre de resize) para evitar ráfagas de `SIGWINCH`/resize en cada frame intermedio.

## Plan de implementación

1. **Configuración de layout (`src/config/mod.rs`, `src/config/schema.rs`, `schemas/config.schema.json`):** añadir `LayoutMode` y `LayoutConfig` (`mode`, `sidebar_width`, `sidebar_open`) con validación tolerante, clamping a `160..=480`, regeneración del JSON Schema y tests unitarios de parseo y recarga.
2. **Ampliación de atajos y detección de conflictos (`src/bindings.rs`):** añadir todas las acciones de pestañas, sidebar, paleta y las reservadas (`toggle_files`, `open_browser`, `open_in_editor`), sus defaults en Windows/Linux/macOS, `combo_label` para UI, y tests unitarios de resolución, overrides por SO, `null` y conflictos.
3. **Eventos etiquetados por `TabId` y spawn asíncrono (`src/event.rs`, `src/session.rs`):** añadir `TabId` a los eventos de sesión y a `EventProxy`, añadir `TermSession::spawn_async` en hilo dedicado (`tab-spawn`) y adaptar `src/app.rs` para compilar y funcionar con la sesión inicial identificada por `TabId(1)`.
4. **Gestor de pestañas multi-sesión (`src/tabs.rs`, `src/app.rs`):** extraer el estado por sesión a `Tab` y `TabManager` (crear, activar, cerrar, siguiente/anterior, ir a 1–9, reordenar, renombrar, actividad en segundo plano). En `App`, enrutar `UserEvent` por `TabId`: ignorar `PtyOutput` de pestañas inactivas para el render de grid, marcar `TabActivity::Running` / `Finished { ok }` en fondo, heredar `cwd` activo al crear pestañas y cerrar la ventana al cerrar la última pestaña.
5. **Caché por `cwd` en `GitWorker` (`src/git.rs`, `src/app.rs`):** añadir caché y deduplicación por `cwd` en `GitWorker` para actualizar la rama de git de cualquier pestaña (activa o en segundo plano) cuando cambie su `cwd` o termine un comando, sin polling y propagando el resultado a todas las pestañas con ese `cwd`.
6. **`ViewportInsets.left` y soporte de área lateral en el renderer (`src/renderer/grid.rs`, `src/renderer/mod.rs`, `src/session.rs`, `src/pointer.rs`, `src/app.rs`):** añadir `left` a `ViewportInsets` y descontarlo en `TermSize::from_pixels`, `Globals.origin[0]`, scrollbar, barra overlay (búsqueda/pegado) y conversión píxel→celda del puntero.
7. **Barra superior unificada con barra de pestañas (`src/ui/topbar.rs`, `src/ui/state.rs`, `src/ui/anim.rs`, `src/app.rs`):** añadir botón de toggle del sidebar, pestañas horizontales con icono, título, indicador de actividad/terminado, botón `×`, clic central, doble clic / `F2` para renombrar inline, drag-and-drop para reordenar, scroll horizontal en desbordamiento y botón dividido `+` / `▾`. Integrar visibilidad condicional según `LayoutMode` y `sidebar_open` con transición suave.
8. **Menú lateral redimensionable y colapsable (`src/ui/sidebar.rs`, `src/ui/mod.rs`, `src/app.rs`):** dibujar el panel izquierdo con secciones extensibles (`SidebarSectionId::Sessions`), lista vertical de sesiones (icono, título, `cwd` abreviado, rama de git, actividad, `×`, clic central, doble clic para renombrar, reordenado vertical, scroll y botón `+`/`▾`) y tirador derecho para redimensionar. Respetar los tres modos (`both`, `tabs`, `sidebar`) y animar apertura/cierre.
9. **Menú desplegable de perfiles (`src/ui/profile_menu.rs`, `src/ui/mod.rs`, `src/app.rs`):** crear el popup de perfiles visibles de SPEC 05 anclado a `▾` / clic derecho en `+` o centrado/anclado con `new_tab_with_profile`, con navegación por teclado y ratón para abrir nuevas pestañas con el perfil elegido.
10. **Paleta de comandos con búsqueda difusa (`src/ui/palette.rs`, `src/ui/mod.rs`, `src/config/theme.rs`, `src/app.rs`):** implementar `fuzzy_score` (con tests unitarios) y el modal de la paleta sobre acciones (con insignia de atajo), pestañas abiertas, perfiles y temas (incluidos + `themes/*.json`, aplicando el tema al instante en memoria).
11. **Verificación de rendimiento y cierre de release `v0.8.0`:** verificar 20 pestañas abiertas sin impacto perceptible en la latencia de la pestaña activa y sin regresiones frente al benchmark de SPEC 02; escribir `docs/shortcuts.md`, actualizar `docs/configuration.md`, `Cargo.toml` (`0.8.0`), `CHANGELOG.md`, `README.md` y `docs/ROADMAP.md`, y pasar `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release`.

## Criterios de aceptación

- [ ] Se pueden abrir 20 pestañas simultáneamente y teclear/hacer scroll en la pestaña activa sin incremento perceptible de latencia; las pestañas en segundo plano siguen procesando salida sin disparar redibujos de la grid.
- [ ] Crear una nueva pestaña (con `+`, menú de perfiles o atajo) no bloquea el hilo de UI y abre el shell en el `cwd` de la pestaña activa (cuando `OSC 7` lo ha reportado y el perfil no fuerza otro `cwd`).
- [ ] La barra de pestañas muestra icono del perfil, título (renombrable con doble clic o atajo), indicador de actividad/comando terminado en segundo plano y botón `×`; permite cerrar con clic central, reordenar arrastrando, hacer scroll horizontal al desbordar y usar el botón dividido `+` / `▾` con el menú de perfiles de SPEC 05.
- [ ] El menú lateral muestra las sesiones en vertical con icono, título, `cwd` abreviado y rama de git, admite secciones extensibles, se redimensiona arrastrando su borde y se colapsa con transición suave (cero CPU/redraws al terminar la animación).
- [ ] Los tres modos de layout en `config.json` (`"both"` por defecto, `"tabs"` y `"sidebar"`) funcionan según lo especificado y se aplican en caliente al guardar `config.json`: en `"both"`, abrir el sidebar oculta las pestañas y cerrarlo las muestra arriba.
- [ ] Todos los atajos por defecto funcionan en Windows, Linux y macOS (incluidos `new_tab`, `new_tab_with_profile`, `close_tab`, `next_tab`, `prev_tab`, `select_tab_1`–`select_tab_9`, `rename_tab`, `toggle_sidebar`, `open_palette`, `open_search` y los reservados `toggle_files`, `open_browser`, `open_in_editor`), todos pueden redefinirse o desactivarse (`null`) desde `config.json`, y los conflictos generan un aviso claro.
- [x] Existen tests unitarios verdes que cubren resolución de atajos por plataforma, overrides, detección de conflictos, `LayoutConfig`, `TabManager` y búsqueda difusa de la paleta.
- [ ] La paleta de comandos (`Ctrl+Shift+P` / `Cmd+Shift+P`) filtra de forma difusa acciones (mostrando su atajo actual), pestañas abiertas, perfiles y temas, y ejecutar cada tipo realiza la acción correspondiente.
- [ ] Cerrar la última pestaña (manualmente o al salir del shell) cierra la ventana limpiamente sin procesos huérfanos.
- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows, Linux y macOS.
- [x] `Cargo.toml` está en `0.8.0`, y `CHANGELOG.md`, `README.md`, `docs/ROADMAP.md`, `docs/configuration.md` y `docs/shortcuts.md` están actualizados.

## Decisiones

- **Sí:** Unificar la barra de pestañas con la barra superior de SPEC 06 en lugar de apilar dos barras. Ahorra espacio vertical y alinea los semáforos de macOS con las pestañas.
- **No:** Dos barras apiladas (barra superior + barra de pestañas debajo). Desperdicia altura de terminal y duplica información en modo `"tabs"`.
- **Sí:** Objeto `layout: { mode, sidebar_width, sidebar_open }` en `config.json` con cambios interactivos solo en memoria. Mantiene coherencia con `font`/`cursor`/`behavior` y respeta que `config.json` no se reescribe desde la UI hasta SPEC 10 (y el estado de sesión va en `session.json` en SPEC 13).
- **Sí:** Aplicar el tema elegido desde la paleta solo en memoria para la sesión actual. Mantiene `config.json` como fuente de verdad sin escrituras inesperadas; el selector persistente llega en SPEC 10.
- **Sí:** Botón dividido `+` / `▾` (clic en `+` abre perfil por defecto; `▾` o clic derecho abre el menú de perfiles). Prioriza velocidad en la acción más frecuente sin perder acceso rápido a todos los perfiles.
- **Sí:** Atajos `Ctrl+1..9` en Windows/Linux (`Cmd+1..9` en macOS) para ir a pestaña 1–9, `F2` (`Cmd+Shift+R` en macOS) para renombrar, `Ctrl+Shift+S` / `Cmd+Shift+S` para el sidebar y `Ctrl+Shift+B` / `Cmd+Shift+B` reservado para el navegador (SPEC 13). Evita colisiones entre specs y problemas de Shift+dígito entre distribuciones de teclado.
- **Sí:** Caché compartida por `cwd` en `GitWorker` para actualizar la rama de git de pestañas en segundo plano sin polling. Con 20 pestañas en el mismo repo ejecuta una sola consulta git.
- **Sí:** Dos estados de indicador en pestañas inactivas (`Running` y `Finished { ok }`) más cierre inmediato del proceso al cerrar pestaña. Da feedback claro para comandos largos o agentes IA en fondo; el cierre seguro con `^C` se difiere a SPEC 13.
- **No:** Redimensionar el PTY en cada frame de la animación de apertura/cierre del menú lateral. Se redimensiona una sola vez al finalizar la transición para evitar tormentas de `SIGWINCH` y reflow innecesario en TUIs.

## Riesgos

| Riesgo                                                                            | Mitigación                                                                                                                                                                                         |
| --------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 20 pestañas produciendo salida simultánea saturan el event loop                   | Coalescencia por `TabId` en el lector PTY (bandera atómica por pestaña); las pestañas inactivas nunca disparan redraws de grid ni bloquean el `FairMutex` de la pestaña activa.                    |
| Redimensionar el sidebar provoca parpadeo o reflow costoso en TUIs                | Durante el arrastre/animación se ajusta el viewport visual y solo se envía `resize` al PTY al terminar la animación o soltar el ratón (o con debounce de ~50 ms en arrastre lento).                |
| Conflictos entre atajos nuevos y atajos existentes o del sistema                  | `Keymap::from_config` detecta conflictos en compilación de tabla, conserva la acción prioritaria y avisa en toast y log; tests unitarios validan que los defaults de los 3 SO tienen 0 conflictos. |
| Spawn lento de un shell (p. ej. WSL o PowerShell con perfil pesado) congela la UI | `TermSession::spawn_async` corre en un hilo propio (`tab-spawn`) y entrega la sesión lista por `UserEvent::TabSpawned`.                                                                            |
| Múltiples pestañas en repos distintos lanzan demasiados subprocesos `git`         | `GitWorker` mantiene un único hilo secuencial con caché por `cwd`, debounce de 150 ms y timeout de 2 s por consulta.                                                                               |

## Qué **no** entra en esta spec

- Splits o paneles divididos dentro de una pestaña (post-1.0).
- Persistencia de pestañas, historial de salida y estado del sidebar al cerrar (SPEC 13).
- Cierre seguro con `^C` y diálogo de confirmación de procesos activos (SPEC 13).
- Explorador de archivos en el menú lateral, visor de código y diff (SPEC 12).
- Vista previa de `localhost` en el navegador y notificaciones de escritorio (SPEC 13).
- Guardado de cambios de tema o layout en `config.json` desde la interfaz (SPEC 10).
- Varias ventanas independientes por proceso.

Cada uno de esos puntos, si entra, irá en su propia spec.
