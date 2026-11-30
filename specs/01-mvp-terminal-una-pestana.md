# SPEC 01 — MVP: terminal de una pestaña con el shell por defecto

> **Estado:** Implementado
> **Depende de:** —
> **Fecha:** 2026-11-29
> **Objetivo:** Abrir una ventana xlr8 que ejecute el shell por defecto en un PTY y lo dibuje en GPU, con teclado y redimensionado funcionales.

## Por qué existe esta spec

Es la base sobre la que se construyen pestañas, perfiles y configuración.
Fija la arquitectura de tres piezas: ventana/render (hilo principal), PTY (hilo lector propio) y emulación (`alacritty_terminal`).
Si esta base es lenta, ninguna spec posterior lo arregla.

## Alcance

**Dentro:**

- Superficie `wgpu` sobre la ventana `winit` existente, con color de fondo fijo `#0d1117`.
- Render de texto monoespaciado con `glyphon`, fuente del sistema `monospace`, 15 px, sin configuración.
- Una sola sesión de terminal: PTY con `portable-pty` y el shell por defecto.
- Shell por defecto: en Windows `pwsh.exe` si existe en `PATH`, si no `powershell.exe`, si no `cmd.exe`. En Unix `$SHELL`, si no `/bin/sh`.
- Emulación VT con `alacritty_terminal::Term` y su `vte` Processor.
- Dibujo de la grid visible (caracteres + colores ANSI 16 básicos) y cursor de bloque.
- Teclado: texto imprimible, `Enter`, `Backspace`, `Tab`, `Esc`, flechas, `Home`/`End`, `Ctrl+<letra>` (incluye `Ctrl+C`).
- Redimensionar la ventana recalcula columnas/filas y redimensiona `Term` y PTY.
- Cerrar la ventana termina el proceso hijo. Si el shell termina (`exit`), la ventana se cierra.

**Fuera de alcance (para specs futuras):**

- Pestañas y shortcuts de la app (SPEC 02).
- Elegir entre varios shells / perfiles (SPEC 03).
- Archivo de configuración, fuentes y tamaños configurables (SPEC 04).
- Temas, 256 colores y truecolor configurables (SPEC 05).
- Scrollback con rueda, selección, copiar/pegar (SPEC 06).
- Ligaduras, emoji a color, IME, accesibilidad.

## Modelo de datos

Módulos nuevos en `src/`:

```rust
// src/app.rs — estado de la aplicación, implementa ApplicationHandler<UserEvent>
struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    session: Option<TermSession>,
    proxy: EventLoopProxy<UserEvent>,
}

// src/event.rs — eventos enviados desde el hilo PTY al event loop
enum UserEvent {
    PtyOutput,   // hay bytes nuevos procesados → pedir redraw
    PtyExited,   // el hijo terminó → cerrar ventana
}

// src/renderer.rs — wgpu + glyphon
struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    text: TextState,          // FontSystem, SwashCache, Atlas, TextRenderer, Buffer
    cell: CellMetrics,
}

struct CellMetrics { width: f32, height: f32 }   // en píxeles físicos

// src/session.rs — PTY + emulador
struct TermSession {
    term: Arc<FairMutex<Term<EventProxy>>>,
    writer: Box<dyn std::io::Write + Send>,
    master: Box<dyn portable_pty::MasterPty + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
}

// src/shell.rs
fn default_shell() -> portable_pty::CommandBuilder;
```

Convenciones:

- Coordenadas de grid: origen arriba-izquierda, `(columna, fila)`.
- `cols = floor(ancho_px / cell.width)`, `rows = floor(alto_px / cell.height)`, mínimo 1×1.
- El hilo lector del PTY nunca toca wgpu. Solo alimenta `Term` y envía `UserEvent`.

## Plan de implementación

1. Añadir dependencias `wgpu`, `glyphon`, `pollster`, `alacritty_terminal`, `portable-pty`, `log`, `env_logger`. Inicializar `env_logger` en `main`. La app sigue abriendo la ventana vacía.
2. Mover `App` a `src/app.rs` y cambiar a `EventLoop<UserEvent>` con `src/event.rs`. Sin cambio visible.
3. Crear `src/renderer.rs` con surface, device y queue. Limpiar la pantalla a `#0d1117` en cada `RedrawRequested` y reconfigurar la surface en `Resized`. Prueba manual: ventana oscura que redimensiona sin artefactos.
4. Añadir `TextState` y `CellMetrics` a `Renderer`. Dibujar el texto fijo `xlr8 ready` en la esquina superior izquierda. Prueba manual: el texto se ve nítido.
5. Crear `src/shell.rs` con `default_shell()` y un test unitario que verifica que devuelve un programa no vacío.
6. Crear `src/session.rs`: abrir PTY con el tamaño calculado, lanzar `default_shell()`, crear `Term` y arrancar el hilo lector que alimenta el Processor y envía `UserEvent::PtyOutput`. Al llegar EOF, enviar `UserEvent::PtyExited`.
7. En `App`, manejar `PtyOutput` con `request_redraw()` y `PtyExited` con `event_loop.exit()`. Al cerrar la ventana, matar al hijo.
8. En `Renderer`, reemplazar el texto fijo por la grid visible de `Term`: una línea de `Buffer` por fila, con color de primer plano ANSI 16 por celda. Prueba manual: aparece el prompt del shell.
9. Dibujar el cursor de bloque en la celda de `term.grid().cursor.point`.
10. Crear `src/input.rs` que traduce `KeyEvent` de winit a bytes (tabla del alcance) y escribirlos en `TermSession.writer`. Tests unitarios para `Enter`, `Backspace`, flechas y `Ctrl+C`.
11. En `Resized`, recalcular `cols`/`rows`, llamar `term.resize(...)` y `master.resize(PtySize { .. })`.

## Criterios de aceptación

- [x] `cargo clippy --all-targets -- -D warnings` pasa sin avisos.
- [x] `cargo test` pasa, incluidos los tests de `shell.rs` e `input.rs`.
- [x] En Windows con PowerShell 7 instalado, al arrancar se ve el prompt de `pwsh`.
- [x] Escribir `echo hola` y pulsar `Enter` muestra `hola` en la línea siguiente.
- [x] `Ctrl+C` durante `ping -t 127.0.0.1` detiene el comando.
- [x] Las flechas arriba/abajo recorren el historial del shell.
- [x] Redimensionar la ventana y ejecutar `$Host.UI.RawUI.WindowSize` (o `tput cols` en Unix) refleja el nuevo número de columnas.
- [x] Ejecutar `exit` cierra la ventana en menos de 1 segundo.
- [x] Cerrar la ventana con la X no deja procesos `pwsh`/`cmd` huérfanos (verificado en el Administrador de tareas).
- [x] Texto con colores (`Write-Host rojo -ForegroundColor Red`) se muestra en rojo.

## Desviaciones durante la implementación

Aprobadas durante `/spec-impl 01`:

- **`glyphon 0.9` + `wgpu 25`** en vez de las últimas versiones: `glyphon 0.12` arrastra `wgpu 30`, que exige Rust 1.87. Se mantiene MSRV 1.85.
- **`writer: Arc<Mutex<Box<dyn Write + Send>>>`** en vez de `Box<dyn Write + Send>`: `Term` debe responder consultas del terminal (`Event::PtyWrite`). ConPTY envía `ESC[6n` al arrancar y no muestra salida hasta recibir respuesta.
- **`killer: Box<dyn ChildKiller + Send + Sync>`** en vez de `child`, más un hilo `pty-waiter` que hace `child.wait()` y envía `PtyExited`: en Windows ConPTY no cierra el pipe de salida cuando el shell termina, así que el EOF del lector no basta.
- **Extra:** flechas y `Home`/`End` respetan el modo cursor de aplicación (DECCKM).

## Decisiones

- **Sí:** `alacritty_terminal` para parser y grid. Probado en producción, evita reescribir VT100/xterm.
- **No:** parser propio sobre `vte`. Meses de trabajo sin ventaja de velocidad.
- **Sí:** `portable-pty`. Abstrae ConPTY y Unix PTY con una sola API.
- **No:** `alacritty_terminal::tty`. Acopla el event loop de Alacritty y complica el futuro multi-pestaña.
- **Sí:** `glyphon` sobre `wgpu`. Atlas de glifos en GPU con poco código.
- **No:** `egui`/`iced`. Capa de UI extra que añade latencia y no aporta en esta fase.
- **Sí:** redraw bajo demanda (`ControlFlow::Wait` + `request_redraw`). Cero CPU en reposo.
- **No:** render continuo a 60 fps. Gasta batería sin necesidad.
- **Sí:** `Arc<FairMutex<Term>>` compartido entre hilo lector y render. Patrón de Alacritty, evita copiar la grid.

## Riesgos

| Riesgo                                                        | Mitigación                                                                                   |
| ------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| ConPTY reordena o reescribe secuencias en Windows antiguos    | Requisito mínimo Windows 10 1809. Documentarlo en README.                                    |
| Ráfagas de salida (`cat` de archivo grande) saturan el redraw | El hilo lector coalesce: solo envía `PtyOutput` si no hay uno pendiente (flag `AtomicBool`). |
| Rehacer todos los `Buffer` de glyphon por frame es caro       | Aceptable en MVP. Optimizar con daño por línea en una spec de rendimiento.                   |
| Fuente `monospace` no disponible en el sistema                | glyphon cae a la fuente por defecto. Fuente configurable llega en SPEC 04.                   |

## Qué **no** está en esta spec

- Pestañas y shortcuts.
- Selección de shells o perfiles.
- Configuración, temas, fuentes.
- Scrollback, selección, copiar/pegar.

Cada uno, si llega, va en su propia spec (ver `docs/ROADMAP.md`).
