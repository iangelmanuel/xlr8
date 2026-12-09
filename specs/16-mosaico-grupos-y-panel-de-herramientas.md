# SPEC 16 — Mosaico de terminales, grupos y panel de herramientas

> **Estado:** Implementado
> **Depende de:** SPEC 13 (visor y diff), SPEC 14 (sesión y navegador), SPEC 15 (paneles laterales)
> **Fecha:** 2026-12-08
> **Versión:** v0.17.0
> **Objetivo:** Ver varias terminales a la vez en un mosaico automático, organizarlas en grupos, abrir archivos y diffs en una ventana propia junto a la terminal, reunir Changes, Files y Browser en un solo panel de herramientas y gestionar mejor las sesiones (recuperar la última cerrada, menú contextual, «Open with»).

## Por qué existe esta spec

Con SPEC 15 solo se veía una terminal a la vez y cada herramienta (Files, Changes, Browser) ocupaba su propio panel o flotaba encima.
Trabajando con varios agentes de IA a la vez, el usuario necesita verlos lado a lado, agruparlos por tarea y abrir un archivo o un diff sin tapar la terminal.
El trabajo se hizo por decisión directa (registrado primero en `specs/registro-sin-spec.md`); esta spec lo documenta con el formato del flujo de specs y se publica como v0.17.0.

## Alcance

- **Mosaico** (`src/ui/mosaic.rs`, `src/app/mosaic_ui.rs`, nuevos): las terminales del grupo activo se muestran a la vez, en mosaico como un gestor de ventanas en mosaico: 1 llena el área, 2 lado a lado, 3 una alta y dos apiladas, 4 en 2×2 y después `⌈√n⌉` columnas.
  - Cada ventana es una tarjeta redondeada con borde fino, un hueco (`GAP` 6 px) y una cabecera (`HEADER_H` 30 px) con el logo de la herramienta, su título, maximizar y cerrar.
  - La enfocada lleva un borde gris claro (`text_muted` al 55 %), el mismo gris que marca dónde cae una ventana arrastrada.
  - Las ventanas no enfocadas dibujan sus bloques y su editor de entrada.
  - Clic en una ventana la enfoca; clic entre ventanas da el foco a la app (el teclado no va a ninguna terminal y `close_tab` cierra la última abierta).
  - Arrastrar por la cabecera mueve la ventana: sigue al puntero atenuada y las demás se deslizan para mostrar dónde cae.
  - Arrastrar los separadores redimensiona columnas y filas (peso mínimo 0,15).
  - Cada tema lo dibuja con sus propios tokens.
- **Grupos** (`src/tabs.rs`, `src/app/tabs_ui.rs`): las terminales viven en grupos («Group A», «Group B»…); el mosaico muestra el grupo activo. `Ctrl+Shift+T` abre una terminal en él; `Ctrl+Shift+G` (`new_group`) crea un grupo con una terminal. El panel Sessions lista cada grupo bajo su cabecera (chevron, nombre, contador en una píldora, el grupo visible sobre un tinte suave; `+` al pasar el ratón añade una terminal; clic lo muestra; menú contextual: New terminal, Close group) y tiene un botón «New group». Los grupos se guardan con la sesión.
- **Archivo y diff en su ventana** (`src/app/viewer_ui.rs`, `src/app/diff_ui.rs`, `src/ui/viewer/`): abrir un archivo o un cambio abre una ventana junto a la terminal en vez de taparla; una ventana de archivo y una de diff por grupo (abrir otro reemplaza lo que muestra). La barra del visor es su cabecera, compacta como la de una terminal (iconos pequeños, modos de diff como texto, partes ocultas si la ventana es estrecha), con maximizar y cerrar; `Esc` la cierra. Dentro de una ventana el diff muestra una sola columna de números de línea. No lanza ningún proceso.
- **Panel de herramientas** (`src/app/tools_ui.rs`, `src/ui/sidebar.rs`, `src/ui/dock.rs`): Changes, Files y el navegador son pestañas de un solo panel lateral, que se mueven juntas de lado y se redimensionan juntas (hasta 960 px, una página necesita sitio). `Ctrl+Shift+X` Changes, `Ctrl+Shift+E` Files, `Ctrl+Shift+B` Browser (cada uno cierra el panel si ya muestra esa pestaña), `Ctrl+Alt+B` (`toggle_panel`) muestra u oculta el panel, `Ctrl+B` sigue mostrando u ocultando Sessions. La barra superior queda con Sessions, el panel de herramientas, Stats y Settings.
- **`reopen_closed_tab`** (`Ctrl+Alt+T`, `Cmd+Shift+T` en macOS): la última terminal cerrada vuelve a su sitio con su perfil, carpeta, nombre y salida (hasta 2 000 líneas, las últimas 10 cerradas); su programa no se relanza.
- **Menú contextual de sesión** (fila de Sessions o pestaña superior): Rename, Duplicate, Restart, Move up / down, Copy path, Open folder, Close, Close others.
- **Línea de estado:** clic en la carpeta la abre en el explorador; el chevron junto a ella abre «Open with» con el explorador, copiar ruta y cada editor instalado que abre carpetas. Los menús de archivo (Files, Changes, visor) también listan todos los editores instalados.
- **Más editores detectados** (`src/files/editors.rs`): Windsurf, Antigravity, Notepad++, Kate, GNOME Text Editor / gedit y Notepad.
- **Logo de Antigravity:** `agy` y `antigravity` muestran el logo y el nombre de Google Antigravity (`assets/brands/svg/antigravity.svg`, `assets/brands/antigravity.bin`).
- **Iconos centrados en sus botones** (`src/ui/widgets.rs`, `src/renderer/mod.rs`): `Painter::icon` centra el bitmap rasterizado del icono (su tinta) en su hueco, en píxeles enteros, en vez de la caja del em de la fuente Lucide; los iconos de los botones con fondo (barras, cabeceras, cerrar, pestañas, toasts, menús) quedan en el centro exacto de su fondo.
- **Cambios menores:**
  - `Ctrl+=` / `Ctrl+-` / `Ctrl+0` escalan toda la interfaz con la fuente de la terminal (la página del navegador mantiene su propio zoom).
  - `behavior.copy_on_select` activo por defecto.
  - Settings › Profiles muestra el logo de cada shell.
  - Pestañas superiores más compactas (24 px de alto, 84–164 px de ancho).
  - Arrastrar una sesión (Sessions o pestañas) la mueve bajo el puntero, atenuada, y las demás se deslizan; el hueco sigue al centro de la fila arrastrada.
  - Los paneles laterales juntos pueden ocupar hasta el 80 % de la ventana (antes 70 %).
  - `open_changes` pasa a `Ctrl+Shift+X` (`Cmd+Shift+X`) y alterna la pestaña Changes; `new_tab` / `close_tab` se llaman «New Terminal» / «Close Terminal» en la paleta.
- **Se retira:** Files/Changes flotantes y el navegador flotante o acoplado a la derecha: viven en el panel de herramientas (una disposición flotante guardada se abre acoplada).
- **Documentación:** `docs/shortcuts.md`, `docs/configuration.md`, `schemas/config.schema.json`, `README.md`, `docs/ROADMAP.md`.

## Modelo de datos

### `session.json` (`src/restore/model.rs`)

- `TabSnapshot` gana `group: Option<String>` (`#[serde(default, skip_serializing_if = "Option::is_none")]`): el nombre del grupo de la terminal. Un archivo anterior abre todas sus terminales en «Group A».
- El panel de herramientas se guarda en la entrada `Files` de `layout.dock` (lado, ancho, abierto). Una disposición guardada con Changes abierto abre el panel; una flotante se abre acoplada.

### Configuración (`src/config/mod.rs`)

- `behavior.copy_on_select`: valor por defecto `true` (schema actualizado).
- Acciones nuevas en `bindings`: `reopen_closed_tab`, `toggle_panel`, `new_group`.

### Estado en memoria

- Terminales cerradas recientemente: cola de 10 entradas con perfil, cwd, nombre y hasta 2 000 líneas de salida (`src/app/tabs_ui.rs`).
- Pesos de columnas y filas del mosaico por grupo (`src/ui/mosaic.rs`); no se guardan entre sesiones.

## Plan de implementación

1. Panel de herramientas: Changes, Files y Browser como pestañas de un panel; atajos y barra superior.
2. Mosaico: layout por columnas, tarjetas, cabeceras, foco por clic, maximizar.
3. Arrastre de ventanas con deslizamiento y separadores redimensionables.
4. Grupos: modelo, panel Sessions agrupado, `new_group`, persistencia.
5. Ventanas de archivo y diff (sesión sin PTY) con su cabecera compacta.
6. Zoom de toda la interfaz; `reopen_closed_tab`; menú contextual de sesión.
7. Línea de estado con «Open with» y editores nuevos; logo de Antigravity.
8. Cambios menores (copy_on_select, logos en Profiles, pestañas compactas, arrastre de sesiones).
9. Iconos centrados por su tinta en sus botones.
10. Documentación y cierre de release.

## Criterios de aceptación

- [x] Con 1, 2, 3, 4 y 5 terminales en un grupo el mosaico sigue el reparto del alcance.
- [x] Clic en una ventana la enfoca; clic en el hueco deja el foco en la app y `Ctrl+Shift+W` cierra la última abierta.
- [x] Arrastrar una cabecera mueve la ventana y las demás se deslizan; arrastrar un separador redimensiona.
- [x] Las ventanas no enfocadas muestran sus bloques y su editor.
- [x] `Ctrl+Shift+G` crea un grupo; Sessions lista los grupos; los grupos sobreviven a un reinicio.
- [x] Abrir un archivo o un diff abre su ventana junto a la terminal; abrir otro reemplaza el contenido; `Esc` la cierra.
- [x] `Ctrl+Shift+X/E/B` alternan las pestañas del panel de herramientas y `Ctrl+Alt+B` lo muestra u oculta.
- [x] `Ctrl+Alt+T` recupera la última terminal cerrada con su salida.
- [x] El menú «Open with» lista los editores instalados.
- [x] Los iconos de los botones con fondo quedan centrados en su fondo.
- [x] Teclar en la terminal enfocada no cuesta más que en v0.16.0 (la enfocada usa el pipeline nativo de la grid).
- [x] fmt, clippy, tests y build de release pasan en Windows y Ubuntu.

## Desviaciones aprobadas

- Tras la primera prueba del usuario: las ventanas no enfocadas dibujan sus bloques y su editor; la geometría ya no se anima salvo al arrastrar (al maximizar o abrir terminales quedaba desordenada); el borde de foco es gris claro en vez de `accent`; se retiró `layout.terminals` en favor de los grupos.
- Ya no hay paneles flotantes: el código de `src/ui/float.rs` queda sin uso desde la UI.
- Los pesos de columnas y filas no se guardan entre sesiones (anotado en `docs/ROADMAP.md`).
- Sin capturas nuevas (pendientes de tomar a mano).
- Spec escrita después de la implementación: el trabajo se hizo sin spec y se documentó aquí antes de publicar v0.17.0.

## Decisiones

- **Sí:** atajos con `Shift`. `Ctrl+X`, `Ctrl+E`, `Ctrl+T` y `Ctrl+W` los usan los shells y los TUIs (cortar, fin de línea, todos de Claude Code, borrar palabra); el usuario eligió `Ctrl+Shift+X/E/B` y `Ctrl+Shift+T/W`, con `Ctrl+Alt+T` para recuperar.
- **Sí:** la ventana enfocada usa el pipeline nativo de la grid (sin coste nuevo al teclear); las demás se proyectan como capa de UI solo con sus filas visibles. Mientras se arrastra una ventana todas se proyectan.
- **Sí:** ventanas de archivo y diff con una sesión sin PTY ni proceso: no consumen recursos del SO.
- **Sí:** centrar los iconos por su bitmap rasterizado. Los glifos Lucide no llenan su em de forma pareja; centrar la caja dejaba iconos a uno o dos píxeles del centro. El bitmap ya está en el atlas: sin coste extra.
- **No:** paneles flotantes. Tapaban la terminal; el mosaico y el panel de herramientas cubren el caso.

## Riesgos

| Riesgo | Mitigación |
| --- | --- |
| Muchas ventanas en una pantalla pequeña | Maximizar una ventana; los paneles laterales ceden ancho hasta el 80 %. |
| Coste de dibujar varias terminales | Solo la enfocada usa el pipeline de la grid; las demás proyectan sus filas visibles. |

## Fuera de alcance

- Guardar los pesos de columnas y filas del mosaico.
- Splits manuales (horizontal/vertical a elección).
- Mover terminales entre grupos por arrastre.
