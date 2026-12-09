# SPEC 15 — Rediseño visual, paneles laterales y vista de Stats

> **Estado:** Implementado
> **Depende de:** SPEC 09 (estadísticas), SPEC 12 (sistema de diseño), SPEC 13 (Files/Changes), SPEC 14 (sesión y navegador)
> **Fecha:** 2026-12-06
> **Versión:** v0.16.0
> **Objetivo:** Que xlr8 se vea como un producto propio y sobrio: temas en negro y blanco puros, paneles laterales acoplables (Sessions, Files, Changes), una barra superior de navegación, los logos oficiales de cada herramienta, Stats como vista a pantalla completa con métricas de IA por tarea, y un logo nuevo con sus recursos.

## Por qué existe esta spec

Tras SPEC 14 la interfaz tenía una barra lateral con un selector de secciones, un modal de Stats, logos dibujados a mano con un disco de color y un tema oscuro con tinte azul.
El usuario pidió un rediseño visual completo que se publicó como v0.16.0 por decisión directa (registrado en su día en `specs/registro-sin-spec.md`).
Esta spec documenta ese trabajo con el formato del flujo de specs, para que la historia del proyecto tenga una spec por release.

## Alcance

- **Temas** (`assets/themes/xlr8-dark.json`, `xlr8-light.json`):
  - xlr8 Dark en negro puro con grises neutros: fondo, barra superior, paneles y superficies `#000000`, popups `#121212`, bordes `#262626`, texto `#ffffff` (también el editor de entrada), textos secundarios `#ababab`, selección `#3d3d3d` y acento el azul del logo `#519afd`.
  - xlr8 Light como contraparte: superficies blancas, texto negro, secundario `#545454`, bordes `#e0e0e0`.
- **Paneles laterales** (`src/ui/dock.rs`, nuevo): Sessions, Files y Changes son paneles acoplados a la izquierda o a la derecha; varios a la vez, uno junto al otro. Cabecera con título, mover de lado, flotar (Files y Changes), cerrar y su campo de búsqueda. Cada uno guarda su ancho (se redimensiona por su borde interior). Juntos ocupan como mucho el 70 % de la ventana. Lado, ancho y estado se guardan en `session.json` (`layout.dock`).
- **Sessions a toda la altura** a la izquierda; la línea de estado (shell, carpeta, rama) pasa bajo la terminal, entre los paneles, sin superficie ni borde, con icono de carpeta y el logo del shell.
- **Barra superior** (`src/ui/topbar.rs`): Sessions, Files, Changes (con el número de archivos cambiados), Stats, Browser (con el número de servidores locales) y, aparte, Settings; cada botón seleccionado mientras su panel o vista está abierto y con su atajo en el tooltip. Desaparecen el botón de sidebar y el selector de secciones.
- **`+`** (Sessions y pestañas superiores) abre siempre el menú de perfiles con sus logos; se quita el botón `▾` partido. `Ctrl+Shift+T` sigue abriendo el perfil por defecto.
- **Logos oficiales** (`src/ui/brands.rs`, `scripts/brands.py`, `scripts/brands-render.mjs`): el arte propio de cada herramienta, a color (biblioteca svgl, `assets/brands/svg/`), empaquetado en capas de color de 128 px con variante para fondo oscuro y claro y dibujado por el atlas de glifos. Logos nuevos: Codex, Cursor, Amp y Qwen. Las sesiones muestran el logo solo (sin disco ni anillo) a 20 px; el menú de perfiles y la línea de estado muestran el logo del shell.
- **Vista de Stats** (`src/ui/stats_panel.rs`): deja de ser un diálogo y ocupa el lugar de la terminal entre los paneles, con una columna de navegación y cinco páginas: Overview, Commands, AI usage, Models y Tasks. Cada tile, día del heatmap, barra y fila muestra detalles al pasar el ratón. `Tab`/`Shift+Tab` cambian de página; `Esc` o su botón la cierran.
- **Tareas de IA** (`src/history/ai_usage.rs`): una tarea es un prompt que una persona envía a un agente (Claude Code: prompts de usuario de texto; Codex: `user_message`; Gemini CLI: mensajes `user`; OpenCode: mensajes `user`). Se cuentan por agente y día, con tokens, coste y tiempo por tarea. `ai_usage.json` pasa a la versión 2.
- **`paste_or_literal`** (`Ctrl+V` en Windows y Linux, `src/clipboard.rs`): pega texto en la terminal, el editor y todo campo; sin texto en el portapapeles (una imagen) envía `^V` al programa. Reintentos cuando otro programa tiene el portapapeles abierto.
- **Hover en color:** botones e iconos pasan a `accent` sobre un tinte más fuerte (hover 10 %, pulsado 16 %).
- **Logo nuevo** (`scripts/logo.py` desde `assets/logo/xlr8-source.png`): el prompt pixelado `>_` (chevron azul, guion bajo claro) sobre un tile negro redondeado; `xlr8.svg`, `xlr8-mark.svg`, PNG de 16 a 1024 px, `.ico`, `.icns`, icono de ventana y marca de la interfaz, recursos web (`assets/logo/web/`) y sociales (`assets/logo/social/`).
- **Documentación:** `docs/design.md`, `docs/configuration.md`, `docs/sessions.md`, `docs/shortcuts.md`, `docs/themes.md`, `README.md`.

## Modelo de datos

### `session.json` (`src/restore/model.rs`)

`LayoutSnapshot` gana `dock` (con `#[serde(default)]`): un `DockPanel { section, side, open, width }` por panel. Un archivo anterior sin `dock` conserva su sidebar (se traduce a Sessions abierto a la izquierda con su ancho).

### `ai_usage.json` (`src/history/ai_usage.rs`)

Versión 2: por agente y día, `tasks`, tokens por tipo, coste y segundos activos. Un archivo de versión 1 se relee desde los logs de los agentes y conserva los días y modelos cuyos logs ya no existen.

### Logos (`assets/brands/*.bin`)

Un `.bin` por herramienta con sus capas de color a 128 px (variante oscura y clara), generado por `scripts/brands.py`; `src/ui/brands.rs` los incrusta con `include_bytes!` y los sube al atlas una vez.

## Plan de implementación

1. Temas Dark y Light nuevos y tokens de hover (`src/ui/design.rs`, `src/renderer/palette.rs`).
2. `src/ui/dock.rs`: modelo de paneles, reparto de ancho, redimensionado y persistencia en `layout.dock`.
3. Barra superior de navegación y retirada del selector de secciones.
4. Línea de estado bajo la terminal con el logo del shell.
5. Pipeline de logos (`scripts/brands.py`), capas de color en el atlas y logos nuevos.
6. Vista de Stats a pantalla completa con sus cinco páginas y tooltips.
7. Métrica de tareas de IA y `ai_usage.json` versión 2 con migración.
8. `paste_or_literal` y reintentos del portapapeles.
9. Logo nuevo y sus recursos.
10. Documentación y cierre de release.

## Criterios de aceptación

- [x] xlr8 Dark y Light usan exactamente los colores del alcance.
- [x] Sessions, Files y Changes se abren desde la barra superior, varios a la vez, a la izquierda o a la derecha; su lado, ancho y estado sobreviven a un reinicio.
- [x] Los paneles juntos nunca pasan del 70 % de la ventana.
- [x] Un `session.json` de v0.15 abre con su sidebar.
- [x] Las sesiones y el menú de perfiles muestran el logo oficial a color de cada herramienta, en tema oscuro y claro.
- [x] Stats ocupa el lugar de la terminal; `Tab`/`Shift+Tab` cambian de página y `Esc` la cierra.
- [x] Los prompts enviados a Claude Code, Codex, Gemini CLI y OpenCode cuentan como tareas; un `ai_usage.json` versión 1 se migra sin perder días.
- [x] `Ctrl+V` pega texto; con una imagen en el portapapeles el programa recibe `^V`.
- [x] fmt, clippy, tests y build de release pasan en Windows y Ubuntu.

## Desviaciones aprobadas

- La disposición de los paneles no tiene clave en `config.json` ni página en Settings (anotado en `docs/ROADMAP.md`).
- WSL, Zsh y Fish siguen con el icono genérico (sin logo oficial).
- Spec escrita después de la implementación: el trabajo se publicó como v0.16.0 sin spec y se documentó aquí al cerrar v0.17.0.

## Decisiones

- **Sí:** logos rasterizados a capas de color en el atlas de glifos. Reutiliza el pipeline de texto de la UI: sin texturas ni pipeline nuevos y sin coste por frame.
- **No:** dibujar SVG en tiempo de ejecución. Añade una dependencia pesada y coste de rasterizado.
- **Sí:** Stats como vista en el lugar de la terminal. Un modal no tenía sitio para cinco páginas de gráficos.
- **Sí:** contar tareas a partir de los logs que cada agente ya escribe. Sin hooks ni integración con los agentes.

## Riesgos

| Riesgo | Mitigación |
| --- | --- |
| Formatos de log de los agentes cambian | Lectura tolerante: los eventos desconocidos se ignoran. |
| Licencias de los logos | Se usan las marcas solo para identificar la herramienta, desde svgl; se citan en `assets/brands/`. |

## Fuera de alcance

- Configurar la disposición de los paneles desde `config.json` o Settings.
- Logos para WSL, Zsh y Fish.
