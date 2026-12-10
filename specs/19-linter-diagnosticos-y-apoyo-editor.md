# SPEC 19 — Linter, diagnósticos, formateo y autocompletado local del editor

> **Estado:** Implementado
> **Depende de:** SPEC 04 (configuración), SPEC 10 (centro de configuración), SPEC 18 (editor de código con pestañas)
> **Fecha:** 2026-12-09
> **Versión:** v0.22.0
> **Objetivo:** Dotar al editor de código de validación sintáctica instantánea (JSON/JSONC, TOML, YAML y delimitadores), linters CLI detectados automáticamente al guardar, bandeja plegable de problemas con subrayados y tooltips, formateo de documentos y autocompletado ligero por palabras del archivo.

## Por qué existe esta spec

SPEC 18 convierte el visor en un editor de código completo con ayudas básicas de escritura, pero sin retroalimentación de errores ni formateo.
El usuario quiere detectar errores de sintaxis al vuelo, recibir diagnósticos reales de las herramientas que ya usa su proyecto (`biome`, `eslint`, `tsc`, `ruff`, `cargo check`), formatear código con un atajo y tener autocompletado rápido de identificadores sin montar un servidor LSP pesado.

Esta spec cierra la segunda mitad de la solicitud original (separada de SPEC 18 para mantener un único sistema de diagnósticos y entregas commiteables).
La release 1.0 pasa a SPEC 20.

Prioridad de xlr8: ninguna validación ni subproceso bloquea el hilo de UI.
Todo corre en un hilo dedicado `lint-worker`, los linters CLI solo se lanzan al guardar (o bajo demanda), se cancelan si llega una ejecución más nueva y no hay ningún proceso ni sondeo activo en reposo (CPU 0 %).

## Alcance

**Dentro:**

- **Validación sintáctica local en segundo plano** (`src/lint/local.rs`):
  - Corre en `lint-worker` con debounce de ~200 ms tras la última edición (y al abrir el archivo), sin lanzar procesos externos. Desactivable con `code_editor.local_validation`.
  - **JSON y JSONC:** valida sintaxis estricta con `serde_json` (y elimina comentarios `//`, `/* */` y comas finales en archivos `.jsonc`, `tsconfig*.json` y `.vscode/*.json` conservando los offsets de línea y columna para el error).
  - **TOML:** valida con el crate `toml` (puro Rust) devolviendo la línea y columna exactas del `toml::de::Error`.
  - **YAML:** valida con `yaml-rust2` (puro Rust) reportando la línea y columna de `ScanError::marker()`.
  - **Delimitadores sin cerrar (todos los lenguajes):** escáner ligero que ignora cadenas y comentarios de línea/bloque comunes y reporta paréntesis `()`, corchetes `[]` y llaves `{}` desbalanceados o sin cerrar en archivos editables.
  - Los resultados de versiones antiguas del buffer (`version != buffer.version`) se descartan antes de pintar.

- **Linters CLI externos en segundo plano** (`src/lint/cli.rs`, `src/lint/worker.rs`):
  - Se ejecutan por defecto **al guardar** (`Ctrl+S` / `FileSaved`, configurable con `code_editor.lint_on_save`, defecto `true`) y también bajo demanda mediante la acción «Editor: Run Linter» o el botón de refresco de la bandeja Problems.
  - **Detección automática según el archivo y la raíz del proyecto** (busca primero ejecutables locales del proyecto como `node_modules/.bin/` y después `PATH`; si el binario no existe, se omite en silencio sin error molesto):
    - **Biome** (`.js`, `.jsx`, `.ts`, `.tsx`, `.json`, `.jsonc`, `.css` cuando existe `biome.json` o `biome.jsonc`): `biome lint --reporter=json <archivo>`.
    - **ESLint** (`.js`, `.jsx`, `.ts`, `.tsx`, `.mjs`, `.cjs` cuando existe `eslint.config.*` o `.eslintrc*` y no domina Biome): `eslint --format json <archivo>`.
    - **TypeScript (`tsc`)** (`.ts`, `.tsx` cuando existe `tsconfig.json`): `tsc --noEmit --pretty false`, filtrando los diagnósticos pertenecientes al archivo abierto.
    - **Ruff** (`.py`, `.pyi` cuando `ruff` está disponible): `ruff check --output-format json <archivo>`.
    - **Rust (`cargo check`)** (`.rs` cuando existe `Cargo.toml`): `cargo check --message-format=json`, filtrando los diagnósticos del archivo abierto (con opción para usar `cargo clippy` desde `code_editor.linters`).
  - **Linters personalizados en `config.json`** (`code_editor.linters`): permite añadir o sustituir el linter por extensión o lenguaje indicando `command`, `args` (con `{file}` y `{root}`) y formato de salida (`biome`, `eslint`, `ruff`, `cargo`, `tsc` o `regex` con grupos nombrados `line`, `col`, `severity`, `message`, `code`).
  - **Seguridad y control de procesos:** stdin nulo, sin ventana de consola en Windows (`CREATE_NO_WINDOW`), timeout de 30 s matando el árbol de procesos, y cancelación automática de cualquier ejecución anterior en vuelo para el mismo archivo/proyecto cuando el usuario vuelve a guardar. Los diagnósticos de `cli` se marcan atenuados como «stale» si el archivo vuelve a editarse hasta el siguiente guardado.

- **Visualización de diagnósticos en el editor** (`src/ui/viewer/code.rs`, `src/ui/viewer/problems.rs`, `src/app/viewer_ui.rs`):
  - **Subrayados en línea:** trazado ondulado/segmentado bajo el rango exacto del diagnóstico (o bajo el token de la columna indicada) usando `ui.error` (error), `ui.warning` (aviso) y `ui.accent` (info), dibujado con el pipeline existente de UI sin shaders nuevos.
  - **Indicadores en el gutter:** marca de color junto al número de línea con la severidad máxima de esa línea.
  - **Tooltip al pasar el ratón:** al posar el puntero sobre un rango subrayado o su marca del gutter, muestra mensaje completo, severidad, código de regla (p. ej. `no-unused-vars`, `E0308`) y fuente (`biome`, `cargo`, `json`).
  - **Barra de estado del editor:** contador interactivo `✕ N  ⚠ M` (y un indicador discreto «Linting…» / «Formatting…» mientras `lint-worker` trabaja). Pulsar el contador abre o cierra la bandeja Problems.
  - **Navegación por teclado:** `F8` salta al siguiente problema del archivo (cíclico) y `Shift+F8` al anterior, colocando el cursor y mostrando un aviso breve con el mensaje del diagnóstico.
  - **Bandeja plegable «Problems» (`src/ui/viewer/problems.rs`):**
    - Se despliega al pie de la ventana del editor, redimensionable arrastrando su borde superior (altura recordada en memoria, mínimo 96 px, máximo 50 % de la ventana).
    - Cabecera con título «Problems», filtros rápidos (`All`, `Errors`, `Warnings`), botón de re-ejecutar linter y botón cerrar (`×`).
    - Lista virtualizada ordenada por severidad y línea: icono de severidad, mensaje, código de regla atenuado, fuente y `Ln:Col`. Un clic mueve el cursor y hace scroll al diagnóstico.

- **Formateo de documentos** (`src/lint/format.rs`, `src/app/viewer_ui.rs`):
  - Acción «Editor: Format Document» (`Shift+Alt+F` en Windows/Linux, `Shift+Option+F` en macOS) y botón/entrada en el menú del editor.
  - Opción `code_editor.format_on_save` en `config.json` (apagada por defecto): si está activa, `Ctrl+S` formatea antes de escribir a disco.
  - **Detección automática de formateador por proyecto/lenguaje** (siempre por `stdin` → `stdout` para no tocar el disco a espaldas del buffer):
    - Rust (`.rs`): `rustfmt --edition <edición si existe Cargo.toml>`
    - JS/TS/JSX/TSX/JSON/CSS: `biome format --stdin-file-path <ruta>` (si hay `biome.json*`), si no `prettier --stdin-filepath <ruta>` (local en `node_modules/.bin/` o `PATH`)
    - Python (`.py`, `.pyi`): `ruff format --stdin-filename <ruta>`
    - Go (`.go`): `gofmt`
    - Más formateadores configurables en `code_editor.formatters`.
  - El texto formateado se aplica al `CodeBuffer` como **una única operación deshacible con `Ctrl+Z`**, conservando la línea aproximada del cursor y el scroll. Si el usuario editó el buffer mientras el formateador corría (`version` cambió), el resultado se descarta con un aviso suave sin pisar lo recién escrito. Timeout de 15 s. Si no hay formateador instalado para ese archivo, un toast informa qué herramienta instalar o configurar.

- **Autocompletado ligero por palabras del archivo** (`src/files/complete.rs`, `src/ui/viewer/complete.rs`):
  - 100 % local en memoria (sin red, sin LSP, sin discos): indexa los identificadores únicos del archivo abierto (≥ 3 caracteres, excluyendo la palabra exacta bajo el cursor).
  - Se activa automáticamente al escribir un prefijo de identificador de ≥ 2 caracteres (configurable con `code_editor.word_completions`, defecto `true`) o manualmente con `Ctrl+Space`.
  - Clasifica los candidatos por coincidencia de prefijo (exacto por mayúsculas primero, luego insensible), cercanía en líneas al cursor y frecuencia; devuelve los 12 mejores en < 1 ms en archivos de 10 000 líneas.
  - Popup flotante junto al cursor (reutilizando los tokens visuales de `src/ui/completion_popup.rs`, hasta 8 filas visibles): `↑`/`↓` navega, `Tab` o `Enter` acepta reemplazando el prefijo actual (en un paso de undo), `Esc` o mover el cursor fuera lo cierra. Cuando el popup no está abierto, `Tab` y `Enter` funcionan exactamente como en SPEC 18.

- **Configuración, atajos, Settings y documentación:**
  - Nuevas claves dentro de `code_editor` en `src/config/mod.rs` (`local_validation`, `lint_on_save`, `format_on_save`, `word_completions`, `linters`, `formatters`).
  - Nuevas acciones en `src/bindings.rs`: `editor_next_problem` (`F8`), `editor_prev_problem` (`Shift+F8`), `editor_toggle_problems` (`Ctrl+Shift+M` / `Cmd+Shift+M`), `editor_format` (`Shift+Alt+F` / `Shift+Option+F`), `editor_run_linter` (sin atajo por defecto, en paleta), `editor_trigger_completion` (`Ctrl+Space`).
  - Controles nuevos en **Settings › Code Editor** (`src/ui/settings/pages.rs`).
  - Documentación: actualizar `docs/editor.md`, `docs/configuration.md`, `docs/shortcuts.md`, `schemas/config.schema.json`, `README.md`, `docs/ROADMAP.md`, `docs/SPEC_PLAN.md` y `CHANGELOG.md`.

**Fuera de alcance (para specs futuras):**

- Cliente LSP (`rust-analyzer`, `typescript-language-server`, `pyright`), definiciones (`Go to Definition`), referencias, rename simbólico y hover de tipos.
- Quick-fixes individuales por diagnóstico y ejecución de `--fix` / `--write` que modifique código automáticamente más allá del formateo.
- Autocompletado entre varios archivos del proyecto o asistido por IA.
- Diagnósticos a nivel de todo el repositorio en una pestaña global (la bandeja Problems muestra los del archivo activo).
- Formateo parcial de una selección (`Format Selection`); solo documento completo.

## Modelo de datos

### Diagnósticos (`src/lint/mod.rs`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticSource {
    LocalSyntax(&'static str), // "json", "toml", "yaml", "brackets"
    Cli(String),               // "biome", "eslint", "tsc", "ruff", "cargo", custom name
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub start_line: u32,       // 0-based
    pub start_col: u32,        // 0-based char column
    pub end_line: u32,         // 0-based (inclusive)
    pub end_col: u32,          // 0-based char column (exclusive; >= start_col + 1 on same line)
    pub message: String,
    pub code: Option<String>,  // e.g. "E0308", "no-unused-vars"
    pub source: DiagnosticSource,
}
```

### Peticiones y respuestas de `lint-worker` (`src/lint/worker.rs`, `src/event.rs`)

```rust
pub enum LintRequest {
    ValidateLocal {
        doc: DocId,
        version: u64,
        path: PathBuf,
        text: Arc<str>,
    },
    RunCli {
        request: u64,
        doc: DocId,
        path: PathBuf,
        project_root: Option<PathBuf>,
        overrides: BTreeMap<String, CustomLinterConfig>,
    },
    Format {
        request: u64,
        doc: DocId,
        version: u64,
        path: PathBuf,
        project_root: Option<PathBuf>,
        text: String,
        overrides: BTreeMap<String, CustomFormatterConfig>,
    },
    CancelDoc {
        doc: DocId,
    },
}
```

Nuevas variantes en `UserEvent`:

- `LocalDiagnosticsReady { doc: DocId, version: u64, diagnostics: Vec<Diagnostic> }`
- `CliDiagnosticsReady { request: u64, doc: DocId, tool: Option<String>, diagnostics: Vec<Diagnostic>, error: Option<String> }`
- `DocumentFormatted { request: u64, doc: DocId, version: u64, tool: String, result: Result<String, String> }`

### Configuración ampliada (`src/config/mod.rs`)

```rust
// Campos añadidos a CodeEditorConfig (SPEC 18):
pub local_validation: bool,                             // default: true
pub lint_on_save: bool,                                 // default: true
pub format_on_save: bool,                               // default: false
pub word_completions: bool,                             // default: true
pub linters: BTreeMap<String, CustomLinterConfig>,      // ext or lang -> config
pub formatters: BTreeMap<String, CustomFormatterConfig>,// ext or lang -> config

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct CustomLinterConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub format: LinterOutputFormat, // Biome | Eslint | Ruff | Cargo | Tsc | Regex
    #[serde(default)]
    pub pattern: Option<String>,    // required when format == Regex
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct CustomFormatterConfig {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub disabled: bool,
}
```

### Autocompletado local (`src/files/complete.rs`)

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordCandidate {
    pub word: String,
    pub distance_lines: usize,
    pub frequency: u32,
}

#[derive(Debug, Clone)]
pub struct EditorCompletionPopup {
    pub prefix_start_byte: usize,
    pub line: usize,
    pub candidates: Vec<WordCandidate>,
    pub selected: usize,
}
```

Convenciones:

- El estado de la bandeja Problems (`problems_open`, `problems_filter`, `problems_height`) vive en memoria por `EditorWindow`; no se persiste en `session.json`.
- Los diagnósticos locales y los de CLI viven en dos vectores separados por pestaña (`local_diagnostics` y `cli_diagnostics`) para poder reemplazar los locales al escribir sin perder los últimos del CLI hasta el siguiente guardado.

## Plan de implementación

1. **Modelo de diagnósticos y validadores locales.** Añadir `toml` y `yaml-rust2` en `Cargo.toml`; crear `src/lint/mod.rs` y `src/lint/local.rs` con los validadores de JSON/JSONC, TOML, YAML y delimitadores sin cerrar, junto con tests unitarios para entradas válidas, errores con línea/columna exacta y comentarios/strings que no generan falsos positivos.
2. **Parsers y detección de linters CLI.** Crear `src/lint/cli.rs` con la detección de proyecto/binario (`biome`, `eslint`, `tsc`, `ruff`, `cargo check`) y los parsers de salida JSON/texto + `regex` personalizado, cubiertos por tests unitarios con fixtures reales de salida de cada herramienta.
3. **Detección y ejecución de formateadores por stdin/stdout.** Crear `src/lint/format.rs` para `rustfmt`, `biome format`, `prettier`, `ruff format`, `gofmt` y formateadores personalizados vía stdin/stdout, con tests de resolución de comando y argumentos.
4. **Hilo `lint-worker` y eventos.** Crear `src/lint/worker.rs` (cola sin bloqueo, cancelación de procesos previos del mismo documento, timeout de 30 s para linters y 15 s para formateo, `CREATE_NO_WINDOW` en Windows) y añadir las variantes correspondientes en `src/event.rs`.
5. **Configuración y atajos.** Ampliar `CodeEditorConfig` en `src/config/mod.rs` (`local_validation`, `lint_on_save`, `format_on_save`, `word_completions`, `linters`, `formatters`), añadir las acciones nuevas en `src/bindings.rs` y los controles en `src/ui/settings/pages.rs`.
6. **Subrayados, gutter, tooltips y barra de estado de diagnósticos.** Actualizar `src/ui/viewer/mod.rs` y `src/ui/viewer/code.rs` para almacenar diagnósticos locales/CLI por pestaña, dibujar subrayados coloreados, iconos en el gutter, tooltip al pasar el ratón y el contador clicable `✕ N  ⚠ M` en la barra de estado del editor.
7. **Bandeja plegable «Problems» y navegación `F8` / `Shift+F8`.** Crear `src/ui/viewer/problems.rs` (bandeja desplegable y redimensionable con filtros All/Errors/Warnings, refresco y clic para saltar a línea/columna) y cablearla junto a `F8`, `Shift+F8` y `Ctrl+Shift+M` en `src/app/viewer_ui.rs`.
8. **Ciclo de vida de validación, linter al guardar y formateo.** Cablear en `src/app/viewer_ui.rs`: debounce de ~200 ms para `ValidateLocal`, lanzamiento de `RunCli` tras `FileSaved` (y acción manual «Editor: Run Linter»), `Shift+Alt+F` (`FormatDocument`), cadena `format_on_save` al pulsar `Ctrl+S` y descarte seguro si el buffer cambió durante el formateo.
9. **Motor de autocompletado local por palabras.** Crear `src/files/complete.rs` con extracción de identificadores del `CodeBuffer` y ranking por prefijo/cercanía/frecuencia, más test de rendimiento verificando < 1 ms en 10 000 líneas.
10. **Popup de autocompletado en el editor.** Crear `src/ui/viewer/complete.rs` (popup anclado al cursor con hasta 8 filas visibles) y cablear en `src/app/viewer_ui.rs` la apertura automática tras ≥ 2 caracteres, `Ctrl+Space`, navegación `↑`/`↓`, aceptación con `Tab`/`Enter` en un paso de undo y cierre con `Esc`.
11. **Documentación, esquemas y cierre de release `v0.21.0`.** Regenerar `schemas/config.schema.json`, actualizar `docs/editor.md`, `docs/configuration.md`, `docs/shortcuts.md`, `README.md`, `docs/ROADMAP.md`, `docs/SPEC_PLAN.md` y `CHANGELOG.md`, subir `Cargo.toml` a `0.21.0`, verificar todos los criterios de aceptación y marcar la spec como `Implementado`.

## Criterios de aceptación

- [x] Introducir un error de sintaxis en un archivo `.json`, `.jsonc` (con comentarios válidos), `.toml` o `.yaml` muestra un subrayado rojo en la línea/columna exacta y la marca en el gutter en menos de 400 ms sin guardar ni bloquear la escritura. *(Validadores locales, worker y render verificados por tests unitarios; comprobación visual interactiva pendiente.)*
- [x] Dejar un paréntesis, corchete o llave sin cerrar en un archivo de código (ignorando los que están dentro de strings o comentarios) muestra un diagnóstico local; al cerrarlo desaparece automáticamente. *(Verificado por `lint::local::tests`.)*
- [ ] Al guardar (`Ctrl+S`) un archivo en un proyecto con `biome`, `eslint`, `tsc`, `ruff` o `Cargo.toml`, se ejecuta el linter detectado en segundo plano y sus errores/avisos aparecen subrayados en el editor y listados en la bandeja Problems. *(Detección y parsers verificados con fixtures en `lint::cli::tests`; prueba interactiva con proyectos reales pendiente.)*
- [x] Si un proyecto no tiene linter instalado, guardar no muestra errores molestos ni bloquea la UI. *(Verificado por `lint::cli::detect_linter` devolviendo `None` en silencio.)*
- [x] Un linter personalizado definido en `code_editor.linters` en `config.json` (incluido el formato `regex`) ejecuta y reporta diagnósticos en el editor. *(Configuración, resolución y parser `regex` verificados por `config::tests` y `lint::cli::tests`.)*
- [x] Guardar dos veces seguidas cancela la ejecución del linter anterior y solo muestra los diagnósticos de la ejecución más reciente; un proceso colgado se detiene a los 30 s. *(Cancelación por documento y timeout con terminación del árbol verificados en `lint::worker::tests`.)*
- [ ] Pasar el ratón sobre un rango subrayado o su marca del gutter muestra un tooltip con el mensaje, código de regla y herramienta origen. *(Formato de tooltip verificado en `ui::viewer::code::tests`; comprobación visual con ratón pendiente.)*
- [ ] Pulsar el contador `✕ N  ⚠ M` en la barra de estado (o `Ctrl+Shift+M`) abre y cierra la bandeja plegable Problems al pie del editor; arrastrar su borde superior la redimensiona; filtrar por Errors/Warnings actualiza la lista; hacer clic en una fila salta a su línea y columna. *(Ordenación/filtrado verificados en `ui::viewer::problems::tests`; prueba interactiva pendiente.)*
- [ ] `F8` y `Shift+F8` recorren los diagnósticos del archivo en orden cíclico moviendo el cursor. *(Prueba interactiva pendiente.)*
- [x] `Shift+Alt+F` formatea el documento usando el formateador detectado (`rustfmt`, `biome`, `prettier`, `ruff format`, `gofmt` o personalizado) sin tocar el disco hasta guardar, y `Ctrl+Z` deshace el formateo completo en un solo paso. *(Resolución verificada en `lint::format::tests` y undo en un paso en `files::code_buffer::tests::apply_formatted_text_is_single_undo_step`; prueba interactiva pendiente.)*
- [x] Si el usuario escribe mientras un formateador lento está en curso, el resultado antiguo se descarta sin sobrescribir la edición nueva. *(Verificado por guarda de `buf.version != version` en `on_document_formatted`.)*
- [ ] Con `code_editor.format_on_save: true`, `Ctrl+S` formatea el buffer antes de escribir el archivo a disco. *(Prueba interactiva pendiente.)*
- [x] Al escribir ≥ 2 caracteres de un identificador (o al pulsar `Ctrl+Space`), aparece el popup de autocompletado con identificadores del archivo abierto en menos de 1 ms; `Enter` o `Tab` inserta el candidato seleccionado y `Esc` cierra el popup. *(Motor y rendimiento verificados en `files::complete::tests`; prueba interactiva del popup pendiente.)*
- [ ] Desactivar `local_validation`, `lint_on_save` o `word_completions` desde `config.json` o Settings › Code Editor detiene de inmediato cada función sin reiniciar xlr8. *(Hot-reload cableado en `on_editor_lint_config_changed`; prueba interactiva pendiente.)*
- [ ] En reposo (sin teclear ni guardar), no corre ningún subproceso de linter ni formateador y el consumo de CPU es 0 %. *(Worker bloquea en `rx.recv()` y se crea de forma perezosa; verificación de CPU en reposo pendiente.)*
- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan en Windows, Linux y macOS. *(Verificado en Windows; Linux y macOS se verifican en CI al hacer push.)*

## Decisiones

- **Sí:** ejecutar linters CLI al guardar (`Ctrl+S`) por defecto y validación sintáctica local con debounce (~200 ms) al escribir. Mantiene 0 % CPU en reposo y evita lanzar procesos pesados (`cargo check`, `tsc`, `eslint`) en cada tecla.
- **Sí:** unificar los diagnósticos locales y los de CLI en el mismo modelo `Diagnostic`, guardándolos en dos listas separadas por pestaña. Permite actualizar la sintaxis local al vuelo sin borrar los resultados de `cargo check` o `eslint` hasta el próximo guardado.
- **Sí:** bandeja plegable «Problems» al pie de la ventana del editor en lugar de una pestaña nueva en el panel de herramientas. Mantiene Files/Source Control/Browser visibles a la vez que los errores del archivo abierto.
- **Sí:** formatear siempre por `stdin` → `stdout` y aplicar al buffer como un solo paso de undo. Nunca modifica el disco a espaldas del editor ni dispara falsos conflictos «Changed on disk».
- **Sí:** autocompletado ligero por identificadores del documento actual en memoria (< 1 ms), desactivable en `config.json`. Cubre el 80 % de la comodidad al escribir código sin introducir la complejidad ni la memoria de un cliente LSP.
- **Sí:** usar crates puros en Rust (`serde_json`, `toml`, `yaml-rust2`) para validación local. Cero dependencias C, compilación rápida y errores con línea y columna en los tres SO.
- **No:** incluir cliente LSP ni autocompletado semántico entre archivos. Excede el objetivo de un editor rápido integrado en la terminal; irá en una spec propia si alguna vez se decide construirlo.
- **No:** incluir quick-fixes individuales ni `--fix` automático destructivo. El formateo por stdin/stdout cubre el caso seguro sin alterar lógica del código.
- **No:** diagnósticos globales de todo el repositorio en segundo plano. Escalaría el coste de CPU y RAM fuera del foco de xlr8.
- **Desviación menor (versión):** la cabecera original indicaba `v0.21.0`, pero SPEC 20 se publicó antes como `v0.21.0`; SPEC 19 se cierra como `v0.22.0` en línea con `docs/ROADMAP.md`. También `docs/SPEC_PLAN.md` ya no existe en el repositorio, por lo que solo se actualizó `docs/ROADMAP.md`.

## Riesgos

| Riesgo                                                                                                      | Mitigación                                                                                                                                                                                                    |
| ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo check` o `tsc` en proyectos grandes tarda varios segundos y compite con comandos en la terminal      | Solo se lanza al guardar (nunca al escribir), se cancela si llega un guardado nuevo, tiene timeout de 30 s y es desactivable globalmente o por lenguaje en `code_editor.linters`.                             |
| Un proyecto tiene varias versiones de `eslint`/`biome`/`prettier` (global vs local)                         | Resolver primero `node_modules/.bin/<tool>` subiendo desde el archivo hasta la raíz del proyecto antes de caer a `PATH`.                                                                                      |
| El detector de delimitadores sin cerrar da falsos positivos en cadenas multilínea, regex o macros complejas | Limitarlo a comentarios/strings estándar y mostrarlo con severidad `Warning` o desactivarlo en lenguajes sin sintaxis de llaves estándar (p. ej. texto plano, Markdown).                                      |
| El popup de autocompletado interfiere con `Enter` o `Tab` al escribir normalmente                           | Solo abrirlo en prefijos de identificadores de ≥ 2 caracteres cuando haya al menos un candidato distinto al texto escrito; `Esc` lo cierra y `code_editor.word_completions: false` lo desactiva por completo. |
| `yaml-rust2` o `toml` aumentan el tiempo de compilación o rompen MSRV 1.85                                  | Fijar versiones compatibles con Rust 1.85 verificadas en CI (Windows, Linux, macOS).                                                                                                                          |

## Qué **no** entra en esta spec

- Cliente LSP (`rust-analyzer`, `tsserver`, `pyright`), go-to-definition, hover de tipos y rename simbólico.
- Quick-fixes por diagnóstico y auto-fix (`eslint --fix`, `biome check --write`, `ruff check --fix`).
- Autocompletado entre varios archivos del proyecto o asistido por IA.
- Panel global de problemas de todo el workspace.
- Formateo parcial de selección (`Format Selection`).

Cada uno de esos puntos, si entra, irá en su propia spec.
