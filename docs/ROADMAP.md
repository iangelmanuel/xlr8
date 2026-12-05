# Roadmap

Estado de las specs de xlr8 hasta `v1.0.0`. El detalle de cada spec y el prompt para generarla con `/spec` están en [`SPEC_PLAN.md`](SPEC_PLAN.md).

Estados: `Pendiente` → `Borrador` → `Aprobado` → `Implementado`. Cada spec implementada es una release minor.

| Spec | Tema | Versión | Estado |
| ---- | ---- | ------- | ------ |
| 01 | MVP: una pestaña con el shell por defecto (render GPU, PTY, input, resize) | v0.2.0 | Implementado |
| 02 | Motor de render GPU de alto rendimiento (atlas de glifos, color y atributos completos, daño por línea, DPI, benchmarks, macOS en CI) | v0.3.0 | Implementado |
| 03 | Interacción completa: scrollback, selección, portapapeles, ratón, teclado completo + kitty, enlaces, búsqueda en el output | v0.4.0 | Implementado |
| 04 | Configuración JSON y temas: `config.json`, `themes/*.json`, recarga en caliente, exportar/importar | v0.5.0 | Implementado |
| 05 | Integración con shells (OSC 133/7) y perfiles: pwsh, cmd, Git Bash, WSL, bash, zsh, fish | v0.6.0 | Implementado |
| 06 | Toolkit de UI, barra superior y barra de estado con git (rama, +/−) | v0.7.0 | Implementado |
| 07 | Pestañas, menú lateral (modo "ambos" por defecto), atajos y paleta de comandos | v0.8.0 | Implementado |
| 08 | Bloques por comando y editor de entrada propio (multilínea, modo directo para TUIs) | v0.9.0 | Implementado |
| 09 | Historial inteligente (solo comandos exitosos), autocompletado y estadísticas | v0.10.0 | Implementado |
| 10 | Centro de configuración: ajustes, galería de temas, editor JSON, exportar/importar | v0.11.0 | Implementado |
| 11 | Caracteres de dibujo propios (box drawing, bloques, sextantes, octantes, Braille, Powerline) sin huecos para los logos de TUIs; corrección de cobertura del texto; UI alineada a píxel físico | v0.12.0 | Implementado |
| 12 | Sistema de diseño y pulido visual: tokens, rediseño de todas las superficies, microinteracciones, decoraciones de ventana propias | v0.13.0 | Implementado |
| 13 | Explorador de archivos, visor de código, diff de git y "Abrir en editor" | v0.14.0 | Implementado |
| 14 | Sesiones persistentes, cierre seguro con ^C, vista previa en el navegador, notificaciones | v0.15.0 | Pendiente |
| 15 | Release 1.0 multiplataforma: auditoría de rendimiento, binarios, documentación | v1.0.0 | Pendiente |

## Fixes pendientes (patch)

| Fix | Notas |
| --- | ----- |
| Lista de temas de la paleta sin tocar disco en el hilo de UI | `open_palette` lee `themes/` con `list_available` en el hilo de UI (SPEC 07). Usar la lista que ya carga `settings-worker` (SPEC 10). |
| Resaltado del editor sin tocar disco en el hilo de UI | `CommandIndex::lookup` comprueba con `is_file()` los tokens que son rutas explícitas (`./x`) en el hilo de UI (SPEC 08). Moverlo a la caché del `suggest-worker`. |
| Bloque para una línea que es solo un subshell en bash 3.2 (macOS) | `(exit 7)` no crea registro: bash no dispara el trap DEBUG para `( … )` y el respaldo por `HISTCMD` de `__xlr8_precmd` no detecta la línea en el runner de macOS. Diagnosticar `HISTCMD`/`HISTSIZE` allí; el test usa `sh -c 'exit 7'` en macOS mientras tanto (v0.11.2). |
| Tests intermitentes con carga | `session_runs_without_a_window_and_reports_exit` ("no PtyExited within 10 s"), `live_git_repo_tracks_commits_edits_untracked_and_branches` y `pty_ctrl_c_interrupts_the_command` (espera fija de 500 ms antes de `Ctrl+C`) fallan a veces con `cargo test` en paralelo en Windows; solos o con `--test-threads=4` pasan (visto en SPEC 11 y 12). Revisar sus tiempos de espera. |

## Después de 1.0

| Idea | Notas |
| ---- | ----- |
| Uso de IA de OpenCode en SQLite | Las versiones de OpenCode que guardan en `opencode.db` no se leen en Stats (SPEC 12 lee `storage/message`); requiere SQLite. |
| Precios de modelos actualizables | Stats estima costes con una tabla de precios de lista en el código (SPEC 12); un archivo de precios o su descarga evitaría publicar una versión al cambiar precios. |
| Uso de IA de más herramientas | Copilot CLI, Cursor, Aider y APIs directas no dejan registros que SPEC 12 lea. |
| Identidad visual de xlr8 | El logo ya está (SPEC 12: icono de ventana, del ejecutable, barra superior y bienvenida). Faltan el `.desktop` de Linux, el bundle de macOS con `xlr8.icns` (SPEC 15) y recursos gráficos para la web y las capturas. |
| Redibujado parcial de la UI al teclear | SPEC 12 pedía que teclear en el editor repintara solo el editor; la UI es de modo inmediato y cada frame redibuja todas las superficies (la grid no se reconstruye). La latencia de tecla a present no empeoró (ver `docs/PERFORMANCE.md`). Requiere caché de capas por superficie. |
| Splits (paneles) dentro de una pestaña | Requiere layout de varias grids por pestaña. |
| Stage/commit desde el panel de diff | Extiende SPEC 13 (también unstage y descartar). |
| Editar archivos en el visor | SPEC 13 es de solo lectura (decisión cerrada); se edita en el editor externo. |
| Crear, renombrar, mover y borrar archivos desde el árbol; arrastrar archivos a la terminal | Fuera de SPEC 13. |
| Diff frente a otras ramas o commits, historial y blame | Fuera de SPEC 13. |
| Vista de imágenes y vista previa de Markdown | No hay primitiva de imágenes RGBA (SPEC 13). |
| Búsqueda de texto en todo el proyecto (grep global) | Fuera de SPEC 13. |
| Plegado de código y minimapa en el visor | Fuera de SPEC 13. |
| Logos de marca por lenguaje en el árbol | SPEC 13 usa iconos Lucide genéricos coloreados. |
| Resultados de `--bench files` | Pendientes de ejecutar en la máquina de referencia (SPEC 13, `docs/PERFORMANCE.md`). |
| Ligaduras y emoji a color | Medir el impacto en el rendimiento antes. |
| Efectos de fondo del SO (Mica, acrylic, vibrancy) | Fuera de SPEC 12; solo si no cuestan rendimiento. |
| Volver a leer la frecuencia del monitor al mover la ventana | SPEC 02 la lee solo al arrancar; al pasar a un monitor de otra frecuencia se mantiene el intervalo antiguo. |
| Auto-scroll al arrastrar una selección fuera de la ventana | Fuera de SPEC 03. |
| Sincronización de ajustes en la nube y tienda de temas | Fuera de SPEC 10. |
| Selector de color 2D (rueda/cuadrado) y cuentagotas | SPEC 10 usa hex + H/S/V. |
| Claves para la corrección de cobertura del texto | SPEC 11 fija gamma 1.8 y contraste 0.5 (DirectWrite); exponerlas solo si hay quejas. |
| Resto de Symbols for Legacy Computing | U+1FB8C–1FBFF (sombreados parciales, dígitos segmentados) y los octantes de esquina de U+1CEA0–1CEAF siguen saliendo de la fuente (SPEC 11). |
| Vista previa de cada fuente de la lista con su tipografía | SPEC 10 previsualiza solo la seleccionada (presupuesto de 50 ms). |
| Restablecer ajustes por categoría | SPEC 10 tiene `↺` por opción y reset global. |
| Deshacer/rehacer de cambios hechos con controles | Fuera de SPEC 10 (el editor JSON sí tiene deshacer). |
| Editar `themes/*.json` como texto | El editor JSON de SPEC 10 es solo para `config.json`. |
| Detectar el portal de escritorio por D-Bus | SPEC 10 comprueba el archivo `.service`; un portal instalado pero sin arrancar cae al diálogo fallido en vez de al fallback. |
| Shift+Insert para pegar | Fuera de SPEC 03. |
| Pedir atención a la ventana (`request_user_attention`) al sonar el bell sin foco | Fuera de SPEC 03. |
| Caps Lock / Num Lock en los modificadores kitty | winit 0.30 no informa de su estado; en win32-input-mode se leen con `GetKeyState`. |
| Comentarios en JSON (JSONC) en `config.json` y temas | `serde_json` no los admite; SPEC 04 usa JSON estricto. |
| Varias combinaciones por acción, atajos de ratón y acordes | SPEC 04 admite una combinación por acción. |
| Cambiar de tema automáticamente con el modo claro/oscuro del SO | Fuera de SPEC 04. |
| Cerrar el aviso de la fila overlay al recargar sin errores | SPEC 04 lo deja visible sus 5 s; el toast de SPEC 06 lo sustituye. |
| Integración en WSL, script propio para `nu` e integración en `cmd.exe` vía `PROMPT` | Fuera de SPEC 05; hoy funcionan en modo clásico (`nu` emite sus propias marcas OSC 133/7). |
| `TERM_PROGRAM` y otras variables de identificación de la terminal | Fuera de SPEC 05. |
| Integración por `ssh` en hosts remotos | Fuera de SPEC 05; hoy `OSC 7` de hosts remotos se ignora. |
| Opciones en `config.json` para ocultar barra superior o barra de estado | Fuera de SPEC 06. |
| Primitiva de imágenes RGBA pequeñas en el toolkit de UI | Fuera de SPEC 06; se añadirá cuando una spec la requiera. |
| Autocompletado asistido por IA | Opcional; nunca por defecto. |
| Flags por subcomando (`git commit --amend`), workspaces de Cargo, `justfile` y otros gestores de tareas | Fuera de SPEC 09. |
| Filtros de `Ctrl+R` por proyecto o directorio; editar o borrar entradas sueltas del historial | Fuera de SPEC 09. |
| Patrones de exclusión del historial configurables | SPEC 09 solo excluye los comandos con espacio inicial. |
| Sincronizar el historial entre máquinas | Fuera de SPEC 09; hoy se mueve con `--export-settings` / `--import-settings`. |
| Scroll con la rueda en el popup de `Tab` y popup "cargando" en carpetas aún sin caché | SPEC 09 hace scroll solo con el teclado; el primer `Tab` en una carpeta no listada pide el listado y el siguiente ya completa. |
| winget / Homebrew / AUR, autoactualización, firma de código | Distribución. |
