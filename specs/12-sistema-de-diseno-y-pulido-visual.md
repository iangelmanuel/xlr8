# SPEC 12 — Sistema de diseño y pulido visual

> **Estado:** Implementado
> **Depende de:** SPEC 06, SPEC 07, SPEC 08, SPEC 09, SPEC 10, SPEC 11
> **Fecha:** 2026-12-02
> **Objetivo:** Dar a xlr8 un lenguaje visual propio y coherente (tokens de espaciado, radios, elevación, tipografía y movimiento) y aplicarlo a todas las superficies, con decoraciones de ventana propias, sin salirse del presupuesto de rendimiento de SPEC 02.

## Por qué existe esta spec

La funcionalidad base ya está: barra superior, pestañas, menú lateral, bloques, editor, paleta, popups, toasts, barra de estado, estadísticas y ajustes.
Se ve plana y poco cuidada: jerarquía visual débil, espaciados irregulares, poco contraste entre superficies, sin profundidad ni movimiento.
Hoy cada superficie tiene sus propias medidas sueltas (`TOPBAR_HEIGHT_LOGICAL = 34.0`, `ROW_HEIGHT_LOGICAL = 24.0` en `completion_popup.rs`, `26.0` en `history_search.rs`, `34.0` en `palette.rs`…) y sus propios colores mezclados a mano.

SPEC 11 ya dejó la base de render: rects y texto alineados a píxel físico y cobertura del texto corregida.
Esta spec define el sistema de diseño, lo aplica a todas las superficies existentes y deja los componentes que heredan SPEC 13 (archivos, visor, diff) y SPEC 14.

Se decidió mantenerla como una sola spec: las decoraciones de ventana y el rediseño de pestañas van juntos (las pestañas pasan a la barra de título).

Prioridad de xlr8: ninguna animación corre en reposo, el frame time p99 sigue < 8 ms con la grid llena y el throughput de `cat` no cambia.

## Alcance

**Dentro:**

- **Auditoría inicial (paso 1 del plan):**
  - Capturas de cada superficie en `xlr8 Dark` y `xlr8 Light` a escala 1.0 y 1.5, en `docs/images/spec-12/before/`: barra superior, pestañas, menú lateral, bloques, editor, paleta, popup de `Tab`, `Ctrl+R`, estadísticas, toasts, barra de estado, ajustes (Appearance, Themes, Keybindings, config.json).
  - La lista de problemas concretos por superficie (jerarquía, alineación, contraste, densidad, estados) se añade a esta spec en la sección «Auditoría».
  - Al cierre, las mismas capturas en `docs/images/spec-12/after/`.
- **Sistema de diseño en código (`src/ui/design.rs`) y documentado en `docs/design.md`:**
  - Espaciado base 4 px: `SPACE = [0, 2, 4, 8, 12, 16, 24, 32]` en píxeles lógicos.
  - Radios: `RADIUS_SM = 4`, `RADIUS_MD = 6`, `RADIUS_LG = 10`, `RADIUS_PILL` (mitad de la altura).
  - Bordes: `BORDER_HAIRLINE = 1` y `FOCUS_RING = 2` px lógicos.
  - Opacidades de estado (sobre la superficie, mezclando `foreground`): `HOVER = 0.06`, `PRESSED = 0.10`, `SELECTED = 0.14`; texto deshabilitado al `0.38`.
  - Tres niveles de elevación sobre el fondo de la grid (nivel 0):
    - Nivel 1 (`surface`): barra superior, menú lateral, barra de estado, bloque seleccionado. Sin sombra; borde hairline solo como separador.
    - Nivel 2 (`surface_elevated`): editor de entrada, popups, menús, tooltips, toasts. Borde hairline + sombra corta.
    - Nivel 3 (`surface_overlay`): paleta, estadísticas, bienvenida, diálogos de ajustes. Borde hairline + sombra larga + `scrim` detrás.
  - Escala tipográfica con la fuente sans del sistema (`UiFont::Sans`), alturas de línea múltiplo de 4:

    | Token     | Tamaño | Peso     | Línea | Uso                                       |
    | --------- | ------ | -------- | ----- | ----------------------------------------- |
    | `TITLE`   | 15     | Semibold | 20    | títulos de paneles y modales              |
    | `BODY`    | 13     | Regular  | 20    | filas, opciones, contenido                |
    | `LABEL`   | 12     | Medium   | 16    | pestañas, botones, cabeceras de bloque    |
    | `CAPTION` | 11     | Regular  | 16    | metadatos, atajos, barra de estado        |
    | `MONO`    | 13     | Regular  | 20    | comandos, rutas, valores (`UiFont::Mono`) |

    Si la fuente del sistema no tiene el peso, se usa el más cercano de `fontdb` (sin fuente embebida).

  - Iconos Lucide con tres tamaños ópticos: `ICON_SM = 12` (chips, caption), `ICON_MD = 16` (botones, filas), `ICON_LG = 32` (estados vacíos, bienvenida).
  - Movimiento en un solo módulo (`src/ui/anim.rs`): duraciones `FAST = 90 ms` (hover, press), `BASE = 160 ms` (aparición de popups y modales), `SLOW = 240 ms` (paneles, menú lateral); salida = 0.75 × entrada. Curvas: `ease_out_cubic` (entrada), `ease_in_cubic` (salida), `ease_in_out_cubic` (desplazamientos).
  - Alturas de cromo: barra de título 40, barra de estado 24, fila de lista 32, fila compacta (popups) 28, botón 28, campo de texto 32. Todas en lógicos.

- **Tokens de tema ampliados (`src/config/theme.rs`):** nuevos campos opcionales en `UiTokens`, derivados cuando faltan (ver «Modelo de datos»). Sin subir `version` del tema: los temas compartidos siguen cargando.
- **Componentes compartidos (`src/ui/widgets.rs`):** botón (primario, secundario, fantasma, de icono), chip, insignia de estado, tecla (keycap para atajos), interruptor, campo de texto, fila de lista seleccionable, tooltip, estado vacío (icono `ICON_LG` + título + pista) y scrollbar. Todas las superficies los usan; `src/ui/settings/controls.rs` pasa a usarlos.
- **Decoraciones de ventana propias (`src/ui/chrome.rs`):**
  - Windows y Linux (X11 y Wayland) con `window.decorations: "custom"` (por defecto): ventana con `with_decorations(false)`.
  - La barra superior pasa a ser la barra de título: botón del menú lateral, pestañas, `+`, zona de arrastre, botones de acción, y minimizar / maximizar-restaurar / cerrar a la derecha.
  - Arrastre con `Window::drag_window()` al pulsar en zona libre; doble clic maximiza/restaura.
  - Bordes de redimensionado de 6 px lógicos en los cuatro lados y esquinas con `Window::drag_resize_window(ResizeDirection)` y su icono de cursor.
  - Windows: sombra y esquinas redondeadas del SO (`with_undecorated_shadow(true)` y `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND`). Snap con arrastre a los bordes y Win+flechas. El menú de snap layouts al pasar sobre maximizar se obtiene respondiendo `HTMAXBUTTON` a `WM_NCHITTEST` sobre ese botón (subclase de la ventana con `windows-sys`).
  - macOS: se mantiene la barra transparente de SPEC 06 con los semáforos nativos; `window.decorations` no aplica.
  - `window.decorations: "native"` vuelve a la barra del SO (la barra superior sigue debajo, como hoy). Se aplica en caliente con `set_decorations`.
  - Fallback: si `drag_window` o `drag_resize_window` devuelven error (compositor sin soporte), se registra un aviso, se pasa a decoraciones nativas en esa sesión y se muestra un toast una vez.
- **Rediseño de superficies:**
  - **Pestañas y menú lateral:** pestaña activa sobre `surface_elevated` con texto `foreground` e indicador de 2 px en `accent`; inactivas en `text_muted`. El indicador se desliza al cambiar de pestaña (`SLOW`). Actividad en segundo plano: punto de 6 px (`accent`); comando terminado con error: punto `error`. El botón de cerrar aparece al hover o en la activa. Reordenar anima la posición de las demás pestañas (`BASE`). Menú lateral con las mismas reglas en vertical.
  - **Bloques:**
    - Cabecera en una fila `LABEL`/`CAPTION`: cwd abreviado, chip de rama, hora local `HH:MM:SS` (`src/localtime.rs`), duración e insignia de estado (`✓` en `success`, `✗ <código>` en `error`). Cierra el fix pendiente «hora en UTC» del ROADMAP.
    - Bloque fallido: acento lateral de 2 px en `error`.
    - Separación con `SPACE[4]` (12 px) de hueco y superficie, sin líneas separadoras.
    - Seleccionado: fondo `accent_soft` y borde hairline `focus`. Colapsado: chevron y «N líneas ocultas» en `CAPTION`.
    - Acciones flotantes (copiar comando, copiar salida, volver a ejecutar, colapsar) como botones de icono en una cápsula de nivel 2, arriba a la derecha, visibles al hover o con el bloque seleccionado.
  - **Editor de entrada:**
    - Tarjeta flotante de nivel 2, radio `RADIUS_LG`, separada `SPACE[3]` (8 px) de los bordes y de la barra de estado.
    - Fila de prompt propio con chips: cwd, rama y estado del último comando (`✓`/`✗ código` + duración).
    - Anillo de foco `FOCUS_RING` en `focus` cuando tiene el foco de teclado.
    - Modo directo con un comando corriendo (entre C y D, sin pantalla alternativa): la tarjeta se reduce a una franja de 24 px con «Entrada directa · Ctrl+C interrumpe» en `CAPTION`. Con pantalla alternativa (TUI) se oculta como hoy. Sin spinner (sería animación en bucle).
  - **Paleta, popups, menús, tooltips y toasts:** elevación según nivel; aparición con fundido + desplazamiento de 4 px (`BASE`), salida `FAST`; fila seleccionada con `accent_soft` y radio `RADIUS_MD`; atajos como keycaps. La paleta y los modales llevan `scrim`.
  - **Barra de estado, estadísticas y ajustes:** misma retícula y componentes. Estados vacíos (estadísticas sin datos, paleta/`Ctrl+R`/búsqueda de ajustes sin resultados) con el componente de estado vacío: icono Lucide `ICON_LG` + mensaje útil. Sin imágenes.
  - **Scrollbar:** una sola, en `widgets.rs`, para grid/bloques, paleta, popups, ajustes y estadísticas. 4 px en reposo, 8 px al hover, pulgar arrastrable, clic en la pista avanza una página, se oculta 1 s después del último scroll (`SCROLLBAR_HIDE_MS`). Sustituye a la scrollbar de `src/renderer/overlay.rs`.
  - **Pantalla de bienvenida (`src/ui/welcome.rs`):** en la primera ejecución, tarjeta de nivel 3 con `scrim` y seis atajos (paleta, nueva pestaña, ajustes, buscar, menú lateral, `Ctrl+R`) mostrados como keycaps con los atajos reales de `keybindings`. Se descarta con `Esc`, `Enter` o el botón «Empezar»; descartarla escribe `welcome_seen: true` en `state.json`. Acción de paleta «Show welcome» para volver a verla.
- **Microinteracciones:**
  - Hover y press en todo lo clicable (`FAST`).
  - Anillos de foco solo cuando el foco llega por teclado (Tab/flechas), no por clic.
  - Feedback al copiar: el icono del botón pasa a `check` durante 1,2 s (un solo wakeup programado, sin animación en bucle).
  - Aparición animada de paneles, modales y menú lateral; indicador de pestaña deslizante.
  - Scroll suave (`ui.smooth_scroll`, `true` por defecto): la rueda, `Shift+PgUp/PgDn` y `Ctrl+↑/↓` entre bloques interpolan el desplazamiento en píxeles (`FAST`, reapuntado si llega otra rueda). Los deltas en píxeles de touchpad se aplican directos. La salida nueva del PTY nunca anima el scroll.
  - Cursor suave (`ui.smooth_cursor`, `false` por defecto): el cursor del editor y de la grid en modo clásico se desliza a la nueva celda en 80 ms. Nunca en modo directo ni en pantalla alternativa.
  - `ui.animations`: `"on"` (todo), `"reduced"` (solo fundidos de opacidad ≤ `FAST`; sin desplazamientos, scroll suave ni cursor suave), `"off"` (todo instantáneo).
- **Temas incluidos:**
  - Revisar los tokens `ui` de `xlr8 Dark`, `xlr8 Light`, `xlr8 Mono` y `xlr8 Mono Light` con la escala de superficies (dirección: superficies neutras derivadas del fondo, acento solo en foco, activo, selección y chips).
  - Contraste WCAG AA (≥ 4,5:1) del texto de UI en todos los temas incluidos, también los de terceros (Catppuccin, Dracula, Gruvbox, Nord, Tokyo Night). Se corrigen solo sus tokens `ui`; los 16 ANSI, `foreground` y `background` no se tocan.
  - Test automatizado de contraste.
- **Configuración:** `ui.animations`, `ui.smooth_scroll`, `ui.smooth_cursor` y `window.decorations` en el esquema, el JSON Schema (`schemas/config.schema.json`), `docs/configuration.md` y la página `Appearance` de ajustes. `docs/themes.md` con los tokens nuevos y su derivación. Todo se aplica en caliente.
- **Estado de la app (`state.json`):** archivo nuevo en el directorio de datos, escrito con `JsonWriter` (`src/persist.rs`) fuera del hilo de UI y con escritura atómica. No entra en el paquete de exportación.
- **Medidas de rendimiento:** el informe de `--bench` añade el tiempo hasta el primer frame; nuevo `xlr8 --bench typing` que mide la latencia de tecla a present en el editor y en modo clásico. Resultados antes/después en `docs/PERFORMANCE.md`.

**Ampliación de diseño (revisión antes del cierre, parte de esta spec):**

1. **Atajos básicos de terminal:** `Ctrl+C` envía 0x03 también en Windows (ConPTY), así que interrumpe servidores (`pnpm dev`) y agentes (Claude Code, Gemini CLI, OpenCode). Zoom de la fuente por sesión con `Ctrl+=`, `Ctrl+-` y `Ctrl+0` (`Cmd` en macOS), sin guardarlo en `config.json`.
2. **Tema por defecto muy oscuro:** en xlr8 Dark domina el negro: la barra superior (con los botones de ventana), el lateral y la barra de estado son `#000000` (token opcional `ui.chrome`), el fondo de la terminal también es `#000000`, y los grises oscuros y azulados quedan para bordes, chips, la sesión activa y diálogos (superficies `#0b0e13`/`#121722`, bordes `#1c2330`, texto `#e6e9ef`/`#8a94a6`); el azul (`#2f6feb`) queda solo para el acento y el foco.
3. **Texto más grande y nítido:** fuente por defecto 16 px con interlineado 1,3; escala de UI un punto mayor (`BODY` 14, `LABEL` 13, `CAPTION` 12, `TITLE` 16, `HEADING` 22) e iconos de 14 y 18 px. Se sigue con el motor propio (`wgpu`), sin otra librería de GUI.
4. **Títulos que dicen qué corre:** pestañas y barra lateral muestran el comando en marcha (`Claude Code`, `pnpm dev`), el título del programa si no es una ruta, o el shell (`Bash`, `PowerShell`); nunca `C:/Program Files/Git/bin/bash.exe`.
5. **Avatares en la barra lateral:** cada sesión lleva un círculo con el logo de la herramienta o el shell (Claude, Gemini, Codex/OpenAI, OpenCode, Copilot, Ollama, pnpm, npm, Node, Yarn, Bun, Deno, Python, Docker, Git, Bash, PowerShell, Rust, Go, Vite, cmd) y debajo la rama de git o, sin repo, el directorio. El logo va en el color de su marca sobre un disco teñido de ese color; la sesión activa añade un aro del mismo color. Logos de Simple Icons (CC0) rasterizados con `zeno` en el atlas.
6. **Stats:** «Statistics» pasa a «Stats», con pestañas **General** (lo de SPEC 09 más un mapa de actividad anual estilo contribuciones) y **AI**: tokens, coste estimado, tiempo activo, por herramienta, por modelo y proveedor (Anthropic, OpenAI, Google, local), por hora del día y últimos 7 días, más su mapa anual. Los datos salen de los registros locales de Claude Code, Codex CLI, Gemini CLI y OpenCode, se leen de forma incremental en un hilo propio y se guardan en `ai_usage.json`, que se exporta con las estadísticas y no se edita.
7. **Sin anillo de foco en el editor de entrada.**
8. **Cabecera de la barra lateral:** sin acordeón ni título «SESSIONS»; solo un campo de búsqueda (filtra por título, directorio o rama; `Enter` abre la primera, `Esc` limpia), `+` y `▾`.
9. **`Ctrl+B` (`Cmd+B`) muestra y oculta la barra lateral**; en una app de pantalla completa (tmux, vim) la tecla va a la app.
10. **`clear` en la vista de bloques:** `clear`, `cls`, `Clear-Host`, `reset` y `Ctrl+L` dejan la vista en blanco con lo anterior justo encima (se ve al subir); la acción `Clear Blocks` (`Ctrl+Shift+K`, `Cmd+K`) los quita de verdad.
11. **Fuentes que no se rompen:** la negrita y la cursiva de una fuente variable (Cascadia) se sintetizan en la misma familia en lugar de caer en una proporcional; los glifos de estado de los agentes (`⏺ ● ⎿ ✻ ✳ ✶ ✢ ✽`) se dibujan en código, centrados en la celda.
12. **Chips configurables y legibles:** tokens `chip_background`, `chip_text` y `chip_branch` (gris por defecto); las marcas Unicode `✓`/`✗` pasan a iconos.
13. **Bloques sin aspecto de tarjeta:** ocupan el ancho, sin fondo ni radio, separados por espacio y una línea fina; el seleccionado es un tinte neutro. Sin barras de color laterales y elevación declarada una sola vez (borde fino, sin sombras).
15. **Editor de entrada acoplado:** el editor ocupa todo el ancho abajo, sobre el mismo negro de la terminal, separado de los bloques por una línea fina (sin tarjeta flotante ni radio); los chips llevan borde fino y radio pequeño.
14. **Logo de xlr8:** el logo (azulejo redondeado con `>_` en degradado cian a violeta) es el icono de la ventana y de la barra de tareas, el icono del ejecutable de Windows (con su versión, vía `build.rs`) y encabeza la pantalla de bienvenida; la barra superior no lo lleva. Recursos en `assets/logo/`, generados por `scripts/logo.py`; la interfaz lo dibuja como capas de color en el atlas de un canal.

**Fuera de alcance (para futuras specs):**

- Caracteres de dibujo y calidad de render del texto (SPEC 11, cerrada).
- Clave `ui.density` y modo compacto: un solo juego de medidas.
- Fuente de UI embebida.
- Ligaduras y emoji a color.
- Splits.
- Explorador, visor y diff (SPEC 13).
- Efectos de fondo del SO (Mica, acrylic, vibrancy): ROADMAP, solo si no cuestan rendimiento.
- Temas nuevos más allá de ajustar los existentes.
- Decoraciones propias en macOS.
- Ilustraciones o imágenes en estados vacíos.
- Animar el cambio del contenido de la pestaña (fundido cruzado entre grids): exige dibujar dos grids.

## Modelo de datos

### Sistema de diseño (`src/ui/design.rs`)

```rust
/// Espaciado en píxeles lógicos (base 4).
pub const SPACE: [f32; 8] = [0.0, 2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0];

pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_LG: f32 = 10.0;

pub const BORDER_HAIRLINE: f32 = 1.0;
pub const FOCUS_RING: f32 = 2.0;

pub struct StateAlpha;
impl StateAlpha {
    pub const HOVER: f32 = 0.06;
    pub const PRESSED: f32 = 0.10;
    pub const SELECTED: f32 = 0.14;
    pub const DISABLED_TEXT: f32 = 0.38;
}

#[derive(Clone, Copy)]
pub enum Elevation { Base, Raised, Floating, Overlay } // 0, 1, 2, 3

pub struct ElevationStyle {
    pub surface: [f32; 4],
    pub border: [f32; 4],
    pub shadow: Option<Shadow>, // blur, offset_y, color
    pub scrim: Option<[f32; 4]>,
}

#[derive(Clone, Copy)]
pub struct TypeStyle {
    pub font: UiFont,
    pub size: f32,
    pub weight: u16,
    pub line_height: f32,
}

pub const TITLE: TypeStyle;
pub const BODY: TypeStyle;
pub const LABEL: TypeStyle;
pub const CAPTION: TypeStyle;
pub const MONO: TypeStyle;

pub const ICON_SM: f32 = 12.0;
pub const ICON_MD: f32 = 16.0;
pub const ICON_LG: f32 = 32.0;

pub const TITLEBAR_H: f32 = 40.0;
pub const STATUSBAR_H: f32 = 24.0;
pub const ROW_H: f32 = 32.0;
pub const ROW_COMPACT_H: f32 = 28.0;
pub const CONTROL_H: f32 = 28.0;
pub const INPUT_H: f32 = 32.0;

/// Estilos resueltos con el tema activo; se recalculan al cambiar tema o escala.
pub struct Design {
    pub scale: f32,
    pub tokens: ResolvedUiTokens,
}
impl Design {
    pub fn elevation(&self, e: Elevation) -> ElevationStyle;
    pub fn px(&self, logical: f32) -> f32; // logical * scale
}
```

- Las constantes `*_LOGICAL` sueltas de `src/ui/*.rs` desaparecen; cada superficie lee de `design.rs`.
- `TypeStyle.weight` requiere que `ShapedText` (`src/ui/text.rs`) incluya el peso en su clave de caché.

### Movimiento (`src/ui/anim.rs`)

```rust
pub const FAST: Duration = Duration::from_millis(90);
pub const BASE: Duration = Duration::from_millis(160);
pub const SLOW: Duration = Duration::from_millis(240);
pub const CURSOR: Duration = Duration::from_millis(80);
pub const EXIT_FACTOR: f32 = 0.75;

pub enum Easing { OutCubic, InCubic, InOutCubic }

pub enum MotionKind {
    Fade,       // opacidad
    Move,       // desplazamiento, tamaño, scroll, cursor
}

pub enum AnimKey {
    // ...actuales...
    TabIndicator,
    TabOffset(u64),
    PopupEnter(WidgetId),
    ModalEnter,
    SmoothScroll(u64), // id de sesión
    SmoothCursor(u64),
    CopyFeedback(WidgetId),
}
```

- `AnimationMap::start(key, from, to, duration, easing, kind)` consulta `ui.animations`: con `Off` fija el valor final al instante; con `Reduced` solo anima `Fade` (limitado a `FAST`) y fija `Move` al instante.
- `AnimationMap::is_active` sigue siendo la única fuente de redraws por animación.

### Tema (`src/config/theme.rs`)

```rust
pub struct UiTokens {
    // ...los 10 campos actuales, obligatorios (los rellena el tema base)...
    /// Superficie de nivel 3 (paleta, modales).
    #[serde(default)]
    pub surface_overlay: Option<Rgb>,
    /// Velo detrás de los modales (se usa con alfa 0.5).
    #[serde(default)]
    pub scrim: Option<Rgb>,
    /// Color de las sombras.
    #[serde(default)]
    pub shadow: Option<Rgb>,
    /// Anillo de foco y borde de seleccionado.
    #[serde(default)]
    pub focus: Option<Rgb>,
    /// Fondo de seleccionado (filas, bloque).
    #[serde(default)]
    pub accent_soft: Option<Rgb>,
    /// Texto sobre `accent`.
    #[serde(default)]
    pub on_accent: Option<Rgb>,
}

/// Tokens sin `Option`, tras derivar los que faltan.
pub struct ResolvedUiTokens { /* los 16 como Rgb */ }

pub fn resolve_ui(theme: &Theme) -> ResolvedUiTokens;
```

Derivación cuando falta (mezcla lineal en sRGB, `mix(a, b, t)`):

| Token             | Derivación                                                    |
| ----------------- | ------------------------------------------------------------- |
| `surface_overlay` | `mix(surface_elevated, foreground, 0.04)`                     |
| `scrim`           | `background` (oscuro) o `#000000` (claro), usado con alfa 0.5 |
| `shadow`          | `#000000`                                                     |
| `focus`           | `accent`                                                      |
| `accent_soft`     | `mix(surface, accent, 0.18)`                                  |
| `on_accent`       | `#FFFFFF` o `#000000`, el de mayor contraste con `accent`     |

- `version` del tema no cambia; el editor de temas de SPEC 10 (`color_picker.rs`, `theme_editor.rs`) lista los nuevos como opcionales (`optional(i) == true`).
- `schemas/theme.schema.json` se regenera.

### Contraste (`src/config/contrast.rs`)

```rust
/// Luminancia relativa WCAG 2.x.
pub fn relative_luminance(c: Rgb) -> f32;
/// (L1 + 0.05) / (L2 + 0.05), con L1 la mayor.
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f32;
```

Pares comprobados por el test, ratio ≥ 4,5:

- `foreground` y `text_muted` sobre `surface`, `surface_elevated` y `surface_overlay`.
- `foreground` sobre `accent_soft`.
- `on_accent` sobre `accent`.

### Configuración (`src/config/mod.rs`)

```rust
pub struct Config {
    // ...campos actuales; ui_scale se queda en la raíz...
    pub ui: UiConfig,
    pub window: WindowConfig,
}

pub struct UiConfig {
    pub animations: Animations, // default: On
    pub smooth_scroll: bool,    // default: true
    pub smooth_cursor: bool,    // default: false
}

#[serde(rename_all = "lowercase")]
pub enum Animations { On, Reduced, Off }

pub struct WindowConfig {
    pub decorations: Decorations, // default: Custom
}

#[serde(rename_all = "lowercase")]
pub enum Decorations { Custom, Native }
```

- Sin subir `version` de `config.json`: las claves nuevas tienen default.
- Filas en `src/ui/settings/fields.rs`, página `Appearance`: `ui.animations` (selector), `ui.smooth_scroll` (interruptor), `ui.smooth_cursor` (interruptor), `window.decorations` (selector, oculta en macOS).

### Estado de la app (`src/app_state.rs`)

```rust
/// `data_dir/state.json`: estado local de la máquina, no se exporta.
#[derive(Serialize, Deserialize, Default)]
pub struct AppState {
    pub version: u32,        // 1
    pub welcome_seen: bool,  // default: false
}
```

- `Paths::state_file()` → `data_dir/state.json` en `src/config/paths.rs`.
- Archivo ausente o inválido = `AppState::default()` con un aviso en el log; nunca bloquea el arranque.

### Decoraciones (`src/ui/chrome.rs`)

```rust
pub enum ChromeHit {
    Drag,                       // zona libre de la barra de título
    Resize(ResizeDirection),    // bordes de 6 px lógicos
    Minimize,
    MaximizeRestore,
    Close,
    None,
}

pub fn hit_test(pos: (f32, f32), window: Rect, titlebar: Rect, maximized: bool) -> ChromeHit;
```

- Maximizada: sin bordes de redimensionado.
- Windows: `src/ui/chrome/win.rs` (tras `cfg(windows)`) con la subclase para `WM_NCHITTEST` → `HTMAXBUTTON` y la preferencia de esquinas. Nuevas features de `windows-sys`: `Win32_UI_WindowsAndMessaging`, `Win32_UI_Shell`, `Win32_Graphics_Dwm`.

### Benchmark (`src/bench.rs`, `src/main.rs`)

```rust
pub enum BenchKind {
    Throughput, // `--bench`
    Drawing,    // `--bench drawing`
    Typing,     // `--bench typing`
}

pub struct BenchReport {
    // ...campos actuales...
    pub first_frame_ms: f64,
    pub key_to_present_ms_mean: f64, // solo Typing
    pub key_to_present_ms_p99: f64,  // solo Typing
}
```

- `--bench typing` inyecta 2 000 teclas imprimibles (y 200 Backspace) en el editor y luego en modo clásico, y mide de la llegada del evento al `present` del frame que la muestra.

## Plan de implementación

1. **Auditoría y benchmarks base.** Capturas `before/`, sección «Auditoría» en esta spec, `first_frame_ms` y `--bench typing` en `src/bench.rs`, medidas de v0.12.0 en `docs/PERFORMANCE.md`. Sin cambios visuales.
2. **Configuración.** `UiConfig`, `WindowConfig`, enums, defaults, esquema regenerado, filas en `fields.rs`, `docs/configuration.md`. Sin efecto todavía. Tests de parseo.
3. **Tokens de tema y contraste.** Campos opcionales en `UiTokens`, `ResolvedUiTokens`, `resolve_ui`, `src/config/contrast.rs`, editor de temas con los nuevos tokens, `schemas/theme.schema.json`, `docs/themes.md`. Tests de derivación y de `contrast_ratio`.
4. **`design.rs` y movimiento.** Constantes, `Elevation`, `TypeStyle` (peso en la clave de `ShapedText`), `Design`; duraciones, `Easing`, `MotionKind` y el filtro de `ui.animations` en `AnimationMap`. Tests de `Reduced`/`Off`.
5. **Componentes.** `src/ui/widgets.rs` con botón, chip, insignia, keycap, interruptor, campo, fila, tooltip, estado vacío y scrollbar. `settings/controls.rs` los usa. Ajustes se ve igual o mejor; nada más cambia.
6. **Decoraciones propias.** `src/ui/chrome.rs`, barra de título de 40 px con pestañas integradas, botones de ventana, arrastre, doble clic, bordes de redimensionado, `with_undecorated_shadow`, esquinas, subclase de snap layouts, fallback y `window.decorations` en caliente. Manual en Windows 11, X11 y Wayland.
7. **Pestañas y menú lateral.** Rediseño, indicador deslizante, animación de reordenar, puntos de actividad.
8. **Bloques.** Cabecera nueva con hora local, acento de fallidos, separación por espacio, seleccionado, colapsado y acciones flotantes.
9. **Editor de entrada.** Tarjeta flotante, chips de prompt, anillo de foco y franja de modo directo.
10. **Paleta, popups, menús, tooltips y toasts.** Elevación, `scrim`, aparición/salida, keycaps, estados vacíos.
11. **Barra de estado, estadísticas y ajustes.** Retícula y componentes, estados vacíos.
12. **Scrollbar única.** Sustituye la de `renderer/overlay.rs`; hover, arrastre y clic en pista en grid, bloques y listas.
13. **Microinteracciones.** Hover/press uniformes, foco por teclado, feedback al copiar, scroll suave y cursor suave.
14. **Bienvenida y `state.json`.** `src/app_state.rs`, `Paths::state_file`, `src/ui/welcome.rs`, acción «Show welcome».
15. **Temas incluidos.** Tokens `ui` de los temas xlr8 revisados y de terceros corregidos hasta pasar el test de contraste.
16. **Cierre.** Capturas `after/`, medidas finales en `docs/PERFORMANCE.md`, `docs/design.md`, `README.md` con antes/después, `CHANGELOG.md` `## [0.13.0]`, `docs/ROADMAP.md` (quitar el fix de hora UTC), versión `0.13.0` en `Cargo.toml` y estado `Implementado`.

## Criterios de aceptación

**Sistema de diseño:**

- [x] Ningún archivo de `src/ui/` (salvo `design.rs` y `anim.rs`) define constantes de medida en píxeles ni colores `Rgb`/`[f32; 4]` literales: todo sale de `design.rs` o de `ResolvedUiTokens` (revisión con `grep` documentada en la spec).
- [ ] `docs/design.md` describe espaciado, radios, bordes, estados, elevación, tipografía, iconos, movimiento y componentes, con una captura por componente. *Pendiente: el texto está; faltan las capturas por componente (en `docs/images/spec-12/after/`).*
- [x] Un tema sin ninguno de los 6 tokens nuevos carga sin avisos y `resolve_ui` da los valores de la tabla de derivación (test).
- [x] Un tema que define los 6 tokens los usa tal cual (test).
- [x] `contrast_ratio(#FFFFFF, #000000) = 21` y `contrast_ratio(c, c) = 1` (test).
- [x] Todos los temas incluidos pasan los pares de contraste ≥ 4,5 (test sobre cada tema de `assets/themes/`).
- [x] Los 16 ANSI, `foreground` y `background` de los temas de terceros no cambian frente a v0.12.0 (test o diff revisado).

**Decoraciones:**

- [x] En Windows 11 con `decorations: "custom"`: mover arrastrando la barra, doble clic maximiza/restaura, minimizar, maximizar, cerrar, redimensionar por los 4 lados y esquinas, snap arrastrando a bordes y con Win+flechas, menú de snap layouts al pasar sobre maximizar, sombra y esquinas redondeadas del SO.
- [ ] En Linux X11 y Wayland (GNOME y KDE) con `decorations: "custom"`: mover, doble clic, minimizar, maximizar, cerrar y redimensionar. *Pendiente: prueba manual.*
- [ ] Si `drag_window` falla, xlr8 pasa a decoraciones nativas, registra el aviso y muestra un toast una sola vez. *Pendiente: prueba manual en un compositor sin soporte; el código y el toast están.*
- [x] Cambiar `window.decorations` en caliente alterna barra propia y nativa sin reiniciar.
- [ ] macOS mantiene la barra transparente con los semáforos y no muestra la opción en ajustes. *Pendiente: build en CI y prueba manual.*
- [x] `hit_test` da `Resize` en los 6 px de borde, `Drag` en la zona libre, el botón correcto sobre cada botón y ningún `Resize` maximizada (test).

**Superficies:**

- [x] La hora de la cabecera de bloque es la hora local (test con un offset fijo).
- [ ] Un bloque con exit ≠ 0 muestra el acento lateral `error` y la insignia `✗ <código>`. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [ ] Las acciones flotantes de bloque aparecen al hover y con el bloque seleccionado, y funcionan con el ratón. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [ ] El editor muestra cwd, rama y estado del último comando como chips; con un comando corriendo sin pantalla alternativa se reduce a la franja de modo directo; con pantalla alternativa se oculta. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [x] Paleta, estadísticas y bienvenida llevan `scrim`; popups, menús, tooltips y toasts no.
- [x] Paleta, `Ctrl+R`, búsqueda de ajustes y estadísticas vacías muestran el estado vacío con icono y mensaje.
- [ ] La scrollbar se ensancha al hover, el pulgar se arrastra y el clic en la pista avanza una página en grid, bloques, paleta y ajustes. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [ ] Las capturas `after/` cubren las mismas superficies, temas y escalas que `before/`. *Pendiente: capturas.*

**Movimiento:**

- [x] Con `ui.animations: "off"`, ninguna superficie pide un frame extra por animación: `AnimationMap::is_active` es `false` justo después de cualquier `start` (test).
- [x] Con `"reduced"`, solo animan fundidos de opacidad con duración ≤ 90 ms; scroll y cursor suaves quedan desactivados (test).
- [ ] Con `ui.smooth_scroll: true`, la rueda desplaza en píxeles con interpolación; la salida nueva del PTY no anima. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [ ] Con `ui.smooth_cursor: true`, el cursor se desliza en el editor y en modo clásico y salta sin animación en modo directo y pantalla alternativa. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [ ] El anillo de foco aparece al navegar con teclado y no al hacer clic. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [ ] Copiar un bloque cambia el icono a `check` 1,2 s sin redraws intermedios. *Pendiente: prueba manual (implementado; la lógica tiene tests).*

**Bienvenida y estado:**

- [ ] Sin `state.json`, la bienvenida aparece en el primer arranque con los atajos reales de `keybindings`; tras descartarla, `state.json` tiene `"welcome_seen": true` y no vuelve a aparecer. *Pendiente: prueba manual (implementado; la lógica tiene tests).*
- [x] Un `state.json` inválido no bloquea el arranque: se registra y se usa el default (test).
- [x] `--export-settings` no incluye `state.json` (test).
- [ ] La acción de paleta «Show welcome» la vuelve a mostrar. *Pendiente: prueba manual (implementado; la lógica tiene tests).*

**Configuración:**

- [x] `ui.animations`, `ui.smooth_scroll`, `ui.smooth_cursor` y `window.decorations` están en `schemas/config.schema.json` (test `schemas_up_to_date`), en `docs/configuration.md` y en la página `Appearance`, y se aplican en caliente.

**Rendimiento (antes/después en `docs/PERFORMANCE.md`):**

- [x] CPU 0 % en reposo con todas las superficies visibles y `ui.animations: "on"`: ninguna animación en bucle permanente.
- [ ] `xlr8 --bench` mantiene el frame time p99 < 8 ms con la grid llena y no pierde más de un 2 % de throughput frente a v0.12.0. *p99 cumple (1,84–1,95 ms). Throughput no concluyente: −6 % de media con pares de signo opuesto (−18 % y +8 %) y 15 % de ruido entre pasadas de la misma versión; la ruta de salida no cambió. Ver `docs/PERFORMANCE.md`.*
- [x] `xlr8 --bench typing`: la latencia media y p99 de tecla a present no empeoran más de 0,5 ms frente a v0.12.0, en el editor y en modo clásico.
- [ ] Teclear en el editor repinta solo el editor (sin reconstruir la grid ni otras superficies). *No cumplido: la UI es de modo inmediato y cada frame vuelve a dibujar todas las superficies (como antes de SPEC 12); la grid no se reconstruye. La latencia de tecla a present no empeora (criterio anterior). Queda en el ROADMAP.*
- [x] `first_frame_ms` no crece más de 10 ms y el binario release no más de 1 MB frente a v0.12.0.

**Ampliación de diseño:**

- [x] `Ctrl+C` interrumpe `pnpm dev` y los agentes en Windows (test `ctrl_letter_is_its_control_code_even_with_text`).
- [x] `Ctrl+=`, `Ctrl+-` y `Ctrl+0` cambian la fuente de la sesión y redimensionan el PTY; `Ctrl+B` alterna la barra lateral.
- [x] xlr8 Dark es negro y gris con acento azul y pasa el test de contraste AA (incluidos los pares de chips).
- [x] Fuente por defecto 16/1,3 y escala de UI ampliada.
- [x] Títulos sin rutas: comando en marcha, título del programa o shell (tests de `resolve_title` y `brands`).
- [x] Avatares con logo y subtítulo de rama o directorio; todos los logos se rasterizan (test `every_logo_rasterizes`).
- [x] Stats con pestañas General y AI, mapa anual en ambas; lectura incremental de Claude Code y Codex probada; `ai_usage.json` en la exportación.
- [x] El editor no dibuja anillo de foco.
- [x] Cabecera de la barra lateral con búsqueda, `+` y `▾`.
- [x] `clear`/`Ctrl+L` y `Clear Blocks` (test `clear_moves_earlier_blocks_one_viewport_up_and_clear_blocks_hides_them`).
- [x] Negrita y cursiva en la misma familia (test `styles_stay_in_the_family`); glifos de agentes dibujados (test `every_glyph_has_ink_centered_in_the_cell`).
- [x] Tokens de chip en el tema, el editor de temas y el esquema.
- [x] Bloques sin tarjeta, sin barras laterales de color, elevación solo con borde.

**Cierre:**

- [ ] `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows y Ubuntu (CI) y el build pasa en macOS. *Pasan en local (Windows); falta CI en Ubuntu y macOS tras el push.*
- [x] Versión `0.13.0` en `Cargo.toml`, `## [0.13.0] - fecha` con enlaces de comparación en `CHANGELOG.md`, `README.md` con capturas antes/después, `docs/ROADMAP.md`, `docs/configuration.md`, `docs/themes.md` y `docs/design.md` actualizados.

## Decisiones

- **Sí:** una sola spec. Las decoraciones y el rediseño de pestañas van juntos; partirla de nuevo desplazaba el plan sin reducir el trabajo.
- **Sí:** densidad cómoda única, sin `ui.density`. Un solo juego de medidas, la mitad de comprobaciones visuales.
- **No:** modo compacto. Puede llegar después si hay demanda (ROADMAP).
- **Sí:** superficies neutras derivadas del fondo y acento puntual (foco, activo, selección, chips). Legible con cualquier tema, incluidos los de terceros.
- **No:** superficies tintadas con el acento. Cambian demasiado según el tema.
- **Sí:** tokens nuevos opcionales con derivación y sin subir `version` del tema. Los temas compartidos de versiones anteriores siguen cargando igual.
- **Sí:** contraste AA en todos los temas incluidos, corrigiendo solo sus tokens `ui`. Los tokens `ui` son de xlr8; los colores de terminal se respetan tal como los publica cada tema.
- **Sí:** decoraciones propias en Windows, X11 y Wayland, con fallback automático a nativas si el compositor no soporta el arrastre.
- **No:** decoraciones propias en macOS. La barra transparente con semáforos nativos ya integra la barra superior.
- **Sí:** snap layouts de Windows 11 con una subclase que responde `HTMAXBUTTON`. Es la única forma de que el SO muestre el menú con una barra propia; queda tras `cfg(windows)`.
- **Sí:** scroll suave activado y cursor suave desactivado por defecto. El scroll suave mejora la lectura; el cursor animado es una preferencia personal.
- **Sí:** la salida nueva del PTY nunca anima el scroll. Animarla costaría frames en cada lectura y rompería el throughput.
- **Sí:** `ui.animations: "reduced"` deja solo fundidos cortos. Respeta a quien no quiere movimiento sin quitar el feedback de estado.
- **Sí:** sin spinners. Una animación en bucle mientras corre un comando rompe «CPU 0 % en reposo».
- **Sí:** feedback al copiar con un wakeup programado. Cero frames entre el cambio de icono y su vuelta.
- **Sí:** `state.json` en el directorio de datos para `welcome_seen`. No ensucia `config.json`; SPEC 14 puede reutilizarlo.
- **No:** `ui.show_welcome` en `config.json`. Escribiría la configuración del usuario sin que lo pida.
- **No:** exportar `state.json`. Es estado de la máquina, no preferencias.
- **Sí:** estados vacíos con icono Lucide y mensaje. Sin imágenes: el toolkit no tiene primitiva de imágenes (ROADMAP de SPEC 06).
- **Sí:** una scrollbar en `widgets.rs` para todo. Hoy hay una en `renderer/overlay.rs` y ninguna en las listas.
- **Sí:** `--bench typing` y `first_frame_ms`. Los criterios de latencia y arranque necesitan una medida reproducible; SPEC 17 (release 1.0) la reutiliza.
- **No:** animar el cambio de contenido de pestaña. Un fundido cruzado obliga a dibujar dos grids; basta con el indicador deslizante.
- **Sí (heredadas de SPEC 11):** fuente de UI del sistema sin fuente embebida; `ui { animations }` y `window { decorations }` con `ui_scale` en la raíz.

## Riesgos

| Riesgo                                                                             | Mitigación                                                                                                                                 |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| La subclase de `WM_NCHITTEST` choca con el bucle de mensajes de winit              | Solo responde `HTMAXBUTTON` sobre el botón y delega todo lo demás a winit. Si falla, se registra y se pierde solo el menú de snap layouts. |
| Compositores Wayland sin `xdg_toplevel.move/resize` o que fuerzan decoraciones     | Fallback automático a decoraciones nativas y `window.decorations: "native"`.                                                               |
| La fuente sans del sistema no tiene Medium/Semibold (algunas distros Linux)        | `fontdb` elige el peso más cercano; la jerarquía se mantiene con tamaño y color.                                                           |
| El peso en la clave de `ShapedText` multiplica entradas de caché                   | Solo 3 pesos (Regular, Medium, Semibold); la caché ya se purga por uso.                                                                    |
| Sombras grandes de nivel 3 cuestan fill-rate en pantallas 4K                       | Una sombra por modal, en el pipeline SDF existente; se mide en `--bench` con la paleta abierta.                                            |
| Scroll suave en bloques de 100 000 líneas redibuja todo durante la animación       | Solo durante `FAST` (90 ms) y solo lo visible; se mide el p99 con un bloque grande.                                                        |
| Corregir tokens `ui` de temas de terceros cambia su aspecto respecto a otras apps  | Solo se tocan `text_muted` y superficies, nunca los colores de terminal; queda anotado en `assets/themes/LICENSES.md`.                     |
| Las pestañas en la barra de título dejan poca zona de arrastre con muchas pestañas | Zona de arrastre mínima de 48 px lógicos reservada a la derecha de `+`; las pestañas desbordan con scroll como hoy.                        |

## Auditoría

### Capturas `before/` (v0.12.0)

Ventana completa, una captura por superficie abierta, en `docs/images/spec-12/before/` con el nombre `<superficie>-<tema>-<escala>.png`: tema `dark` (`xlr8 Dark`) o `light` (`xlr8 Light`), escala `100` (`ui_scale` 1.0) o `150` (1.5). 11 superficies × 2 temas × 2 escalas = 44 capturas.

| Superficie        | Qué se ve                                                                    | Estado    |
| ----------------- | ---------------------------------------------------------------------------- | --------- |
| `window`          | Barra superior con 3 pestañas, bloques (uno con exit ≠ 0), editor, barra de estado | Pendiente |
| `sidebar`         | `layout.mode: "sidebar"` con el menú lateral abierto y 3 pestañas          | Pendiente |
| `palette`         | Paleta abierta con resultados                                                | Pendiente |
| `completion`      | Popup de `Tab` en el editor                                                  | Pendiente |
| `history-search`  | `Ctrl+R` con resultados                                                      | Pendiente |
| `stats`           | Panel de estadísticas con datos                                              | Pendiente |
| `toast`           | Un toast visible (p. ej. al guardar `config.json` con un error)              | Pendiente |
| `settings-appearance` | Ajustes, página Appearance                                               | Pendiente |
| `settings-themes` | Ajustes, página Themes                                                       | Pendiente |
| `settings-keybindings` | Ajustes, página Keybindings                                             | Pendiente |
| `settings-json`   | Ajustes, página config.json                                                  | Pendiente |

### Problemas encontrados en el código (v0.12.0)

- **Medidas sueltas.** 34 constantes `*_LOGICAL`/`f32` repartidas en 12 archivos de `src/ui/` y `src/renderer/overlay.rs`, sin escala común:
  - Barra superior 34 y barra de estado 26 (la spec pide 40 y 24).
  - Fila de lista: 24 (`completion_popup.rs`), 26 (`history_search.rs`), 30 (`profile_menu.rs`), 32 (categorías de ajustes), 34 (`palette.rs`), 48 (`sidebar.rs`). Seis alturas para el mismo elemento.
  - Campo de texto: 32 (`history_search.rs`) y 42 (`palette.rs`). Control de ajustes: 30.
  - Cabeceras: 30 (`sidebar.rs`), 44 (`stats_panel.rs`), 52 (ajustes).
- **Literales escalados en línea.** Unas 330 expresiones `N.0 * scale` o equivalentes en la UI. Las que más tienen son `sidebar.rs` (59), `topbar.rs` (46), `palette.rs` (39), `toast.rs` (21), `history_search.rs` (19), `profile_menu.rs` (18), `completion_popup.rs` (17), `statusbar.rs` (15) y `stats_panel.rs` (15). Ninguna sigue la base 4 de forma sistemática.
- **Scrollbar.** Solo existe en la grid (`renderer/overlay.rs`, 3 px de ancho fijo, sin hover ni arrastre). Paleta, popups, `Ctrl+R`, ajustes y estadísticas no tienen.
- **Tipografía.** `ShapedText` no tiene peso: toda la UI sale en Regular y la jerarquía depende solo de tamaño y color.
- **Elevación.** No hay niveles: cada superficie elige su fondo de `surface`/`surface_elevated` y mezcla a mano su borde. No hay `scrim` ni sombras.
- **Hora de bloque.** Sigue el fix pendiente «hora en UTC» del ROADMAP.

### Problemas visuales por superficie

Se completan al revisar las capturas `before/`.

### Medidas base (v0.12.0)

En `docs/PERFORMANCE.md`, sección «Baseline for SPEC 12».

## Revisión de literales (criterio 1)

Al cierre, sobre `src/ui/` sin `design.rs` ni `anim.rs`:

```sh
# Constantes de medida en píxeles
grep -rnE "^\s*(pub(\(crate\))? )?const [A-Z_0-9]+: f32 = [0-9]" src/ui --include=*.rs | grep -vE "src/ui/(design|anim)\.rs"
# → solo `sidebar.rs: MAX_WIDTH_FRACTION = 0.45` (fracción del ancho de la ventana, no píxeles)

# Medidas en línea
grep -rnE "p\.s\([0-9]+\.[0-9]+\)|\([0-9]+\.[0-9]+ \* (ui_)?scale\)" src/ui --include=*.rs | grep -vE "src/ui/(design|anim)\.rs"
# → 0

# Colores literales
grep -rnE "Rgb\((0x)?[0-9]|\[[0-9.]+, [0-9.]+, [0-9.]+, 0\.[0-9]*[1-9]\]" src/ui --include=*.rs | grep -vE "src/ui/(design|anim)\.rs"
# → 11, todos dentro de `mod tests`
```

Las medidas de componentes (anchos de diálogos, tarjetas, bordes de redimensionado, scrollbar…) son constantes con nombre al final de `design.rs`. Las medidas sueltas de las subpáginas de ajustes se llevaron a la retícula de 4 (6 → 8, 10/14 → 12/16, 26 → `ROW_COMPACT_H`, 30 → `INPUT_H`) y sus textos a los estilos de la escala (`BODY_MEDIUM`, `BODY_STRONG`, `LABEL_STRONG`, `CAPTION_MONO`).

## Desviaciones aprobadas

- **Informe de `--bench typing`:** campos por modo, `key_to_present_editor_ms_mean/p99` y `key_to_present_classic_ms_mean/p99`, en lugar de un solo par (el criterio compara los dos modos). Las teclas se inyectan una a una, 20 ms después del frame de la anterior, para que el ritmo de frames no domine la medida.
- **Scroll suave en el grid en píxeles reales:** el uniform `Globals` reaprovecha su relleno como `scroll_dy`, que suman solo los shaders de la grid; la línea que entra se dibuja con las filas proyectadas de los bloques y la grid se recorta a su área mientras anima.
- **«Show welcome»** es una entrada de la paleta (`PaletteKind::ShowWelcome`), no una `Action` con atajo asignable.
- **Textos de UI en inglés**, como el resto de xlr8: «Direct input · Ctrl+C interrupts» y «N lines hidden». La franja de modo directo conserva el botón de parar de SPEC 08.
- **Editor de temas:** los tokens opcionales nuevos muestran `auto` (su valor derivado) y «Set auto».
- **Bloque interrumpido:** insignia `error` con icono de cruz y el código (`130`), como cualquier salida distinta de 0.
- **Sombras (revisión de diseño):** se quitan. La elevación se declara una sola vez, con borde fino sobre una superficie más clara; sobre el fondo casi negro la sombra no se ve y borde más sombra parecía una tarjeta. El token `shadow` se mantiene en los temas por compatibilidad.
- **Escala de superficies de los temas xlr8:** `surface` deja de ser igual a `background`. Tras la revisión de diseño los bloques ya no usan `surface` (no son tarjetas); los tests que fijaban la paleta de v0.4.0 esperan la paleta neutra nueva de xlr8 Dark.
- **Valores por defecto cambiados (revisión de diseño):** `font.size` 15 → 16, `font.line_height` 1,2 → 1,3, `toggle_sidebar` `Ctrl+Shift+S` → `Ctrl+B`, xlr8 Dark negro con grises azulados; los tests de valores por defecto se actualizan.
- **Acciones nuevas:** `zoom_in`, `zoom_out`, `zoom_reset`, `clear_screen` (`Ctrl+L`, solo en la vista de bloques; fuera de ella la tecla va al shell) y `clear_blocks`.
- **OpenCode:** se lee el almacenamiento JSON (`storage/message`). Las versiones que guardan en SQLite (`opencode.db`) no se leen: haría falta SQLite, queda en el ROADMAP.
- **Costes:** estimados con precios de lista (USD por millón de tokens; Claude según la página de precios de Anthropic). Los modelos sin precio cuentan tokens y coste 0; OpenCode usa el coste que guarda; los modelos locales cuestan 0.
- **Búsqueda de la barra lateral:** con un filtro activo no se reordenan sesiones arrastrando.
- **Barrido completo de literales** (opción elegida al cierre): medidas de ajustes llevadas a la retícula de 4, con pequeños cambios visuales.
- **Cierre en dos versiones:** el tag `v0.13.0` se publicó sin parte del trabajo de la spec (logo, Stats con pestaña AI, avatares de sesión, búsqueda lateral, zoom, `clear`, revisión de diseño y arreglos). Ese trabajo sale en `v0.13.1`, un patch que trae funcionalidad para no reescribir un tag ya publicado.

## Qué **no** entra en esta spec

- `ui.density` y modo compacto.
- Fuente de UI embebida.
- Decoraciones propias en macOS.
- Mica, acrylic y vibrancy.
- Ligaduras, emoji a color y splits.
- Explorador, visor y diff (SPEC 13).
- Temas nuevos.
- Imágenes en estados vacíos.
- Fundido cruzado del contenido al cambiar de pestaña.

Cada uno de esos, si llega, va en su propia spec.
