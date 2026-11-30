# SPEC 03 — Interacción completa de terminal

> **Estado:** Implementado
> **Depende de:** SPEC 02
> **Fecha:** 2026-11-30
> **Objetivo:** Dar a xlr8 todas las interacciones estándar de una terminal moderna (scrollback, selección, portapapeles, ratón, teclado completo con kitty, enlaces, búsqueda, título y bell) para que vim, htop, less y Claude Code funcionen sin limitaciones.

## Por qué existe esta spec

Hoy xlr8 solo envía texto, Enter, Backspace, Tab, Esc, flechas, Home/End y Ctrl+letra.
Sin scrollback, selección ni ratón no es una terminal usable para el día a día.
Las TUIs de IA (Claude Code, Codex CLI) necesitan además el protocolo de teclado kitty o un equivalente: sin él, Shift+Enter no inserta un salto de línea.

En Windows hay un problema extra: `portable-pty` abre ConPTY con `PSEUDOCONSOLE_WIN32_INPUT_MODE` y sin passthrough.
ConPTY pide entonces `CSI ?9001h` (win32-input-mode) y no está garantizado que las secuencias kitty lo atraviesen.
Esta spec empieza por un spike que lo verifica y fija win32-input-mode como camino de teclado en Windows cuando ConPTY lo pide.

Todo lo nuevo respeta la prioridad de xlr8: cero coste en reposo, sin trabajo bloqueante en el event loop y sin regresión de throughput en `--bench`.

## Alcance

**Dentro:**

- **Scrollback** de `SCROLLBACK_LINES = 10_000` líneas (constante; configurable en SPEC 04), con `alacritty_terminal::Config::scrolling_history`.
  - Rueda del ratón: `LineDelta` = 3 líneas por muesca, multiplicadas por la ráfaga: si una muesca llega menos de 50 ms después de la anterior, el multiplicador sube en 1 hasta ×4; si no, vuelve a ×1.
  - `PixelDelta` (touchpad): píxeles acumulados y convertidos a líneas por el alto de celda, sin multiplicador.
  - Shift+PgUp / Shift+PgDn desplazan una página; Shift+Home / Shift+End van al inicio y al final del scrollback.
  - Los atajos de scroll solo actúan fuera de la pantalla alternativa (`ALT_SCREEN`); dentro se codifican y se envían a la app.
  - En la pantalla alternativa sin modo de ratón y con `ALTERNATE_SCROLL`, la rueda envía flechas arriba/abajo (una por línea calculada). Así funciona `less`.
  - Cualquier tecla que se envía al PTY vuelve al fondo (`Scroll::Bottom`).
  - Scrollbar como indicador: quad fino en el borde derecho que aparece al desplazarse y se oculta 1 s después del último desplazamiento, con un único redraw al ocultarse. Sin clic ni arrastre. No se dibuja con `display_offset == 0` y sin desplazamiento reciente.
  - El cursor no se dibuja si queda fuera del viewport al desplazarse.
- **Selección** con `alacritty_terminal::selection::Selection`:
  - Arrastrar con el botón izquierdo: `SelectionType::Simple`.
  - Doble clic: `Semantic` (palabra), con los separadores por defecto de `alacritty_terminal` (`SEMANTIC_ESCAPE_CHARS`).
  - Triple clic: `Lines`.
  - Alt+arrastrar: `Block`.
  - Shift+clic: extiende la selección existente hasta la celda pulsada.
  - Ventana de multiclic: `MULTI_CLICK_MS = 400` ms en la misma celda.
  - Resaltado en `GridInstances`: fondo de selección fijo `#264f78`, primer plano sin cambios.
  - Cambiar la selección daña solo las filas de la selección anterior y la nueva.
  - Cualquier tecla enviada al PTY borra la selección. Así Ctrl+C con una selección vieja no copia por error.
- **Portapapeles** con el crate `arboard` en un hilo propio (`clipboard`), para no bloquear el event loop:
  - Windows/Linux: Ctrl+Shift+C copia y Ctrl+Shift+V pega. Ctrl+C con selección activa copia y borra la selección; sin selección envía `^C`.
  - macOS: Cmd+C copia y Cmd+V pega. Ctrl+C envía siempre `^C`.
  - Clic derecho: con selección, copia y la borra; sin selección, pega.
  - Linux: al soltar el botón tras seleccionar se copia a PRIMARY; clic central pega PRIMARY. En Windows/macOS el clic central no hace nada (salvo reporte de ratón a la app).
  - Pegado: `\r\n` y `\n` se convierten en `\r`. Con `BRACKETED_PASTE`, el texto va entre `ESC[200~` y `ESC[201~` y se eliminan los bytes `ESC` (0x1b) y `^C` (0x03) del contenido, como Alacritty.
  - Sin `BRACKETED_PASTE`, un pegado con más de una línea muestra un aviso en la fila overlay: `Paste N lines? Enter: paste · Esc: cancel`. Constante `PASTE_WARN_MULTILINE = true` (desactivable en SPEC 04).
  - Pegar vuelve al fondo y borra la selección.
  - Un pegado de más de `PASTE_THREAD_BYTES = 64 * 1024` bytes se escribe al PTY desde un hilo de corta vida, para no bloquear el event loop si el PTY está lleno.
  - OSC 52 solo escritura: `Event::ClipboardStore` copia al portapapeles (o a PRIMARY en Linux si la app lo pide). `Event::ClipboardLoad` se ignora con un `log::debug`.
- **Ratón para TUIs** según los modos que rastrea `alacritty_terminal`:
  - Modos de reporte: `MOUSE_REPORT_CLICK` (1000), `MOUSE_DRAG` (1002), `MOUSE_MOTION` (1003).
  - Codificaciones: normal (`ESC [ M` con coordenadas hasta 223; fuera de rango no se reporta), UTF-8 (`UTF8_MOUSE`, 1005, hasta 2015) y SGR (`SGR_MOUSE`, 1006, sin límite).
  - Botones izquierdo, central y derecho; rueda vertical (64/65) y horizontal (66/67); modificadores Shift (+4), Alt (+8), Ctrl (+16); movimiento (+32).
  - El movimiento solo se reporta cuando cambia la celda.
  - La rueda en modo de ratón envía un reporte por línea calculada por la aceleración.
  - Shift fuerza la interacción local: Shift+arrastrar selecciona y Shift+rueda desplaza el scrollback aunque la app tenga el ratón.
- **Teclado completo** (codificador puro, testeable sin `KeyEvent` de plataforma):
  - Modo xterm (por defecto): F1–F12, PgUp/PgDn, Insert/Delete, Home/End y flechas con modificadores (`CSI 1;5A`, `CSI 5;3~`, `CSI 15;2~`…). Parámetro de modificador `1 + Shift(1) + Alt(2) + Ctrl(4)`.
  - Shift+Tab → `CSI Z`. Ctrl+Space → `NUL`. Ctrl+Backspace → `0x08`. Alt+Backspace → `ESC 0x7f`.
  - Ctrl+símbolos: Ctrl+@/Ctrl+2 → `0x00`, Ctrl+[ → `0x1b`, Ctrl+\ → `0x1c`, Ctrl+] → `0x1d`, Ctrl+^/Ctrl+6 → `0x1e`, Ctrl+\_/Ctrl+-/Ctrl+/ → `0x1f`.
  - Alt como Meta en Windows/Linux: Alt+tecla con texto envía `ESC` + texto.
  - En macOS, Option no es Meta: envía el texto compuesto que da el sistema (configurable en SPEC 04).
  - AltGr se mantiene como en SPEC 01: Ctrl+Alt con texto imprimible envía el texto.
  - Keypad: con `APP_KEYPAD` (DECKPAM) las teclas del keypad envían sus formas SS3 (`ESC O p`…`ESC O y`, `ESC O M` para Enter, `k`/`m`/`j`/`o`/`n` para `+ - * / .`); sin él, su texto.
  - Protocolo kitty (CSI u) con los 5 flags cuando la app lo activa (`Config::kitty_keyboard = true`; `alacritty_terminal` gestiona push/pop/query): 1 disambiguate, 2 tipos de evento (repeat/release), 4 teclas alternativas, 8 todas las teclas como escape, 16 texto asociado. Shift+Enter con el flag 1 envía `CSI 13;2u`.
  - win32-input-mode (solo Windows): si ConPTY pide `CSI ?9001h`, cada pulsación y suelta (incluidas las de modificadores) se envía como `CSI Vk;Sc;Uc;Kd;Cs;Rc _`, como Windows Terminal. `CSI ?9001l` lo desactiva.
  - Precedencia: win32-input-mode activo → win32; si no, flags kitty activos → kitty; si no, xterm.
- **Foco:** con `FOCUS_IN_OUT` (1004) se envía `ESC[I` al ganar el foco y `ESC[O` al perderlo. El cursor hueco sin foco ya existe (SPEC 02).
- **Enlaces:**
  - URLs detectadas por regex en la línea lógica bajo el puntero (incluye líneas envueltas) y enlaces OSC 8 (`Cell::hyperlink()`, que tiene prioridad).
  - Solo con Ctrl (Cmd en macOS) pulsado: el enlace bajo el puntero se subraya y el puntero cambia a `CursorIcon::Pointer`.
  - Ctrl+clic (Cmd+clic) lo abre con `open::that_detached` y ese clic no se reporta a la app.
  - Lista blanca de esquemas: `http`, `https`, `mailto`, `file`. Cualquier otro se ignora con un `log::debug`.
  - La detección solo corre en `CursorMoved` con Ctrl/Cmd pulsado y cuando cambia la celda, o al pulsar Ctrl/Cmd con el puntero quieto.
- **Búsqueda en el output** con `RegexSearch` de `alacritty_terminal`:
  - Ctrl+Shift+F (Cmd+F en macOS) abre la barra en la fila overlay: `Find: <consulta>  [Aa] [.*]`.
  - Búsqueda incremental en cada tecla, desde el fondo hacia la salida más antigua, sobre la grid y todo el scrollback.
  - Enter = siguiente coincidencia más antigua; Shift+Enter = más reciente; da la vuelta al llegar a un extremo.
  - Alt+C alterna mayúsculas/minúsculas (por defecto: no distingue). Alt+R alterna regex (por defecto: literal, con la consulta escapada).
  - Esc cierra la barra y borra los resaltados; el viewport se queda donde está.
  - Resaltado de las coincidencias visibles (fondo `#9e6a03`, texto `#ffffff`) y de la actual (fondo `#f0883e`, texto `#0d1117`).
  - Ir a una coincidencia fuera del viewport desplaza lo mínimo para que se vea.
  - Regex inválida: el texto de la barra en `#f85149` y sin resaltados. Sin coincidencias: `No matches` en la barra.
  - Pegar con la barra abierta añade la primera línea del portapapeles a la consulta.
  - Mientras la barra está abierta, el teclado va a la barra y no al PTY.
- **Fila overlay:** una fila de celdas superpuesta a la última fila del viewport, dibujada con las pasadas de fondos y glifos de SPEC 02 en buffers propios (no daña la grid). Fondo `#161b22`, texto `#c9d1d9`. La usan la búsqueda y el aviso de pegado. SPEC 06 la sustituye.
- **Título de ventana** desde OSC 0/2 (`Event::Title`). `Event::ResetTitle` o un título vacío ponen `xlr8`. El título centinela del bench sigue funcionando.
- **Bell visual:** `Event::Bell` dibuja durante `BELL_FLASH_MS = 100` ms un quad blanco con alfa 10 % sobre toda la ventana. Un bell durante el flash lo reinicia. Un único redraw al terminar; sin redraw continuo.
- **Puntero del ratón:** `CursorIcon::Text` sobre la grid; `Pointer` sobre un enlace con Ctrl/Cmd.
- Atajos fijos en código en `src/bindings.rs` (los hace configurables SPEC 04).
- Dependencias nuevas: `arboard` (con la feature `wayland-data-control`), `open` y, solo en Windows, `windows-sys` (la versión ya presente en `Cargo.lock`, feature `Win32_UI_Input_KeyboardAndMouse`) para `MapVirtualKeyW`.

**Fuera de alcance (para specs futuras):**

- Atajos configurables, `config.json`, tamaño de scrollback, separadores de palabra, aviso de pegado y Option como Meta configurables (SPEC 04).
- Pestañas (SPEC 07) y bloques (SPEC 08).
- UI de la barra de búsqueda con el toolkit (SPEC 06).
- Contador total de coincidencias (`3/17`): recorrer todo el scrollback en cada tecla cuesta O(historial).
- Auto-scroll al arrastrar una selección fuera de la ventana (a `docs/ROADMAP.md`).
- Scrollbar arrastrable (a `docs/ROADMAP.md`).
- Lectura del portapapeles por OSC 52.
- Modos de ratón X10 (`?9`) y urxvt (`?1015`): `alacritty_terminal` no los rastrea.
- Copiar al seleccionar en Windows/macOS (SPEC 04).
- Shift+Insert para pegar (a `docs/ROADMAP.md`).
- `request_user_attention` al sonar el bell sin foco (a `docs/ROADMAP.md`).
- IME y accesibilidad.
- Modo vi de `alacritty_terminal`.

## Modelo de datos

Módulos nuevos y cambios (`src/input.rs` pasa a `src/input/mod.rs`):

```rust
// src/input/mod.rs — entrada pura, sin tipos de plataforma
pub struct KeyInput<'a> {
    pub key: &'a Key,                 // winit logical key
    pub text: Option<&'a str>,
    pub physical: Option<KeyCode>,    // para kitty flag 4 (base layout) y win32
    pub location: KeyLocation,        // Standard | Left | Right | Numpad
    pub mods: Mods,
    pub state: KeyState,              // Press | Repeat | Release
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {                     // lados separados para win32-input-mode
    pub lshift: bool, pub rshift: bool,
    pub lctrl: bool, pub rctrl: bool,
    pub lalt: bool, pub ralt: bool,
    pub lsuper: bool, pub rsuper: bool,
    pub caps_lock: bool, pub num_lock: bool,
}

pub enum KeyState { Press, Repeat, Release }

pub struct KeyboardMode {             // derivado de TermMode + estado win32
    pub app_cursor: bool,             // DECCKM
    pub app_keypad: bool,             // DECKPAM
    pub kitty: KittyFlags,
    pub win32_input: bool,            // ?9001 pedido por ConPTY
}

pub fn encode_key(input: &KeyInput, mode: &KeyboardMode) -> Option<Vec<u8>>; // precedencia win32 > kitty > xterm

// src/input/keyboard.rs — xterm/legacy
pub fn encode_xterm(input: &KeyInput, mode: &KeyboardMode) -> Option<Vec<u8>>;
fn modifier_param(mods: Mods) -> u8;  // 1 + shift 1 + alt 2 + ctrl 4

// src/input/kitty.rs
bitflags! { pub struct KittyFlags: u8 {
    const DISAMBIGUATE = 1; const EVENT_TYPES = 2; const ALTERNATE_KEYS = 4;
    const ALL_KEYS_AS_ESC = 8; const ASSOCIATED_TEXT = 16;
} }
impl KittyFlags { pub fn from_mode(mode: TermMode) -> Self; }
pub fn encode_kitty(input: &KeyInput, flags: KittyFlags) -> Option<Vec<u8>>;

// src/input/win32.rs — codificador puro en todos los SO; la tabla VK solo en Windows
pub struct Win32Key { pub vk: u16, pub scan: u16, pub unicode: u32, pub down: bool, pub ctrl_state: u32, pub repeat: u16 }
pub fn encode_win32(key: &Win32Key) -> Vec<u8>;           // CSI Vk;Sc;Uc;Kd;Cs;Rc _
pub fn control_key_state(mods: Mods, enhanced: bool) -> u32; // SHIFT 0x10, LCTRL 0x08, RCTRL 0x04, LALT 0x02, RALT 0x01, NUMLOCK 0x20, CAPSLOCK 0x80, ENHANCED 0x100
#[cfg(windows)]
pub fn win32_key(input: &KeyInput, scancode: u32) -> Option<Win32Key>; // MapVirtualKeyW(MAPVK_VSC_TO_VK_EX)

// src/input/mouse.rs
pub enum MouseButton { Left, Middle, Right, WheelUp, WheelDown, WheelLeft, WheelRight }
pub enum MouseAction { Press, Release, Motion }
pub struct MouseReport { pub button: Option<MouseButton>, pub action: MouseAction, pub col: usize, pub line: usize, pub mods: Mods }
pub fn encode_mouse(report: &MouseReport, mode: TermMode) -> Option<Vec<u8>>; // normal | UTF-8 | SGR

// src/bindings.rs — atajos fijos por plataforma
pub enum Action {
    Copy, Paste, CopyOrInterrupt,     // CopyOrInterrupt = Ctrl+C en Windows/Linux
    OpenSearch,
    ScrollPageUp, ScrollPageDown, ScrollTop, ScrollBottom,
}
pub fn default_binding(key: &Key, mods: Mods) -> Option<Action>;

// src/clipboard.rs — hilo propio dueño de arboard::Clipboard (creado en el primer uso)
pub enum ClipboardKind { Clipboard, Primary } // Primary solo tiene efecto en Linux
pub struct ClipboardWorker { tx: mpsc::Sender<ClipboardRequest> }
enum ClipboardRequest { Store(ClipboardKind, String), Load(ClipboardKind, PasteTarget) }
pub enum PasteTarget { Pty, SearchQuery }
pub fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8>; // normaliza saltos y filtra ESC/^C
pub fn line_count(text: &str) -> usize;

// src/pointer.rs — estado del ratón y multiclic
pub struct PointerState {
    pub position: PhysicalPosition<f64>,
    pub cell: Option<(Point, Side)>,  // celda bajo el puntero (Line con display_offset)
    pub pressed: Option<MouseButton>,
    clicks: ClickTracker,
    last_reported: Option<(usize, usize)>, // última celda reportada en motion
}
pub struct ClickTracker { last: Option<(Instant, Point)>, count: u8 } // 1..=3
impl ClickTracker { pub fn click(&mut self, now: Instant, at: Point) -> u8; }
pub fn pixel_to_cell(pos: PhysicalPosition<f64>, layout: GridLayout, size: TermSize, display_offset: usize) -> (Point, Side);

// src/scroll.rs
pub struct WheelAccel { last: Option<Instant>, mult: u8, pixel_acc: f64 }
impl WheelAccel { pub fn lines(&mut self, delta: MouseScrollDelta, now: Instant, cell_height: f32) -> i32; }
pub struct ScrollbarState { visible_until: Option<Instant> }

// src/search.rs
pub struct SearchState {
    pub query: String,
    pub case_sensitive: bool,         // false por defecto
    pub regex: bool,                  // false por defecto: literal escapado
    compiled: Option<RegexSearch>,
    pub error: bool,                  // regex inválida
    pub current: Option<Match>,       // RangeInclusive<Point>
    pub visible: Vec<Match>,          // coincidencias del viewport
}
fn pattern(query: &str, case_sensitive: bool, regex: bool) -> String; // "(?i)"/"(?-i)" + escape si literal

// src/links.rs
pub struct Link { pub uri: String, pub start: Point, pub end: Point }
pub fn link_at<T>(term: &Term<T>, point: Point) -> Option<Link>; // OSC 8 primero, luego regex
pub fn allowed_scheme(uri: &str) -> bool;                         // http, https, mailto, file
pub fn trim_url(candidate: &str) -> &str;                          // puntuación final, paréntesis sin pareja

// src/renderer/grid.rs — lo que GridInstances resalta además de la celda
pub struct Highlights {
    pub selection: Option<SelectionRange>,
    pub matches: Vec<Match>,
    pub current_match: Option<Match>,
    pub hover_link: Option<(Point, Point)>, // subrayado
}

// src/renderer/overlay.rs — buffers propios, fuera de GridInstances
pub struct Overlay {
    bar: Option<OverlayBar>,          // fila de búsqueda o aviso de pegado
    scrollbar: Option<ScrollbarGeom>, // thumb: y, alto
    bell: bool,                       // quad de flash
    bg: Vec<BgInstance>, glyphs: Vec<GlyphInstance>, deco: Vec<DecoInstance>,
}
pub struct OverlayBar { pub text: String, pub style: BarStyle } // Normal | Error
pub fn scrollbar_geom(display_offset: usize, history: usize, rows: usize, height_px: f32) -> ScrollbarGeom;

// src/app.rs — estado nuevo
enum Prompt { None, Search(SearchState), PasteConfirm(String) }

// src/event.rs — deja de ser Copy
enum UserEvent {
    PtyOutput, PtyExited, BenchDone,
    Title(String), ResetTitle, Bell,
    ClipboardStore(ClipboardKind, String), // OSC 52
    Paste(PasteTarget, String),            // resultado del hilo clipboard
}

// src/session.rs
pub const SCROLLBACK_LINES: usize = 10_000;
TermSession { /* … */ win32_input: Arc<AtomicBool> } // lo escribe el hilo lector
```

Constantes (`src/bindings.rs`, `src/scroll.rs`, `src/pointer.rs`, `src/clipboard.rs`, `src/renderer/palette.rs`):

- `SCROLLBACK_LINES = 10_000`, `WHEEL_LINES = 3`, `WHEEL_BURST_MS = 50`, `WHEEL_MAX_MULT = 4`.
- `SCROLLBAR_HIDE_MS = 1000`, `SCROLLBAR_WIDTH = 3.0` px lógicos, color `#8b949e` con alfa 50 %, alto mínimo del thumb `2 * cell.height`.
- `MULTI_CLICK_MS = 400`, `BELL_FLASH_MS = 100`.
- `PASTE_WARN_MULTILINE = true`, `PASTE_THREAD_BYTES = 64 * 1024`.
- `SELECTION_BG = #264f78`, `MATCH_BG = #9e6a03`, `MATCH_FG = #ffffff`, `CURRENT_MATCH_BG = #f0883e`, `CURRENT_MATCH_FG = #0d1117`, `BAR_BG = #161b22`, `BAR_FG = #c9d1d9`, `BAR_ERROR_FG = #f85149`.

Convenciones:

- Coordenadas de celda: `Point { line: Line, column: Column }` de `alacritty_terminal`, con `line` negativo en el scrollback. La fila del viewport es `line + display_offset`.
- Conversión píxel → celda: `(pos - padding) / cell`, recortado a la grid; `Side::Left` si el puntero está en la mitad izquierda de la celda.
- Coordenadas de reporte de ratón: base 1, columna y fila del viewport.
- La detección de `?9001h`/`?9001l` (solo `cfg(windows)`) busca la secuencia en cada bloque leído antes de `processor.advance`, guardando los últimos 7 bytes para secuencias partidas entre bloques. En otros SO no hay coste.
- Los resaltados (`Highlights`) los calcula `App` antes de `update_grid`; `GridInstances` guarda los anteriores y daña las filas cuya intersección cambió.
- La fila overlay se dibuja sobre la última fila del viewport; la grid no cambia de tamaño.
- Texto de la UI en inglés (como el resto del código y el README).

## Plan de implementación

1. **Spike de ConPTY (Windows).** Detectar `CSI ?9001h`/`?9001l` en `read_loop` (`cfg(windows)`), guardarlo en `TermSession.win32_input` y registrarlo con `log::info`. Activar `Config::kitty_keyboard = true` y registrar con `log::debug` los cambios de flags kitty en `TermMode`. Probar a mano con Claude Code y anotar en esta spec: si ConPTY pide `?9001h` y si el push kitty de la app llega a `Term`.
2. Mover `src/input.rs` a `src/input/mod.rs` + `src/input/keyboard.rs`. Introducir `KeyInput`, `Mods`, `KeyState`, `KeyboardMode` y `encode_key` (de momento solo xterm). Los tests actuales pasan sin cambios de comportamiento.
3. xterm con modificadores: flechas, Home/End, Insert/Delete, PgUp/PgDn y F1–F12. Tests por tecla × modificador (`Ctrl+Up` → `CSI 1;5A`, `Shift+F5` → `CSI 15;2~`, `F1` → `SS3 P`, `Alt+PgUp` → `CSI 5;3~`).
4. Shift+Tab, Ctrl+Space, Ctrl+Backspace, Alt+Backspace, Ctrl+símbolos, Alt como Meta, regla de AltGr y regla de Option en macOS (`cfg(target_os = "macos")`). Tests, incluido el de AltGr existente.
5. Keypad con `APP_KEYPAD`. Tests de las formas SS3 y del texto sin el modo.
6. `src/input/kitty.rs` con los flags 1 y 8: teclas de texto, Enter/Tab/Backspace/Esc, teclas funcionales con la tabla de la especificación de kitty. Precedencia kitty > xterm en `encode_key`. Tests: `Shift+Enter` → `CSI 13;2u`, `Esc` → `CSI 27u`, `Ctrl+a` → `CSI 97;5u`, texto plano sin flag 8 → texto.
7. Flags 2, 4 y 16: `key_to_bytes` deja de descartar repeat/release y los pasa a `encode_key` (xterm los sigue ignorando). Tests de `:2`/`:3`, tecla alternativa con Shift y texto asociado.
8. `src/input/win32.rs`: `encode_win32` y `control_key_state` puros con tests; `win32_key` con `PhysicalKeyExtScancode::to_scancode` y `MapVirtualKeyW` en Windows. Precedencia win32 > kitty > xterm. Modificadores sueltos también se envían en win32. Prueba manual: Ctrl+Backspace borra una palabra en PSReadLine.
9. `src/bindings.rs` con `Action` y `default_binding` por plataforma. `App` consulta los atajos antes de codificar. Tests de la tabla por plataforma.
10. Scrollback: `SCROLLBACK_LINES` en `Config`, acciones de scroll (solo fuera de `ALT_SCREEN`), volver al fondo al enviar una tecla y cursor oculto fuera del viewport. Prueba manual: `1..20000 | % { $_ }` y Shift+PgUp.
11. `src/scroll.rs` con `WheelAccel` (`LineDelta`, ráfaga, `PixelDelta`) y rueda en la pantalla alternativa con `ALTERNATE_SCROLL` → flechas. Tests de la aceleración con instantes simulados.
12. `src/renderer/overlay.rs` con la scrollbar (deco con alfa, buffer propio) y `ScrollbarState` con ocultado a 1 s por `about_to_wait`. Test de `scrollbar_geom`.
13. Eventos de foco 1004 en `WindowEvent::Focused`.
14. `EventProxy` reenvía `Title`, `ResetTitle`, `Bell` y `ClipboardStore`; `UserEvent` deja de ser `Copy`. Título de ventana desde OSC 0/2 con `xlr8` por defecto. El centinela del bench se mantiene. Test de la regla de título vacío.
15. Bell visual en `Overlay` con fin de flash por `redraw_at`. Prueba manual: `printf '\a'` hace un flash y el log `debug` no registra frames después.
16. `src/pointer.rs`: `pixel_to_cell`, `ClickTracker` y `PointerState`. Tests de conversión con padding y display offset, y de doble/triple clic dentro y fuera de `MULTI_CLICK_MS`.
17. Selección simple por arrastre y `Highlights.selection` en `GridInstances` con daño de las filas afectadas. Test: cambiar la selección de la fila 3 a la 5 reconstruye exactamente las filas 3 y 5.
18. Doble clic (semantic), triple clic (lines), Alt+arrastrar (block), Shift+clic (extender) y borrar la selección al enviar una tecla.
19. `src/clipboard.rs`: `ClipboardWorker` con hilo propio y `arboard`; copiar con Ctrl+Shift+C / Cmd+C / Ctrl+C con selección / clic derecho con selección. Si `arboard` falla, `log::warn` y la app sigue.
20. Pegar con Ctrl+Shift+V / Cmd+V / clic derecho sin selección: `UserEvent::Paste`, `paste_bytes`, bracketed paste, volver al fondo, hilo para pegados grandes. Tests de `paste_bytes` (saltos, bracketed, filtrado de `ESC` y `^C`).
21. Fila overlay con texto en `Overlay` (pasadas de fondos y glifos con buffers propios) y aviso de pegado multilínea (`Prompt::PasteConfirm`). Test de `line_count`. Prueba manual: pegar 3 líneas en `cmd.exe` muestra el aviso.
22. Linux: PRIMARY al terminar una selección y clic central para pegar (`cfg(target_os = "linux")`).
23. OSC 52 de solo escritura vía `UserEvent::ClipboardStore`; `ClipboardLoad` ignorado con `log::debug`.
24. `src/input/mouse.rs`: `encode_mouse` normal, UTF-8 y SGR. Tests: clic izquierdo en (1,1) SGR → `CSI <0;1;1M`, suelta → `m`, rueda arriba → `64`, Ctrl+clic → `16`, normal fuera de 223 → `None`, UTF-8 en la columna 300.
25. Cablear el ratón a la app según `MOUSE_REPORT_CLICK`/`MOUSE_DRAG`/`MOUSE_MOTION`, motion solo al cambiar de celda, rueda con reportes por línea y Shift como selección local. Prueba manual: clic y rueda en `htop` (WSL) y en `vim` con `:set mouse=a`.
26. `src/links.rs`: regex de URL, `trim_url`, `allowed_scheme`, OSC 8 primero. Tests de detección y recorte (`https://a.b/c).` → `https://a.b/c`, `(https://a.b/(x))` conserva el paréntesis balanceado, `javascript:` rechazado).
27. Hover de enlaces con Ctrl/Cmd: `Highlights.hover_link` (subrayado), `CursorIcon::Pointer` y Ctrl+clic con `open::that_detached`.
28. `src/search.rs`: `SearchState`, `pattern` (escape literal, `(?i)`/`(?-i)`), siguiente/anterior con vuelta y coincidencias visibles. Tests de `pattern` y de búsqueda sobre un `Term` con contenido conocido. Test `#[ignore] search_perf`: `Term` con 10 000 líneas de scrollback, la primera coincidencia al principio del historial tarda < 50 ms en release.
29. Barra de búsqueda en la fila overlay (`Prompt::Search`): teclado, Alt+C, Alt+R, Enter/Shift+Enter, Esc, pegar en la consulta, estados de error y sin coincidencias, resaltados `Highlights.matches`/`current_match` y desplazamiento a la coincidencia.
30. Medir: `cargo test --release -- --ignored search_perf` y `xlr8 --bench` en release; añadir los resultados a `docs/PERFORMANCE.md` junto a los de v0.3.0.
31. Cierre de release: `Cargo.toml` a `0.4.0`, `CHANGELOG.md` sección `## [0.4.0]` con enlaces, `README.md` (atajos y funciones nuevas), `docs/ROADMAP.md` (03 → Implementado; ideas fuera de alcance) y estado `Implementado` en esta spec con las desviaciones aprobadas (incluido el resultado del spike).

## Criterios de aceptación

Verificación manual en Windows con PowerShell 7 (y WSL para `htop`/`btm` si `htop` no existe en Windows). Linux y macOS se verifican por CI (compilación, clippy y tests).

Calidad y rendimiento:

- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan.
- [ ] El CI pasa en `windows-latest`, `ubuntu-latest` y `macos-latest`.
- [x] `cargo test --release -- --ignored search_perf` pasa: la búsqueda en 10 000 líneas de scrollback tarda < 50 ms, registrado en `docs/PERFORMANCE.md`.
- [x] `xlr8 --bench` en release da un `mb_per_s` ≥ 95 % y un `frame_p99_ms` ≤ 105 % de los de v0.3.0 en `docs/PERFORMANCE.md`.
- [ ] Con el prompt quieto 30 s tras desplazar el scrollback, seleccionar y hacer sonar el bell, Process Explorer muestra 0,00 % de CPU y el log `debug` no registra frames.

Teclado:

- [x] Existen tests unitarios del encoder xterm (modificadores en flechas, teclas de edición, F1–F12, keypad), del encoder kitty (flags 1, 2, 4, 8, 16) y del encoder win32, y pasan.
- [ ] En Claude Code, Shift+Enter inserta un salto de línea sin enviar el mensaje.
- [ ] En Claude Code y en Codex CLI (si está instalado), Esc, Ctrl+C, flechas y Tab funcionan como en Windows Terminal.
- [ ] En `vim`, F1–F12, PgUp/PgDn, Insert/Delete y Ctrl+flechas llegan (`:map` de prueba o modo insert con Ctrl+V).
- [ ] En PSReadLine, Ctrl+Backspace borra una palabra, Ctrl+flechas mueven por palabras y Shift+Tab completa hacia atrás.
- [ ] Con distribución española, AltGr+2 escribe `@` y AltGr+E escribe `€`, sin enviar `ESC`.
- [ ] Alt+B en `bash` (WSL) mueve una palabra atrás (Alt como Meta).
- [x] El spike del paso 1 está documentado en la sección de desviaciones con su resultado.

Scrollback y ratón:

- [ ] Tras `1..20000 | % { $_ }`, la rueda, Shift+PgUp/PgDn y Shift+Home/End recorren el scrollback y se pueden ver líneas de hasta 10 000 por encima del fondo.
- [ ] Muescas rápidas seguidas desplazan más líneas por muesca que muescas lentas.
- [ ] La scrollbar aparece al desplazarse y desaparece 1 s después.
- [ ] Teclar con el scrollback desplazado vuelve al fondo.
- [ ] En `less` (WSL o Git Bash), la rueda desplaza el documento.
- [ ] En `htop`/`btm` y en `vim` con `mouse=a`, clic y rueda actúan en la app; Shift+arrastrar selecciona texto localmente.
- [x] Existen tests unitarios del encoder de ratón SGR (y normal/UTF-8) y pasan.

Selección y portapapeles:

- [ ] Arrastrar, doble clic, triple clic, Alt+arrastrar y Shift+clic seleccionan carácter, palabra, línea, bloque y extensión, con el resaltado visible.
- [ ] Ctrl+Shift+C copia la selección y Ctrl+Shift+V la pega; Ctrl+C con selección copia y sin selección interrumpe `ping -t localhost`.
- [ ] Clic derecho copia con selección y pega sin ella.
- [ ] Pegar 3 líneas en `cmd.exe` muestra el aviso; Enter pega y Esc cancela. En PSReadLine (bracketed paste) no hay aviso y las 3 líneas no se ejecutan hasta pulsar Enter.
- [ ] Copiar y pegar compila en los 3 SO (CI); en Linux, PRIMARY y clic central están cableados con `cfg`.
- [ ] `printf '\e]52;c;aG9sYQ==\a'` (WSL) pone `hola` en el portapapeles; una petición de lectura OSC 52 no devuelve nada.

Enlaces, búsqueda, título, foco y bell:

- [ ] `echo https://example.com/a_(b)` y un enlace OSC 8 (`printf '\e]8;;https://example.com\e\\link\e]8;;\e\\'`) se subrayan con Ctrl al pasar el ratón y se abren en el navegador con Ctrl+clic.
- [ ] Un enlace OSC 8 con esquema `ms-settings:` no se abre.
- [ ] Ctrl+Shift+F abre la barra; teclear resalta coincidencias, Enter/Shift+Enter navegan con vuelta, Alt+C y Alt+R alternan mayúsculas y regex, una regex inválida se muestra en rojo y Esc cierra.
- [ ] La búsqueda encuentra una cadena impresa 10 000 líneas por encima del fondo y desplaza el viewport hasta ella.
- [ ] `$Host.UI.RawUI.WindowTitle = 'hola'` y `printf '\e]2;hola\a'` cambian el título de la ventana; un título vacío vuelve a `xlr8`.
- [ ] Con `printf '\e[?1004h'` (WSL), cambiar el foco envía `ESC[I`/`ESC[O` (visible con `cat -v`); sin foco el cursor es un bloque hueco.
- [ ] `printf '\a'` produce un flash breve y no deja redraw continuo.

Release:

- [x] `Cargo.toml` en `0.4.0`; `CHANGELOG.md`, `README.md` y `docs/ROADMAP.md` actualizados.

## Decisiones

- **Sí:** una sola spec con pasos finos. `SPEC_PLAN.md` fija 03 = v0.4.0; dividir rompe la numeración sin reducir el trabajo.
- **Sí:** spike de ConPTY como primer paso. Es la incógnita que más puede cambiar el diseño del teclado en Windows.
- **Sí:** win32-input-mode cuando ConPTY lo pide, con precedencia sobre kitty. Es como Windows Terminal entrega todos los modificadores a las apps de consola nativas.
- **No:** empaquetar `conpty.dll` + `OpenConsole.exe`. Dos binarios más en la distribución y no garantiza passthrough, porque `portable-pty` no pasa el flag.
- **No:** solo kitty aceptando el riesgo en Windows. Shift+Enter en Claude Code es un criterio del plan.
- **Sí:** los 5 flags kitty. `alacritty_terminal` ya gestiona push/pop/query; crossterm (Codex) pide 1|2|4|8.
- **No:** solo flags 1 y 8. Las apps que piden 2/4/16 recibirían un subconjunto silencioso.
- **Sí:** detectar `?9001h` escaneando los bytes antes de `vte`, solo en Windows. `alacritty_terminal` no rastrea ese modo; ConPTY lo pide una vez al arrancar.
- **Sí:** codificadores puros (`KeyInput`, `MouseReport`) separados de winit. Se prueban sin construir eventos de plataforma.
- **Sí:** fila overlay con las pasadas de celdas de SPEC 02. Sin dependencias nuevas; SPEC 06 la sustituye por el toolkit.
- **No:** diálogo nativo (`rfd`) para el aviso de pegado. Dependencia extra y bloquea el event loop mientras está abierto.
- **No:** posponer la búsqueda a SPEC 06. Es parte del criterio de esta spec en el plan.
- **Sí:** aceleración de la rueda por ráfaga (×1 a ×4 con muescas < 50 ms). Cumple "con aceleración" con una regla simple y testeable.
- **No:** curva continua de aceleración. Más parámetros sin ganancia clara antes de tener config.
- **Sí:** scrollbar solo indicador, ocultada con un único redraw. Sin fade animado: una animación costaría frames.
- **No:** scrollbar arrastrable. Hit-testing antes de tener toolkit de UI; va a `docs/ROADMAP.md`.
- **Sí:** portapapeles en un hilo propio. En X11 `get_text` puede esperar al dueño de la selección y no se bloquea el event loop.
- **Sí:** `arboard` con `wayland-data-control`. Funciona en Windows, macOS, X11 y Wayland.
- **Sí:** OSC 52 solo escritura. Leer el portapapeles desde una app remota permitiría robar su contenido.
- **Sí:** PRIMARY y clic central solo en Linux. Es la convención de X11/Wayland; en Windows/macOS no existe.
- **Sí:** Ctrl+C copia con selección solo en Windows/Linux. En macOS copiar es Cmd+C y Ctrl+C debe ser siempre `^C`.
- **Sí:** clic derecho con selección copia y la borra. Comportamiento de Windows Terminal; sin selección pega, como pide el plan.
- **Sí:** cualquier tecla enviada al PTY borra la selección. Evita que Ctrl+C copie una selección olvidada en vez de interrumpir.
- **Sí:** en bracketed paste se filtran `ESC` y `^C`. Impide que un texto pegado cierre el modo con `ESC[201~` y ejecute comandos.
- **Sí:** pegados > 64 KiB desde un hilo. Escribir megas a un PTY lleno bloquearía el event loop.
- **Sí:** Option no es Meta en macOS. En distribuciones como la española Option compone caracteres (`@`, `#`); configurable en SPEC 04.
- **Sí:** modos de ratón 1000/1002/1003 con codificación normal, UTF-8 (1005) y SGR (1006). Es lo que rastrea `alacritty_terminal`.
- **No:** X10 (`?9`) y urxvt (`?1015`). Habría que interceptar modos antes de `vte` y ninguna TUI actual los necesita.
- **Sí:** crate `open` para abrir enlaces. Usa ShellExecuteW / `open` / `xdg-open` sin escapado a mano y no bloquea.
- **No:** `cmd /c start`. Problemas de escapado con `&` y `%`.
- **Sí:** lista blanca `http`, `https`, `mailto`, `file`. Una salida maliciosa no puede lanzar esquemas como `ms-msdt:`.
- **Sí:** detectar URLs solo con Ctrl/Cmd pulsado y en la línea bajo el puntero. Cero coste de regex en el uso normal.
- **Sí:** búsqueda incremental sin contador total. El contador recorrería todo el historial en cada tecla.
- **Sí:** búsqueda sin distinguir mayúsculas y literal por defecto, con `(?i)`/`(?-i)` explícitos. El comportamiento no depende de la "smart case" de `RegexSearch`.
- **Sí:** medir la búsqueda con un test `#[ignore]` en release. Reproducible y sin código extra en la app.
- **No:** modo `--bench-search`. Más código para medir lo mismo.
- **Sí:** criterio de no regresión del bench (≥ 95 % throughput, ≤ 105 % p99). La velocidad es la prioridad del proyecto.
- **Sí:** atajos fijos en `src/bindings.rs` con un enum `Action`. SPEC 04 solo tiene que mapear `config.json` a ese enum.
- **Sí:** texto de la UI en inglés. Consistente con el código y el README.
- **Sí:** verificación manual solo en Windows. Linux y macOS se cubren por CI; el riesgo queda abajo.

## Desviaciones aprobadas

- **`KittyFlags` sin el crate `bitflags`** (paso 6): newtype `u8` con las mismas constantes, `contains`, `is_empty` y `|`. Cinco constantes no justifican una dependencia directa nueva.
- **Keypad con solo el flag kitty 1** (paso 6): las teclas del keypad que escriben texto siguen enviando texto; los códigos `KP_*` solo se usan con el flag 8. Así una app que pide solo el flag 1 y no entiende `KP_*` no pierde los números del keypad.
- **Shift+Enter con el flag 1** (paso 6): `CSI 13;2u`, como dice esta spec, aunque la especificación de kitty indica que con solo el flag 1 Shift no cuenta como modificador para Enter/Tab/Backspace.
- **`KeyInput.key_without_mods`** (paso 7): campo nuevo con la tecla lógica sin modificadores (`KeyEventExtModifierSupplement::key_without_modifiers` de winit, disponible en Windows, macOS, X11 y Wayland). Da el código kitty correcto para teclas que no son letras (Ctrl+Shift+2 → código `2`, alternativa `@`).
- **Caps Lock y Num Lock** (paso 2): winit 0.30 no informa de su estado, así que `Mods.caps_lock`/`num_lock` quedan en `false` en xterm y kitty. En win32-input-mode (paso 8) se leen con `GetKeyState` (también Scroll Lock) para rellenar `dwControlKeyState`.
- **Teclas que borran la selección y vuelven al fondo** (paso 18): solo las pulsaciones que no son modificadores sueltos. En win32-input-mode y con el flag kitty 8 Shift y Ctrl también se envían al PTY; sin esta regla Ctrl+Shift+C borraría la selección antes de copiarla y Shift+clic no podría extenderla.
- **Atajos y sueltas** (paso 9): la suelta de una tecla de atajo se descarta con ella (salvo Ctrl+C sin selección), para no enviar sueltas kitty huérfanas.
- **`scrollbar_geom`** (paso 12): recibe un quinto parámetro con el alto mínimo del thumb (`2 * cell.height`).
- **Fin del flash del bell y de la scrollbar** (pasos 12 y 15): cada uno tiene su propio plazo (`Timed`, con `ScrollbarState` como alias) en `about_to_wait`, no `redraw_at`: `RedrawRequested` limpia `redraw_at` y un frame aplazado anterior haría perder el redraw final. Sigue siendo un único redraw al terminar.
- **Test de selección del paso 17**: cambiar la selección de la fila 3 a la 5 reconstruye las filas 3 y 5 más la del cursor, que `alacritty_terminal` siempre marca como dañada.
- **Pegados grandes** (paso 20): el hilo escribe en bloques de 4 KiB tomando el lock del writer por bloque, para que una tecla pulsada durante el pegado no bloquee el event loop; esa tecla puede intercalarse entre bloques.
- **`arboard` sin features por defecto** (paso 19): solo `wayland-data-control`; la feature `image-data` traía decodificadores de imagen que no se usan.
- **Fila overlay** (paso 21): sus glifos van en un buffer del tamaño de la grid, en el hueco de su celda, porque el shader de glifos deduce la celda del índice de instancia; con la barra abierta y el cursor de bloque en la última fila, el recoloreado del cursor se desactiva.
- **`PointerState.press_reported`** (paso 25): campo nuevo que recuerda si la pulsación se reportó a la app, para que su arrastre y su suelta vayan al mismo destino aunque Shift cambie entretanto.
- **Rueda horizontal** (paso 25): un reporte 66/67 por muesca, sin aceleración.
- **Regex de URLs** (paso 26): la misma lista de esquemas que Alacritty; los no permitidos se detectan y se rechazan al abrir.
- **Barra de búsqueda** (paso 29): `[Aa]` y `[.*]` entre corchetes indican la opción activa; sin corchetes, inactiva. `SearchState` va en un `Box` dentro de `Prompt` (contiene los DFA compilados). Alt+C / Alt+R se reconocen por la tecla sin modificadores, para que funcionen con Option en macOS.
- **Rendimiento** (paso 30): el bench salió más rápido que en v0.3.0 (0,74 frente a 0,385 MB/s de media). SPEC 03 no acelera la salida, así que se registra como variación entre sesiones y solo se afirma la no regresión.

### Resultado del spike de ConPTY (paso 1, 2026-11-30)

Prueba en Windows 11 (build 26300), PowerShell 7, `portable-pty` 0.9 y Claude Code dentro de xlr8, con `RUST_LOG=warn,xlr8=debug`:

- ConPTY pide `CSI ?9001h` al arrancar la sesión (`ConPTY win32-input-mode enabled (?9001h)`) y envía `CSI ?9001l` al cerrarse.
- Al abrir y cerrar Claude Code no hubo ningún cambio de flags kitty en `TermMode`: el push kitty de la app no atraviesa ConPTY (o la app no lo pide en Windows).
- Conclusión: en Windows el camino de teclado es win32-input-mode, como prevé el diseño (precedencia win32 > kitty > xterm). El encoder kitty sigue siendo necesario en Linux/macOS. No hace falta ninguna desviación; Shift+Enter en Claude Code se verifica tras el paso 8.

## Riesgos

| Riesgo                                                                                                                        | Mitigación                                                                                                                                                                                      |
| ----------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| En Windows, ni win32-input-mode ni kitty hacen llegar Shift+Enter a Claude Code a través del ConPTY de la bandeja del sistema | El spike del paso 1 lo detecta antes de escribir los encoders. Alternativas a decidir como desviación: `conpty.dll` sideload o un parche a `portable-pty` con `PSEUDOCONSOLE_PASSTHROUGH_MODE`. |
| La secuencia `?9001h` llega partida entre dos lecturas del PTY                                                                | Se guardan los últimos 7 bytes de cada bloque y se busca en la unión.                                                                                                                           |
| Escanear cada bloque buscando `?9001h` baja el throughput                                                                     | Solo en Windows y con búsqueda de bytes (`ESC`) sin asignaciones; el criterio de no regresión del bench lo vigila.                                                                              |
| `arboard` falla en Linux sin servidor gráfico o sin data-control en Wayland                                                   | El hilo registra `warn` y la app sigue; copiar/pegar no hace nada.                                                                                                                              |
| `arboard` en X11 pierde el contenido al cerrar xlr8                                                                           | Comportamiento conocido de X11 sin clipboard manager; se documenta en el README.                                                                                                                |
| Linux y macOS sin prueba manual de ratón, portapapeles y Option                                                               | CI compila y pasa tests en los tres SO. Fallos reportados se arreglan como patch `0.4.x`.                                                                                                       |
| La fila overlay tapa la última fila (p. ej. el prompt) mientras la búsqueda está abierta                                      | Aceptable hasta SPEC 06; Esc la cierra al instante.                                                                                                                                             |
| Una selección grande o muchos resaltados dañan muchas filas                                                                   | El daño se limita a las filas cuya intersección cambia; como mucho, un rebuild completo por frame, que SPEC 02 ya presupuesta.                                                                  |
| La regex de URL genera falsos positivos o recorta mal                                                                         | Tests de `trim_url`; OSC 8 tiene prioridad; la lista blanca limita el daño.                                                                                                                     |
| La búsqueda de 10 000 líneas supera 50 ms con regex complejas                                                                 | El criterio usa una consulta literal; regex costosas quedan fuera del criterio y se documentan.                                                                                                 |

## Qué **no** está en esta spec

- Atajos, scrollback, separadores, aviso de pegado y Option configurables (SPEC 04).
- Pestañas (SPEC 07), bloques (SPEC 08) y UI de búsqueda con el toolkit (SPEC 06).
- Contador total de coincidencias, auto-scroll al seleccionar y scrollbar arrastrable.
- Lectura OSC 52, modos de ratón X10 y urxvt, Shift+Insert, atención de ventana al sonar el bell.
- IME, accesibilidad y modo vi.

Cada uno, si llega, va en su propia spec (ver `docs/ROADMAP.md`).
