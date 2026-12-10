# Plan de specs de xlr8

Este documento es el plan maestro para llevar xlr8 desde el MVP (SPEC 01) hasta `v1.0.0`.
Por cada spec hay una ficha (versión, dependencias, alcance) y el **prompt completo** que se pega en `/spec` para generarla.

El estado de cada spec se sigue en [`ROADMAP.md`](ROADMAP.md). Este archivo describe **qué** construir y **por qué**.

---

## Visión

Una terminal propia, de código abierto, **todo en uno, bonita, personalizable y, sobre todo, rápida**:

- Todo lo que hace una terminal convencional (shells, colores, TUIs, scrollback, selección, portapapeles, ratón).
- Una interfaz más representativa que la de una terminal clásica, al estilo de Warp **sin copiarla**: bloques por comando, un editor de entrada propio, pestañas y menú lateral, iconos, barra de búsqueda.
- Pensada para el día a día de desarrollo y para trabajar con IA (Claude Code, Codex CLI…): git visible, explorador de archivos, visor de código con diff, y un botón para abrir el `localhost` en el navegador.
- Configurable por completo con `config.json` (preferencias) y `theme.json` (temas), compartibles y aplicados en caliente.
- Funciona en **Windows, Linux y macOS**.

## Principios (aplican a todas las specs)

1. **Velocidad ante todo.** Si una opción de diseño empeora la latencia, el throughput, el arranque o la memoria, se elige la más rápida y se documenta por qué. La CPU en reposo es cero: redibujar solo cuando algo cambia.
2. **Multiplataforma.** Cada spec debe compilar y funcionar en Windows, Linux y macOS. El código específico de un SO va tras `cfg` y siempre tiene una alternativa.
3. **Sin base de datos.** Todo vive en memoria mientras corre el programa y se persiste como archivos JSON en los directorios de la plataforma (`config.json`, `themes/*.json`, `session.json`, `history.json`, `stats.json`). Todo es exportable y migrable copiando o descargando un `.json`.
4. **Nada bloquea el hilo de UI.** El I/O de PTY, git, disco y red va en hilos propios.
5. **UI propia sobre `wgpu`.** No se usan frameworks de UI (egui, iced): todo se dibuja en la misma pasada de GPU.
6. **Spec-driven en `main`.** Sin ramas ni PRs. Cada spec cierra como una release.

## Decisiones de producto ya cerradas

| Tema | Decisión |
| ---- | -------- |
| Línea de comandos | **Editor de entrada propio** (estilo Warp): multilínea, selección y autocompletado. Mientras un comando corre, o dentro de una TUI, la entrada va directa al PTY. |
| Panel de código | **Editor ligero multipestaña + diff de git** con resaltado incremental, ayudas locales y guardado atómico (desde SPEC 18; en SPEC 13 era solo lectura). Para flujos pesados o LSP: «Abrir en VS Code / editor detectado». |
| Navegador | Botón y atajo que abren el navegador del sistema en el `localhost:PUERTO` detectado. Sin webview embebido, sin MCP. |
| Versionado | SPEC 01 = `v0.2.0`. Cada spec suma una minor (`v0.3.0`, `v0.4.0`…); los fixes suben el patch; la última spec publica `v1.0.0`. |
| Archivos | `config.json` = preferencias (fuentes, tamaños, atajos, comportamiento). `themes/<nombre>.json` = solo colores y estilo del tema. |

## Mapa de specs

| Spec | Nombre | Versión | Depende de |
| ---- | ------ | ------- | ---------- |
| 01 | MVP: una pestaña con el shell por defecto | v0.2.0 ✅ | — |
| 02 | Motor de render GPU de alto rendimiento | v0.3.0 | 01 |
| 03 | Interacción completa de terminal | v0.4.0 | 02 |
| 04 | Configuración JSON y temas | v0.5.0 | 02 |
| 05 | Integración con shells y perfiles | v0.6.0 | 03 |
| 06 | Toolkit de UI, barra superior y estado de git | v0.7.0 | 04, 05 |
| 07 | Pestañas, menú lateral, atajos y paleta de comandos | v0.8.0 | 06 |
| 08 | Bloques y editor de entrada propio | v0.9.0 | 05, 07 |
| 09 | Historial inteligente, autocompletado y estadísticas | v0.10.0 | 08 |
| 10 | Centro de configuración | v0.11.0 | 04, 08 |
| 11 | Caracteres de dibujo propios y calidad de render | v0.12.0 | 02, 04, 06, 10 |
| 12 | Sistema de diseño y pulido visual | v0.13.0 | 06–11 |
| 13 | Explorador de archivos, visor de código y diff | v0.14.0 | 06, 07, 12 |
| 14 | Sesiones persistentes, cierre seguro, navegador y notificaciones | v0.15.0 | 08, 09 |
| 15 | Rediseño visual, paneles laterales y vista de Stats | v0.16.0 | 09, 12, 13, 14 |
| 16 | Mosaico de terminales, grupos y panel de herramientas | v0.17.0 | 13, 14, 15 |
| 17 | Control de versiones integrado | v0.18.0 | 06, 10, 13, 16 |
| 18 | Editor de código, explorador completo, tema Vercel Docs e iconos | v0.20.0 | 04, 10, 13, 14, 16 |
| 19 | Validación sintáctica y linters CLI (diagnósticos en el editor) | v0.22.0 | 18 |
| 20 | Optimización de rendimiento, consumo de recursos y autocompletado `Tab` | v0.21.0 | 02, 08, 09, 13, 18 |
| 21 | Release 1.0 multiplataforma | v1.0.0 | todas |

## Cómo usar este archivo

1. Copia el bloque **Prompt** de la spec siguiente y ejecútalo con `/spec`.
2. Responde las preguntas de la skill si las hace, revisa la spec y márcala `Aprobado`.
3. `/spec-impl NN`. El último paso cierra la release (ver abajo).
4. Commit, tag `vX.Y.Z` y push.

### Definición de terminado (todas las specs)

- Los criterios de aceptación se verifican. `cargo fmt --check`, `clippy -D warnings`, `cargo test` y `cargo build --release` pasan, y el CI pasa en Windows, Linux y macOS.
- `Cargo.toml` lleva la versión objetivo de la spec.
- `CHANGELOG.md` tiene la sección `## [X.Y.Z] - fecha` (Added / Changed / Fixed / Removed / Performance) y los enlaces de comparación.
- `README.md` (estado y funcionalidades), `docs/ROADMAP.md` y la documentación de usuario que la spec toque están actualizados.
- La spec queda en `Implementado`, con las desviaciones aprobadas registradas.
- Ninguna regresión de rendimiento contra los benchmarks de SPEC 02.

---

## SPEC 02 — Motor de render GPU de alto rendimiento

- **Versión:** v0.3.0 · **Depende de:** 01
- **Por qué:** el MVP re-modela con `glyphon` cada fila en cada frame. Eso no escala a salidas grandes ni a una UI rica. Todas las specs siguientes dibujan sobre este motor, así que va primero.
- **Resumen:** renderer propio de celdas con atlas de glifos e instancing, colores y atributos completos, daño por línea, DPI, padding, benchmarks y macOS en CI.

**Prompt:**

```text
SPEC 02 de xlr8 — Motor de render GPU de alto rendimiento. Versión objetivo v0.3.0. Depende de SPEC 01.

Contexto: xlr8 es una terminal en Rust (winit + wgpu 25 + glyphon 0.9 + alacritty_terminal + portable-pty, MSRV 1.85) cuya prioridad número uno es la velocidad. El MVP (SPEC 01) dibuja la grid creando un glyphon::Buffer por fila y re-modelándolo en cada frame, con solo 16 colores de primer plano. Esta spec reemplaza ese camino por un renderer de grid propio, pensado para la latencia y el throughput, que será la base de toda la UI futura.

Objetivo: dibujar la grid de la terminal con un renderer de celdas propio (atlas de glifos + quads instanciados), con color y atributos completos y repintado solo de lo que cambia.

Alcance:
- Renderer de celdas: atlas de glifos en GPU (rasterizado con swash/cosmic-text, cacheado por glifo+estilo+tamaño) y dos pasadas instanciadas: fondos de celda y glifos. Posicionado en grid monoespaciada exacta: nunca depender del avance del shaping para la columna.
- Color completo: 16 ANSI + 256 indexados + truecolor, en primer plano y en fondo. Atributos: bold, italic, bold-italic, dim, underline (simple, doble, curly, dotted, dashed, con color propio), strikethrough, inverse, hidden.
- Daño por línea usando el damage tracking de alacritty_terminal: solo se reconstruyen las instancias de las líneas cambiadas. Sin cambios, no hay redraw.
- Cursor: bloque, beam y underline según DECSCUSR; bloque hueco cuando la ventana pierde el foco; parpadeo opcional que no despierte la GPU fuera del intervalo.
- Fallback de fuentes (CJK, símbolos, Nerd Font si está instalada) y emoji monocromo. Los caracteres anchos ocupan 2 celdas.
- Soporte de ScaleFactorChanged (cambio de DPI o de monitor) y padding interno configurable por constante (la configuración llega en SPEC 04).
- Present mode de baja latencia: evaluar Mailbox/Immediate frente a Fifo y desired_maximum_frame_latency=1, con fallback seguro.
- Benchmarks reproducibles: throughput (volcar un archivo de 100 MB), frame time medio y p99 en un log, y un modo --bench. Documentar los resultados en docs/PERFORMANCE.md y compararlos con Windows Terminal y Alacritty si es posible.
- CI: añadir macos-latest a la matriz.
- glyphon queda solo para texto de UI futuro; la grid no lo usa.

Fuera de alcance: scrollback y selección (SPEC 03), config y temas (SPEC 04: la paleta sigue fija en código), ligaduras, emoji a color.

Rendimiento (criterios de aceptación cuantificables):
- CPU 0 % en reposo.
- `cat` de 100 MB sin bloquear la UI, con un throughput comparable al de Alacritty.
- Frame time p99 < 8 ms con la grid llena en release.
- Teclear un carácter repinta solo la línea afectada.

Debe funcionar en Windows, Linux (X11 y Wayland) y macOS. Al cerrar la spec: versión 0.3.0 en Cargo.toml, CHANGELOG, README y ROADMAP.
```

---

## SPEC 03 — Interacción completa de terminal

- **Versión:** v0.4.0 · **Depende de:** 02
- **Por qué:** sin scrollback, selección, ratón ni teclado completo no es una terminal usable, y las TUIs de IA (Claude Code, Codex) lo necesitan todo.
- **Resumen:** scrollback, selección, portapapeles, ratón, teclado completo con protocolo kitty, pegado, enlaces, búsqueda en el output y título de ventana.

**Prompt:**

```text
SPEC 03 de xlr8 — Interacción completa de terminal. Versión objetivo v0.4.0. Depende de SPEC 02 (renderer de celdas propio).

Contexto: xlr8 es una terminal en Rust centrada en la velocidad que debe ejecutar bien cualquier TUI, en especial herramientas de IA como Claude Code y Codex CLI, además de vim, htop, less, etc. Hoy solo tiene teclado básico (texto, Enter, Backspace, Tab, Esc, flechas, Home/End, Ctrl+letra), sin scrollback ni selección.

Objetivo: tener todas las interacciones estándar de una terminal moderna.

Alcance:
- Scrollback: rueda del ratón (con aceleración), Shift+PgUp/PgDn, Shift+Home/End, scrollbar fina que aparece al desplazarse; volver al fondo al teclear. El tamaño del scrollback es una constante (se configura en SPEC 04).
- Selección: arrastrar; doble clic selecciona palabra (separadores configurables después); triple clic, línea; Alt+arrastrar, bloque; Shift+clic extiende. Resaltado con el renderer de SPEC 02.
- Portapapeles (crate arboard): en Windows/Linux, Ctrl+Shift+C/V; en macOS, Cmd+C/V. Ctrl+C con una selección activa copia; sin selección envía ^C. Clic derecho pega si no hay selección. Bracketed paste. Aviso al pegar texto multilínea fuera de bracketed paste (desactivable más adelante).
- Ratón para TUIs: reportes X10, normal, button, any-motion y SGR 1006 según los modos que pida la aplicación; Shift fuerza la selección local.
- Teclado completo: F1–F12, PgUp/PgDn, Insert/Delete, Alt como Meta (prefijo ESC), modificadores en flechas y teclas de edición al estilo xterm (CSI 1;5A…), Shift+Tab, Ctrl+Space, Ctrl+Backspace, keypad. Protocolo de teclado kitty (CSI u) cuando la aplicación lo activa, necesario para que Shift+Enter funcione en Claude Code. Mantener el manejo de AltGr de SPEC 01.
- Foco: eventos de foco (modo 1004) y cursor hueco sin foco.
- Enlaces: URLs detectadas y OSC 8 se subrayan al pasar el ratón con Ctrl (Cmd en macOS) y se abren con clic en el navegador por defecto.
- Búsqueda en el output: barra de búsqueda con Ctrl+Shift+F (Cmd+F en macOS) sobre la grid y el scrollback; resaltar coincidencias, siguiente/anterior, mayúsculas sí/no, regex opcional (RegexSearch de alacritty_terminal).
- Título de ventana desde OSC 0/2. Bell visual: un flash breve que no deja un redraw continuo.

Fuera de alcance: atajos configurables y config.json (SPEC 04), pestañas (SPEC 07), bloques (SPEC 08).

Criterios a cubrir: vim, htop/btm, less y Claude Code funcionan con ratón y teclado, incluido Shift+Enter en Claude Code; copiar y pegar funcionan en los 3 SO; la búsqueda encuentra texto en 10 000 líneas de scrollback en menos de 50 ms; tests unitarios del encoder de teclado (modificadores y kitty) y del encoder de ratón SGR.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.4.0, CHANGELOG, README y ROADMAP.
```

---

## SPEC 04 — Configuración JSON y temas

- **Versión:** v0.5.0 · **Depende de:** 02
- **Por qué:** todo lo visual y los atajos deben salir de archivos compartibles que se apliquen solos al guardarlos. Las specs de UI posteriores leen de aquí.
- **Resumen:** `config.json` y `themes/*.json` con esquema versionado, recarga en caliente, temas incluidos, y exportación/importación en un único `.json`.

**Prompt:**

```text
SPEC 04 de xlr8 — Configuración JSON y temas. Versión objetivo v0.5.0. Depende de SPEC 02.

Contexto: xlr8 es una terminal en Rust, rápida y personalizable, sin base de datos: todo se persiste como JSON. Hoy la fuente (monospace 15 px), los colores (fondo #0d1117 y una paleta fija) y los atajos están en código. El usuario quiere separar preferencias y temas, compartirlos fácilmente y que los cambios se apliquen solos.

Objetivo: cargar las preferencias desde config.json y los temas desde archivos theme.json, aplicarlos en caliente y permitir exportarlos e importarlos como un único .json.

Alcance:
- Rutas: el directorio de configuración de la plataforma (Windows %APPDATA%\xlr8, Linux $XDG_CONFIG_HOME/xlr8, macOS ~/.config/xlr8 o Application Support: decidir y justificar), y un directorio de datos aparte para session/history/stats (lo usan specs futuras).
- config.json (preferencias): `"version"` de esquema, fuente (familia, tamaño, line-height, pesos para bold), escala de la interfaz, padding, cursor (forma, parpadeo), tamaño del scrollback, tema activo (nombre), perfil de shell por defecto (lo usa SPEC 05), comportamiento (copiar al seleccionar, aviso al pegar multilínea), y un mapa de atajos acción → combinación, con los defaults de SPEC 03 y valores por plataforma.
- themes/<nombre>.json (solo tema): name, author, variante dark/light, 16 ANSI, primer plano, fondo, cursor, selección, y tokens de UI para las specs siguientes (superficie, superficie elevada, borde, acento, texto atenuado, éxito/error/aviso, git añadido/borrado). Temas incluidos en el binario: "xlr8 Dark" (el actual, por defecto) y "xlr8 Light", más algunos populares con licencia compatible (verificar la licencia de cada uno).
- Esquema: tipos serde con defaults; claves desconocidas o inválidas se ignoran con un aviso en lugar de romper. JSON Schema generado (schemars) y referenciado con "$schema" para autocompletado en editores. Migración por versión de esquema.
- Recarga en caliente: un watcher (crate notify) en su propio hilo, con debounce. Un JSON inválido mantiene la última configuración válida y muestra el error (en el log ahora; como toast cuando exista la UI).
- Exportar/importar: función que genera un único xlr8-settings.json (config + temas personalizados) y otra que lo importa con validación. Por ahora se invocan con flags de CLI (--export-settings <ruta>, --import-settings <ruta>); el botón llega en SPEC 10.
- Aplicar sin reiniciar: cambiar la fuente o su tamaño recalcula las métricas de celda y redimensiona el PTY; cambiar el tema repinta.
- docs/configuration.md y docs/themes.md, con el formato y ejemplos.

Fuera de alcance: la UI de ajustes (SPEC 10), los perfiles de shell detectados (SPEC 05), las acciones de pestañas (SPEC 07).

Rendimiento: leer y aplicar la configuración no bloquea el hilo de UI; el arranque sin config.json no crece más de 5 ms; la recarga se aplica en menos de 100 ms tras guardar.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.5.0, CHANGELOG, README y ROADMAP.
```

---

## SPEC 05 — Integración con shells y perfiles

- **Versión:** v0.6.0 · **Depende de:** 03
- **Por qué:** los bloques, el autocompletado que solo guarda comandos exitosos, el estado de git, la persistencia y el explorador de archivos necesitan saber dónde empieza cada comando, su código de salida y el directorio actual.
- **Resumen:** scripts de integración (OSC 133 y OSC 7) para pwsh, bash, zsh y fish, el modelo de "registro de comando", y la detección de perfiles en los tres SO.

**Prompt:**

```text
SPEC 05 de xlr8 — Integración con shells y perfiles. Versión objetivo v0.6.0. Depende de SPEC 03.

Contexto: xlr8 es una terminal rápida y multiplataforma que va a tener bloques por comando, autocompletado basado solo en comandos exitosos, estado de git y sesiones persistentes. Para todo eso necesita que el shell marque los límites de cada comando. Hoy solo lanza el shell por defecto, sin integración, y alacritty_terminal ignora los OSC desconocidos.

Objetivo: saber en todo momento el prompt, el comando, la salida, el código de salida y el cwd de cada comando, y permitir elegir entre los shells instalados.

Alcance:
- Scripts de integración incluidos en el binario (include_str!), escritos al directorio de datos e inyectados al lanzar el shell sin tocar los dotfiles del usuario: pwsh/powershell (-NoExit -Command con dot-source, respetando su $PROFILE y PSReadLine), bash (--rcfile que primero carga ~/.bashrc), zsh (truco de ZDOTDIR que carga el .zshrc real) y fish (--init-command). Emiten OSC 133 A/B/C/D;exit, OSC 7 con el cwd y una marca con el texto del comando (al estilo de OSC 633;E).
- Parser de marcas en el hilo lector: escanear los bytes antes o junto al Processor de vte sin copias extra; anotar la línea absoluta de la grid en cada marca. Robusto ante marcas partidas entre lecturas.
- Modelo CommandRecord: id, texto del comando, cwd, inicio, fin, duración, código de salida, rango de líneas (prompt/entrada/salida) y estado (corriendo, ok, error, interrumpido). Vive en la sesión, en memoria.
- Modo clásico: si el shell no tiene integración (cmd.exe, shells desconocidos) todo funciona como hoy, sin registros.
- Perfiles: detección automática de pwsh, Windows PowerShell, cmd, Git Bash, distribuciones WSL (wsl -l -q) en Windows; $SHELL, bash, zsh, fish y nu en Unix. En macOS, shell de login (-l). Perfiles personalizados en config.json (comando, args, env, cwd inicial, icono, nombre). El perfil por defecto sale de config.json.
- El cwd actual queda expuesto para specs siguientes (pestañas nuevas en el mismo cwd, git, explorador).
- Verificación del PTY en Linux y macOS (señales, resize, salida del shell, procesos huérfanos).
- docs/shell-integration.md.

Fuera de alcance: dibujar los bloques (SPEC 08), la UI para elegir perfil (SPEC 07: aquí basta con config y un flag --profile).

Criterios: en pwsh, bash, zsh y fish cada comando produce un CommandRecord con el exit code correcto (tests de integración que lanzan el shell real si está disponible); el cwd se actualiza tras `cd`; los dotfiles del usuario no se modifican; el overhead de la integración es menor a 5 ms por prompt.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.6.0, CHANGELOG, README y ROADMAP.
```

---

## SPEC 06 — Toolkit de UI, barra superior y estado de git

- **Versión:** v0.7.0 · **Depende de:** 04, 05
- **Por qué:** pestañas, menú lateral, bloques, ajustes y explorador necesitan primitivas de UI propias, rápidas y temables. Es el momento en que xlr8 deja de verse como un PowerShell.
- **Resumen:** primitivas de UI sobre `wgpu` (rects redondeados, bordes, sombras, texto, iconos, hit-testing), la barra superior y la barra de estado con cwd, perfil, rama de git y líneas +/-.

**Prompt:**

```text
SPEC 06 de xlr8 — Toolkit de UI, barra superior y estado de git. Versión objetivo v0.7.0. Depende de SPEC 04 (tokens de tema) y SPEC 05 (cwd y CommandRecord).

Contexto: xlr8 quiere una interfaz más representativa que la de una terminal clásica, al estilo de Warp pero sin copiarla, sin sacrificar velocidad. No se usan frameworks de UI (egui, iced): todo se dibuja con wgpu en la misma pasada. Ya existe un pipeline de rectángulo sólido (el del cursor) y glyphon para texto.

Objetivo: crear el toolkit de UI propio y el "cromo" de la ventana: la barra superior y la barra de estado con información de git.

Alcance:
- Primitivas instanciadas: rectángulos con esquinas redondeadas, borde y sombra suave (SDF en un solo pipeline), líneas/separadores, texto de UI con glyphon (buffers cacheados, solo re-modelar al cambiar), iconos con una fuente de iconos embebida (p. ej. Lucide; verificar la licencia y subsetear para reducir peso), imágenes pequeñas opcionales.
- Layout simple (filas, columnas, padding, gap, alineación) sin un motor pesado; hit-testing; estados hover, pressed y focus; tooltips; cambio de icono del cursor del ratón. Todo con los tokens del tema de SPEC 04 y la escala de interfaz de config.json.
- Animaciones mínimas (hover, aparición de paneles) con redraw solo mientras animan.
- Barra superior: título o cwd, y espacio para botones de acción (archivos, navegador, ajustes) que se activan en specs posteriores; en macOS, integración con la barra de título transparente.
- Barra de estado: cwd abreviado, icono del perfil o shell, rama de git con icono, ahead/behind, marca de cambios sin commitear, y líneas añadidas/borradas (+N −M) del working tree frente a HEAD. Se oculta fuera de un repo.
- Git en un hilo de trabajo que ejecuta el CLI de git (decidir entre CLI y gix por velocidad, tamaño y compatibilidad, y justificarlo), con debounce, disparado al terminar cada comando (OSC 133 D), al cambiar el cwd y al recuperar el foco. Sin polling continuo.
- Notificaciones tipo toast reutilizables (las usan los errores de config de SPEC 04).

Fuera de alcance: pestañas y menú lateral (SPEC 07), bloques (SPEC 08), paneles de archivos y código (SPEC 13).

Criterios: la UI sigue el tema y la escala en caliente; el estado de git es correcto tras commits, cambios y cambio de rama; obtener el estado de git nunca bloquea el render; el frame time p99 sigue dentro del presupuesto de SPEC 02.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.7.0, CHANGELOG, README (con capturas) y ROADMAP.
```

---

## SPEC 07 — Pestañas, menú lateral, atajos y paleta de comandos

- **Versión:** v0.8.0 · **Depende de:** 06
- **Por qué:** trabajar con varias sesiones (la IA en una, el servidor en otra) y navegar con atajos es el núcleo del uso diario.
- **Resumen:** varias sesiones, barra de pestañas, menú lateral, modo "ambos" por defecto, atajos y paleta de comandos.

**Prompt:**

```text
SPEC 07 de xlr8 — Pestañas, menú lateral, atajos y paleta de comandos. Versión objetivo v0.8.0. Depende de SPEC 06 (toolkit de UI).

Contexto: xlr8 tiene una sola sesión por ventana. El usuario quiere pestañas, un menú lateral o ambos, a su elección, y atajos para todo. El modo por defecto es "ambos": con el menú lateral abierto se ocultan las pestañas; al cerrarlo aparecen las pestañas arriba.

Objetivo: gestionar varias sesiones de terminal en una ventana, con pestañas, menú lateral, atajos configurables y una paleta de comandos.

Alcance:
- Multi-sesión: cada pestaña tiene su propio PTY, Term e hilos. Las pestañas en segundo plano no se repintan, pero siguen procesando la salida. Crear una pestaña no bloquea la UI.
- Barra de pestañas: icono del perfil, título (proceso o cwd, renombrable con doble clic), indicador de actividad o de comando terminado en segundo plano, botón de cerrar, cerrar con clic central, reordenar arrastrando, desbordamiento con scroll, y botón "+" con menú de perfiles (los de SPEC 05).
- Menú lateral: la lista de sesiones como pestañas verticales, con icono, título, cwd y rama de git, y secciones extensibles (archivos en SPEC 13). Redimensionable y colapsable.
- Modos de layout en config.json: "tabs", "sidebar" o "both" (por defecto, con el comportamiento descrito arriba), con transición suave.
- Atajos por defecto (Ctrl+Shift en Windows/Linux para no chocar con el shell; Cmd en macOS), redefinibles en config.json: nueva pestaña, nueva pestaña con perfil, cerrar, siguiente/anterior, ir a la 1–9, renombrar, mostrar/ocultar menú lateral, abrir la paleta, buscar (SPEC 03), y atajos reservados para archivos, navegador y editor (se activan en SPEC 13 y 14). Detectar conflictos de atajos.
- Paleta de comandos (Ctrl+Shift+P / Cmd+Shift+P): búsqueda difusa sobre acciones, pestañas abiertas, perfiles y temas. Cada acción muestra su atajo.
- Nueva pestaña en el cwd de la pestaña activa (gracias a OSC 7).
- Cerrar la última pestaña cierra la ventana.

Fuera de alcance: splits o paneles dentro de una pestaña (idea futura), persistir pestañas al cerrar (SPEC 14).

Criterios: 20 pestañas abiertas sin impacto perceptible en la latencia de la pestaña activa; los tres modos de layout funcionan como se describe; todos los atajos se pueden redefinir desde config.json; tests de resolución de atajos y conflictos.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.8.0, CHANGELOG, README, ROADMAP y docs/shortcuts.md.
```

---

## SPEC 08 — Bloques y editor de entrada propio

- **Versión:** v0.9.0 · **Depende de:** 05, 07
- **Por qué:** es la seña de identidad de la interfaz. Cada comando es un bloque con su salida, y la línea donde se escribe es un editor real con salto de línea.
- **Resumen:** bloques construidos sobre los CommandRecord, un editor de entrada fijo abajo, y el paso a modo directo mientras corre un comando o una TUI.

**Prompt:**

```text
SPEC 08 de xlr8 — Bloques y editor de entrada propio. Versión objetivo v0.9.0. Depende de SPEC 05 (OSC 133 y CommandRecord) y SPEC 07 (layout multi-sesión).

Contexto: xlr8 quiere una UI de terminal distinta a la convencional, al estilo de Warp sin copiarla. Ya existen CommandRecords con rangos de líneas, exit codes, cwd y duración. Decisión de producto cerrada: la línea de comandos la controla un editor propio de xlr8, no PSReadLine ni readline. Mientras un comando corre, o dentro de una TUI (Claude Code, Codex, vim), la entrada va directa al PTY.

Objetivo: mostrar la salida agrupada en bloques por comando y escribir los comandos en un editor propio, multilínea, fijo en la parte inferior.

Alcance:
- Bloques: cada CommandRecord se dibuja como un bloque con una cabecera (cwd, rama de git, hora, duración, insignia de exit code en verde o rojo), el comando y la salida. Separación visual con los tokens del tema. El bloque seleccionado se resalta. Acciones: copiar comando, copiar salida, volver a ejecutar, colapsar/expandir. Ctrl+↑/↓ navega entre bloques. La cabecera queda fija (sticky) en salidas largas.
- Los bloques son vistas sobre la grid y el scrollback de alacritty_terminal (rangos de líneas absolutas), sin copiar la salida. Manejar el desalojo del scrollback: un bloque truncado muestra un aviso.
- Ocultar el prompt y el eco del shell (las regiones entre las marcas A–B y B–C): xlr8 dibuja su propio prompt. Evaluar si el script de integración debe dejar un prompt mínimo.
- Editor de entrada: multilínea (Shift+Enter inserta un salto de línea y Enter ejecuta; con una opción para invertirlo), movimiento por palabra, selección con ratón y teclado, portapapeles, deshacer/rehacer, Home/End, historial con ↑/↓ cuando el cursor está en la primera o última línea, y coloreado básico (comando existente o no, strings, flags). Al ejecutar se escribe el comando en el PTY (bracketed paste si es multilínea).
- Modo directo: entre las marcas C y D (comando corriendo), con pantalla alternativa o si la aplicación pide el ratón o el protocolo kitty, el editor se oculta o se atenúa y todas las teclas van al PTY. Ctrl+C va al proceso.
- Modo clásico intacto para shells sin integración.
- Base para SPEC 09: un punto de extensión para sugerencias (ghost text y popup) en el editor.

Fuera de alcance: el autocompletado y el historial inteligente (SPEC 09), persistir bloques (SPEC 14).

Criterios: comandos y salidas se agrupan correctamente en pwsh, bash, zsh y fish; Claude Code, Codex CLI, vim y htop funcionan en modo directo sin regresiones; teclear en el editor mantiene la latencia de SPEC 02; un bloque de 100 000 líneas hace scroll fluido.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.9.0, CHANGELOG, README (con GIF) y ROADMAP.
```

---

## SPEC 09 — Historial inteligente, autocompletado y estadísticas

- **Versión:** v0.10.0 · **Depende de:** 08
- **Por qué:** el usuario quiere que xlr8 recuerde lo que escribe y sugiera, pero solo comandos que funcionaron, y ver estadísticas de uso, todo en memoria y exportable.
- **Resumen:** historial de comandos exitosos con ranking por frecuencia y recencia, sugerencias en línea y en popup, búsqueda en el historial, y estadísticas persistidas en JSON.

**Prompt:**

```text
SPEC 09 de xlr8 — Historial inteligente, autocompletado y estadísticas. Versión objetivo v0.10.0. Depende de SPEC 08 (editor de entrada propio y CommandRecords).

Contexto: xlr8 tiene un editor de entrada propio y registra cada comando con su exit code. El usuario quiere un autocompletado "por memoria" que aprenda lo que escribe, pero sin guardar los comandos que fallaron o se escribieron mal. No hay base de datos: todo vive en memoria y se persiste en JSON.

Objetivo: sugerir comandos de forma inteligente a partir del historial exitoso y de otras fuentes locales, y mostrar estadísticas de uso.

Alcance:
- Historial: solo se guardan como sugeribles los comandos con exit code 0. Los fallidos o interrumpidos no se sugieren (cuentan solo en las estadísticas). Deduplicación y ranking por frecuencia y recencia, con un extra por cwd o proyecto (el repo git actual). Persistido en history.json en el directorio de datos (escritura atómica, con debounce, fuera del hilo de UI). Límite configurable. Opción para pausar o borrar el historial. Comandos con un espacio inicial no se guardan (privacidad).
- Sugerencias:
  - Ghost text en línea con el mejor candidato; → o End acepta todo, Ctrl+→ una palabra.
  - Popup con Tab, con candidatos de varios proveedores: historial, ejecutables del PATH (índice construido en segundo plano), archivos y carpetas del cwd para los argumentos, subcomandos y ramas de git, y scripts de package.json/Cargo/Makefile si existen.
  - Sin IA y sin red.
- Búsqueda en el historial (Ctrl+R): popup difuso.
- Estadísticas en memoria persistidas en stats.json: comandos ejecutados, tasa de éxito, duración media, comandos y directorios más usados, tiempo de uso por día, y comandos más lentos. Un panel de estadísticas sencillo (barras dibujadas con el toolkit de SPEC 06), accesible desde la paleta y el menú lateral.
- Todo exportable: history.json y stats.json entran en el paquete de exportación de SPEC 04.

Fuera de alcance: la UI de ajustes completa (SPEC 10), autocompletado con IA.

Rendimiento: calcular las sugerencias tarda menos de 1 ms por tecla con 50 000 entradas de historial (estructura prefijo/trie u ordenada); la indexación del PATH nunca bloquea; la escritura a disco va siempre en segundo plano.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.10.0, CHANGELOG, README y ROADMAP.
```

---

## SPEC 10 — Centro de configuración

- **Versión:** v0.11.0 · **Depende de:** 04, 08
- **Por qué:** toda la personalización debe poder hacerse sin abrir un editor externo, con una galería de temas y un apartado JSON editable.
- **Resumen:** pantalla de ajustes por categorías, galería de temas con vista previa, selector de fuentes, editor de atajos, un editor JSON integrado con validación, y exportar/importar.

**Prompt:**

```text
SPEC 10 de xlr8 — Centro de configuración. Versión objetivo v0.11.0. Depende de SPEC 04 (config.json, temas y recarga) y SPEC 08 (el widget de editor reutilizable).

Contexto: xlr8 se configura con config.json (preferencias) y themes/*.json (temas), que se aplican en caliente. El usuario quiere un menú de configuración con muchas opciones, un espacio para explorar temas, un apartado editable que muestre el JSON y se ajuste automáticamente, y la opción de descargar la configuración para migrarla o compartirla.

Objetivo: una interfaz de ajustes completa y rápida dentro de xlr8.

Alcance:
- Pantalla de ajustes (Ctrl+, / Cmd+,; también desde la paleta y la barra superior), por categorías:
  - Apariencia: tema, fuente con un selector de fuentes monoespaciadas del sistema (vía fontdb), tamaño, interlineado, escala de la interfaz, padding y cursor.
  - Terminal: scrollback, perfiles, shell por defecto y comportamiento al cerrar.
  - Layout: tabs, sidebar o both.
  - Atajos: lista buscable, redefinir pulsando la combinación, y detección de conflictos.
  - Historial y autocompletado.
  - Integraciones: editor y navegador preferidos.
  - Avanzado.
- Cada cambio escribe config.json y se aplica al instante, por el mismo camino de recarga que la edición manual.
- Galería de temas: tarjetas con vista previa en vivo (mini-terminal con la paleta), temas incluidos y de usuario, importar un theme.json desde un archivo, duplicar y editar un tema (colores en hexadecimal con selector simple), y exportar un tema para compartirlo.
- Apartado JSON: editor integrado de config.json (reutiliza el widget de SPEC 08) con resaltado JSON, validación en vivo contra el esquema, errores marcados por línea y guardado que aplica en caliente.
- Exportar/importar: botones que guardan o cargan xlr8-settings.json (config, temas, y opcionalmente historial y estadísticas) con un diálogo nativo de archivos (crate rfd). Restablecer valores por defecto. Abrir la carpeta de configuración.
- Búsqueda dentro de los ajustes.

Fuera de alcance: sincronización en la nube y una tienda online de temas.

Criterios: cualquier opción de config.json se puede cambiar desde la UI; importar un tema o un paquete en otra máquina (otro SO) reproduce la misma configuración; abrir la pantalla de ajustes tarda menos de 50 ms.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.11.0, CHANGELOG, README (con capturas) y ROADMAP.
```

---

## SPEC 11 — Caracteres de dibujo propios y calidad de render

- **Versión:** v0.12.0 · **Depende de:** 02, 04, 06, 10
- **Por qué:** los logos y mascotas de las TUIs (Claude Code, Gemini CLI, Codex…) se ven como cubos sueltos porque los caracteres de bloque salen de la fuente y dejan huecos entre celdas; el texto claro sobre oscuro engorda y los bordes de 1 px salen a media opacidad a escalas fraccionarias.
- **Resumen:** dibujo propio de box drawing, bloques, sextantes, octantes, Braille y Powerline a la medida de la celda; corrección de cobertura del texto; alineación a píxel físico de la UI; `xlr8 --bench drawing`.

Spec escrita: [`specs/11-caracteres-de-dibujo-y-calidad-de-render.md`](../specs/11-caracteres-de-dibujo-y-calidad-de-render.md). Nació de partir en dos el SPEC 11 original (pulido visual completo); el resto es SPEC 12.

---

## SPEC 12 — Sistema de diseño y pulido visual

- **Versión:** v0.13.0 · **Depende de:** 06, 07, 08, 09, 10, 11
- **Por qué:** la funcionalidad base ya está (pestañas, bloques, editor, ajustes), pero la interfaz se ve plana, apagada y poco cuidada: parece una terminal clásica con paneles encima. Antes de sumar más superficies (archivos, visor, diff) hace falta un lenguaje visual sólido que las nuevas specs hereden.
- **Resumen:** sistema de diseño (tokens de espaciado, radios, elevación, tipografía y movimiento), rediseño de todas las superficies existentes, microinteracciones y decoraciones de ventana propias. Todo dentro del presupuesto de rendimiento de SPEC 02.
- **Decisiones ya cerradas (al partir SPEC 11):** fuente de UI del sistema (sin fuente embebida); claves nuevas `ui { animations }` y `window { decorations }`, con `ui_scale` en la raíz; tokens de tema nuevos opcionales y derivados de los existentes cuando faltan, sin subir la versión del tema.

Spec escrita: [`specs/12-sistema-de-diseno-y-pulido-visual.md`](../specs/12-sistema-de-diseno-y-pulido-visual.md). Recoge el resto del SPEC 11 original (pulido visual completo).

**Decisiones tomadas al escribir la spec:**

- **Una sola spec**, con un plan de 16 pasos: las decoraciones de ventana y el rediseño de pestañas van juntos, porque las pestañas pasan a la barra de título.
- **Densidad cómoda única**, sin clave `ui.density` ni modo compacto.
- **Identidad visual:** superficies neutras derivadas del fondo; el acento solo en foco, pestaña activa, selección y chips.
- **Fuente de UI del sistema**, sin fuente embebida. Escala tipográfica `TITLE` / `BODY` / `LABEL` / `CAPTION` / `MONO`.
- **Sistema de diseño en `src/ui/design.rs`:** espaciado base 4 px, radios 4/6/10, 3 niveles de elevación, opacidades de estado y alturas de cromo. Documentado en `docs/design.md`.
- **Tokens de tema nuevos y opcionales:** `surface_overlay`, `scrim`, `shadow`, `focus`, `accent_soft` y `on_accent`. Se derivan cuando faltan y la versión del tema no sube.
- **Contraste WCAG AA (≥ 4,5:1)** en todos los temas incluidos, también los de terceros, con un test automatizado. En los de terceros solo se corrigen sus tokens `ui`; los 16 ANSI, `foreground` y `background` no se tocan.
- **Decoraciones propias** en Windows, X11 y Wayland con `window.decorations: "custom"` (por defecto) o `"native"`. Si el compositor no deja arrastrar o redimensionar, se pasa solo a las nativas. macOS mantiene la barra transparente.
- **Snap layouts de Windows 11:** una subclase de la ventana responde `HTMAXBUTTON`.
- **Movimiento:** `ui.animations` admite `"on"`, `"reduced"` y `"off"`. `ui.smooth_scroll` está activado y `ui.smooth_cursor` desactivado por defecto. La salida del PTY nunca anima el scroll.
- **Sin spinners ni animaciones en bucle** (CPU 0 % en reposo). El feedback al copiar usa un solo wakeup programado.
- **Pantalla de bienvenida:** se marca como vista en `state.json` (directorio de datos), que no se exporta.
- **Estados vacíos** con icono Lucide y mensaje, sin imágenes.
- **Una sola scrollbar** en `src/ui/widgets.rs` para la grid, los bloques y las listas.
- **Medidas nuevas:** `xlr8 --bench typing` (latencia de tecla a present) y `first_frame_ms` en el informe de `--bench`.
- **Fuera de alcance:** `ui.density`, decoraciones propias en macOS, Mica/acrylic/vibrancy, fundido cruzado al cambiar de pestaña e imágenes en estados vacíos.

---

## SPEC 13 — Explorador de archivos, visor de código y diff

- **Versión:** v0.14.0 · **Depende de:** 06, 07, 12
- **Por qué:** ver los archivos de la carpeta, leer código y revisar qué cambió (sobre todo lo que hizo una IA) sin salir de la terminal, y abrirlo en el editor cuando haga falta.
- **Resumen:** panel de archivos del cwd con estado de git, visor de código con resaltado, diff (antes/después) frente a HEAD, y "Abrir en editor" con detección de editores instalados.

**Prompt:**

```text
SPEC 13 de xlr8 — Explorador de archivos, visor de código y diff. Versión objetivo v0.14.0. Depende de SPEC 06 (toolkit, barra superior, git), SPEC 07 (menú lateral y atajos) y SPEC 12 (sistema de diseño: el panel, el visor y el diff usan sus tokens y componentes).

Contexto: xlr8 es una terminal todo en uno. El usuario quiere un icono arriba que muestre los archivos de la carpeta actual, un pequeño visor de código relacionado con git para ver el antes y el después de los cambios, y abrir la carpeta o un archivo directamente en VS Code o en cualquier editor instalado. Decisión cerrada: el visor es de solo lectura; para editar se abre el editor externo.

Objetivo: explorar, leer y revisar los cambios del código del cwd de la pestaña activa.

Alcance:
- Panel de archivos (icono en la barra superior y atajo; acoplado al menú lateral o como drawer): árbol del cwd actual con carga perezosa, respetando .gitignore (crate ignore), iconos por tipo de archivo, insignias de estado git (M/A/D/U/?), filtro por nombre, y acciones de copiar ruta, revelar en el explorador del SO, y abrir en editor. Se actualiza con un watcher acotado al directorio visible.
- Sección "Cambios": la lista de archivos modificados con +/- por archivo.
- Visor de código: solo lectura, resaltado de sintaxis (decidir entre syntect/two-face y tree-sitter por velocidad y peso, y justificarlo; resaltar solo el rango visible, con caché), números de línea, búsqueda dentro del archivo, y protección para archivos binarios o enormes.
- Diff: el working tree frente a HEAD (y lo staged frente a HEAD), en vista lado a lado e inline (conmutables), con colores del tema, navegación por hunks y resaltado intra-línea. Se calcula en un hilo de trabajo (git CLI o crate similar; justificar).
- Abrir en editor: detectar los editores instalados (VS Code, Cursor, Zed, Sublime, JetBrains, Neovim…) por PATH y por las rutas de instalación típicas de cada SO; el preferido queda en config.json. Abrir la carpeta, el archivo, y el archivo en una línea concreta.
- Atajos: mostrar/ocultar archivos, abrir el cwd en el editor, y abrir el diff de cambios.

Fuera de alcance: editar archivos dentro de xlr8, hacer stage o commit desde la UI (idea futura).

Rendimiento: abrir un repo de 50 000 archivos no bloquea la UI (carga perezosa); un archivo de 10 000 líneas se abre y hace scroll fluido; el diff de un archivo grande se calcula fuera del hilo de UI.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.14.0, CHANGELOG, README (con capturas) y ROADMAP.
```

---

## SPEC 14 — Sesiones persistentes, cierre seguro, navegador y notificaciones

- **Versión:** v0.15.0 · **Depende de:** 08, 09
- **Por qué:** que cerrar xlr8 no pierda el trabajo, que lo que esté corriendo se cancele limpiamente, y que abrir el servidor local de un proyecto (o el que levantó una IA) sea un clic.
- **Resumen:** guardar y restaurar pestañas y salida, cancelar procesos con ^C al cerrar y mostrarlo al volver, un navegador integrado (panel a la derecha o flotante, con los puertos de localhost detectados y ayudas de desarrollo), Files/Changes separables en un panel flotante, y notificaciones.
- **Reestructurada (2026-12-06):** el usuario cambió la decisión «sin navegador embebido»: el navegador vive dentro de xlr8 (ver `specs/14-…`, sección «Reestructuración»).

**Prompt:**

```text
SPEC 14 de xlr8 — Sesiones persistentes, cierre seguro, navegador y notificaciones. Versión objetivo v0.15.0. Depende de SPEC 08 (bloques) y SPEC 09 (directorio de datos y escritura en segundo plano).

Contexto: xlr8 es una terminal pensada también para trabajar con IA (Claude Code, Codex CLI). El usuario quiere que, aunque cierre el programa por completo, al volver vea sus terminales como estaban; que, si algo se estaba ejecutando, primero se cancele (como un Ctrl+C) y luego se cierre, y que al reabrir se vea como cancelado; y un botón que abra en el navegador el localhost que levantó un comando. Sin MCP ni skills: solo abrir el navegador del sistema.

Objetivo: persistir y restaurar sesiones, cerrar de forma segura, abrir los puertos locales en el navegador y notificar los eventos importantes.

Alcance:
- Snapshot de sesión en session.json (directorio de datos): la ventana (tamaño, posición, monitor), el layout (sidebar/tabs), las pestañas (perfil, título, cwd) y, por pestaña, sus bloques (metadatos y el texto de la salida hasta un límite configurable, p. ej. las últimas 5 000 líneas por pestaña, con colores). Se guarda al cerrar y periódicamente con debounce (para sobrevivir a un crash), siempre fuera del hilo de UI y con escritura atómica.
- Restaurar al abrir: relanzar cada shell en su cwd y mostrar los bloques restaurados como históricos (solo lectura, atenuados) con un separador "Sesión restaurada". La restauración es configurable.
- Cierre seguro: si hay procesos corriendo (un CommandRecord sin la marca D, o una TUI), enviar ^C (Windows: \x03 por ConPTY o GenerateConsoleCtrlEvent; Unix: SIGINT al grupo de procesos en primer plano), esperar un tiempo configurable a que terminen y, si no, matarlos; después guardar y cerrar. Opción de diálogo de confirmación. Al restaurar, esos bloques muestran "^C · interrumpido al cerrar xlr8".
- Vista previa en el navegador: detectar URLs de localhost/127.0.0.1/0.0.0.0/[::1] con puerto en la salida nueva (escaneo barato por línea en el hilo lector), y mostrar un botón en la barra superior con una insignia y la lista de puertos de la pestaña. Comprobar en segundo plano que el puerto escucha (TcpStream con timeout). Clic o atajo (Ctrl+Shift+B / Cmd+Shift+B) abre el navegador por defecto. Opción de abrir un puerto manual.
- Notificaciones de escritorio (crate notify-rust o equivalente multiplataforma): OSC 9 y OSC 777 (las que usa Claude Code), y un comando largo que termina en una pestaña de fondo (umbral configurable), con insignia en la pestaña. Se respeta el foco: sin notificación si la pestaña está visible.

Fuera de alcance: restaurar el estado interno de un proceso (imposible: se relanzan los shells). (Reestructurada el 2026-12-06: el navegador pasa a ser un panel embebido dentro de xlr8, acoplado a la derecha o flotante, y Files/Changes también pueden flotar.)

Criterios: cerrar con ping -t o Claude Code corriendo cancela, guarda y cierra en menos de 2 s; al reabrir se ven las pestañas, el cwd y la salida, con la marca de interrupción; un crash pierde como mucho los últimos segundos; npm run dev / cargo run de un servidor muestran el botón con el puerto correcto.

Debe funcionar en Windows, Linux y macOS. Al cerrar: versión 0.15.0, CHANGELOG, README y ROADMAP.
```

---

## SPEC 15 — Rediseño visual, paneles laterales y vista de Stats

- **Versión:** v0.16.0 · **Depende de:** 09, 12, 13, 14
- **Por qué:** que xlr8 se vea como un producto propio y sobrio, con las herramientas a mano en paneles y las métricas de IA a la vista.
- **Resumen:** temas en negro y blanco puros, paneles laterales acoplables (Sessions, Files, Changes), barra superior de navegación, logos oficiales a color, Stats como vista con métricas de tareas de IA, `paste_or_literal` y logo nuevo.
- **Escrita después de implementar:** se publicó sin spec y se documentó en `specs/15-rediseno-visual-paneles-laterales-y-stats.md` (Implementado).

---

## SPEC 16 — Mosaico de terminales, grupos y panel de herramientas

- **Versión:** v0.17.0 · **Depende de:** 13, 14, 15
- **Por qué:** trabajar con varios agentes a la vez exige verlos lado a lado, agruparlos y abrir archivos o diffs sin tapar la terminal.
- **Resumen:** mosaico automático de terminales con arrastre y separadores, grupos, ventanas de archivo y diff, panel de herramientas (Changes, Files, Browser), recuperar la última terminal cerrada, menú contextual de sesión, «Open with» y iconos centrados en sus botones.
- **Escrita después de implementar:** se hizo sin spec y se documentó en `specs/16-mosaico-grupos-y-panel-de-herramientas.md` (Implementado).

---

## SPEC 17 — Control de versiones integrado

- **Versión:** v0.18.0 · **Depende de:** 06, 10, 13, 16
- **Por qué:** manejar el control de versiones entero sin salir de xlr8, con el mismo detalle que las apps de escritorio, y que un modelo elegido por el usuario redacte el commit.
- **Resumen:** panel Source Control (stage por archivo y por hunk, commit, ramas, sincronización, stash, merge/rebase con conflictos, tags, remotos, grafo de commits, Git Output), Init/Clone/Publish con `gh`, y mensaje de commit con IA vía OpenRouter con la API key en el keyring del SO.
- **Spec:** `specs/17-control-de-versiones-integrado.md` (Implementado).

---

## SPEC 18 — Editor de código, explorador completo, tema Vercel Docs e iconos

- **Versión:** v0.20.0 · **Depende de:** 04, 10, 13, 14, 16
- **Por qué:** permitir editar código directamente en xlr8 y gestionar archivos/carpetas desde Files sin salir de la terminal al trabajar con agentes de IA, con iconos a color y sintaxis de alto contraste.
- **Resumen:** editor multipestaña con `CodeBuffer` por líneas, ayudas locales (auto-cierre, auto-indent, `Tab`/`Shift+Tab`, comentar, mover/duplicar líneas, corchetes coincidentes, buscar y reemplazar), resaltado incremental y guardado atómico (`LF`/`CRLF`/BOM), paleta Vercel Docs Geist en `xlr8 Dark`/`Light` (+ tokens `tag`/`property`/`operator`), CRUD completo y drag & drop en Files, iconos `XLB1` a color por lenguaje y carpeta semántica, `code_editor` en `config.json` y Settings › Files › Code Editor.
- **Spec:** `specs/18-editor-de-codigo-explorador-e-iconos.md` (Implementado).

---

## SPEC 19 — Validación sintáctica y linters CLI (diagnósticos en el editor)

- **Versión:** v0.21.0 · **Depende de:** 18
- **Por qué:** aportar errores y avisos en línea (subrayados, gutter y panel de problemas) sin integrar un cliente LSP completo.
- **Resumen:** validación sintáctica local (JSON/TOML/YAML) e integración con linters CLI externos (`eslint`, `biome`, `ruff`, `cargo check`, `tsc`, etc.) ejecutados fuera del hilo de UI bajo un único modelo de diagnósticos.

---

## SPEC 20 — Release 1.0 multiplataforma

- **Versión:** v1.0.0 · **Depende de:** todas
- **Por qué:** publicar el proyecto como open source presentable, con binarios para los 3 SO, documentación completa y sin regresiones de rendimiento.
- **Resumen:** auditoría de rendimiento, workflow de release con binarios e instaladores, icono, documentación y archivos de comunidad.

**Prompt:**

```text
SPEC 18 de xlr8 — Release 1.0 multiplataforma. Versión objetivo v1.0.0. Depende de todas las specs anteriores.

Contexto: xlr8 es una terminal open source en Rust, todo en uno, centrada en la velocidad, con un sistema de diseño propio, bloques, un editor propio, pestañas y menú lateral, temas JSON, git, explorador y visor de código, sesiones persistentes y vista previa en el navegador. Funciona en Windows, Linux y macOS. Falta convertirlo en una release pública y presentable.

Objetivo: publicar v1.0.0 con binarios para los 3 SO, documentación completa y rendimiento verificado.

Alcance:
- Auditoría de rendimiento con los benchmarks de SPEC 02 ampliados: tiempo hasta el primer frame, latencia de tecla a píxel, throughput, memoria en reposo con 1 y 10 pestañas, y CPU en reposo. Corregir las regresiones. Publicar la tabla en docs/PERFORMANCE.md, comparada con Windows Terminal, Alacritty y WezTerm donde sea posible.
- Workflow de release en GitHub Actions al hacer push de un tag vX.Y.Z (evaluar cargo-dist frente a un workflow propio): Windows (zip e instalador MSI o similar), macOS (.app en .dmg, universal arm64+x86_64; sin firma, documentar cómo abrirlo), Linux (tar.gz, .deb y AppImage). Checksums SHA-256. Las notas de la release salen del CHANGELOG.
- Icono de la aplicación en los tres formatos (ico, icns, png) y metadatos de la app (versión, nombre, en el ejecutable de Windows).
- Documentación: README final (capturas, GIF, funcionalidades, instalación por SO, atajos principales), y en docs/: configuration.md, themes.md (formato de theme.json y cómo compartirlo), design.md, shortcuts.md, shell-integration.md, PERFORMANCE.md y FAQ.
- Comunidad: CONTRIBUTING.md (cómo funciona el flujo de specs, cómo correr y probar), CODE_OF_CONDUCT.md, SECURITY.md, y plantillas de issue y PR.
- Limpieza: revisar los unwrap y los logs ruidosos, actualizar las dependencias compatibles con el MSRV, y revisar las licencias de terceros (fuentes, iconos, temas) con un archivo THIRD_PARTY_LICENSES.
- CHANGELOG 1.0.0 con un resumen de todo lo publicado desde 0.1.0.

Fuera de alcance: autoactualización, firma de código y notarización de pago (documentarlas como trabajo futuro), y la publicación en gestores de paquetes (winget, Homebrew, AUR) como trabajo futuro.

Criterios: el tag v1.0.0 genera automáticamente la release con binarios para los 3 SO; cada binario se instala y arranca en una máquina limpia; ningún benchmark empeora frente a la versión 0.18.0.

Al cerrar: versión 1.0.0 en Cargo.toml, CHANGELOG, README y ROADMAP.
```

---

## Ideas para después de 1.0

Se anotan aquí y en el ROADMAP; no entran en ninguna spec hasta que se decida:

- Splits (paneles) dentro de una pestaña.
- Ligaduras y emoji a color.
- Autocompletado asistido por IA (opcional, local o con API).
- Publicación en winget, Homebrew y AUR; autoactualización.
- Firma de código en Windows y macOS.
