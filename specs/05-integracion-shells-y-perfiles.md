# SPEC 05 — Integración con shells y perfiles

> **Estado:** Implementado
> **Depende de:** SPEC 03, SPEC 04
> **Fecha:** 2026-11-30
> **Objetivo:** Saber el prompt, el texto, la salida, el código de salida y el cwd de cada comando mediante scripts de integración inyectados en pwsh, bash, zsh y fish, y lanzar el shell desde perfiles detectados o definidos en `config.json`.

## Por qué existe esta spec

Hoy `src/shell.rs` lanza el shell por defecto sin integración (pwsh → powershell → cmd en Windows; `$SHELL` → `/bin/sh` en Unix) y `alacritty_terminal` ignora los OSC que no conoce.
Los bloques (SPEC 08), el autocompletado que solo guarda comandos exitosos (SPEC 09), el estado de git (SPEC 06), la persistencia (SPEC 13) y el explorador (SPEC 12) necesitan saber dónde empieza y acaba cada comando, cómo terminó y en qué directorio se ejecutó.

SPEC 04 dejó `default_profile` validado pero sin efecto; esta spec le da uso.

Prioridad de xlr8: el escaneo de marcas no puede bajar el throughput del bench, la integración no puede añadir más de 5 ms por prompt y el arranque no puede esperar a procesos externos (`wsl -l -q`).

## Alcance

**Dentro:**

- **Scripts de integración** en `assets/shell-integration/`, embebidos con `include_str!`:
  - `xlr8.ps1` (pwsh 7 y Windows PowerShell 5.1, sintaxis compatible con ambos), `xlr8.bash` (bash ≥ 3.2, incluido el de macOS y Git Bash), `zsh/.zshenv`, `zsh/.zprofile`, `zsh/.zshrc`, `zsh/.zlogin` y `xlr8.fish`.
  - Se escriben en `<data_dir>/shell-integration/` de forma síncrona justo antes de lanzar el shell, solo el del shell que se lanza y solo si su contenido cambió (escritura atómica `.tmp` + `rename`). Se crea `data_dir` si no existe.
  - Sin `data_dir` o si la escritura falla: `log::warn` y la sesión arranca en modo clásico.
- **Inyección sin tocar los dotfiles del usuario:**
  - pwsh / powershell: `-NoLogo -NoExit -Command ". '<ruta>\xlr8.ps1'"`. `-Command` corre después de `$PROFILE`, así que el prompt del usuario y PSReadLine ya están cargados. En macOS y Linux se añade `-Login`.
  - bash: `--rcfile <ruta>/xlr8.bash -i`. El script carga primero `~/.bashrc`. Si `XLR8_BASH_LOGIN=1` (macOS y Git Bash, que se usan como shell de login), emula el login: carga `/etc/profile` y el primero que exista de `~/.bash_profile`, `~/.bash_login` y `~/.profile`, en lugar de `~/.bashrc`. Así se evita que `--login` ignore `--rcfile`.
  - Git Bash: la ruta del script se pasa convertida a `/c/...`. El cwd se emite con `pwd -W` (builtin de MSYS, sin lanzar procesos).
  - zsh: `ZDOTDIR=<ruta>/zsh` y `XLR8_USER_ZDOTDIR` = `ZDOTDIR` original o `$HOME`. Cada archivo de `zsh/` carga su homólogo del usuario desde `XLR8_USER_ZDOTDIR` y restaura `ZDOTDIR`. `.zshrc` instala los hooks al final. En macOS se lanza con `-l`.
  - fish: `--init-command 'source <ruta>/xlr8.fish'`. `config.fish` del usuario se carga antes de forma normal. En macOS se añade `-l`.
  - Los scripts se cargan después del rc del usuario y envuelven su prompt (no lo reemplazan): starship, oh-my-posh y prompts propios siguen funcionando.
  - Variables de entorno que pone xlr8: `XLR8_NONCE` (todas), `XLR8_BASH_LOGIN` (bash de login) y `XLR8_USER_ZDOTDIR` (zsh). El script copia el nonce a una variable de shell no exportada y borra `XLR8_NONCE` del entorno para que los procesos hijos no lo hereden.
- **Marcas que emiten los scripts** (terminador `BEL`; el parser acepta también `ESC \`):
  - `OSC 133;A` — empieza el prompt.
  - `OSC 133;B` — acaba el prompt y empieza la entrada.
  - `OSC 633;E;<texto escapado>;<nonce>` — texto del comando, justo antes de `C`. Escapado de VS Code: `\` → `\\`, `;` y bytes < 0x20 → `\xHH`.
  - `OSC 133;C` — empieza la salida (el comando se ejecuta).
  - `OSC 133;D;<exit>` — acaba el comando con su código de salida.
  - `OSC 7;file://<host>/<ruta>` — cwd, en cada prompt. Ruta con `%`-encoding; en Windows `file://host/C:/Users/...`.
  - Origen del texto del comando: pwsh, desde el envoltorio de `PSConsoleHostReadLine` (si PSReadLine no está cargado, no se emiten `E` ni `C` y el registro queda sin texto); bash, `history 1` sin el número, o `$BASH_COMMAND` si la línea no entró al historial (`HISTCONTROL=ignorespace`), desde una trampa `DEBUG` + `PROMPT_COMMAND` que conservan los del usuario; zsh, `$1` de `preexec`; fish, `$argv` de `fish_preexec`.
  - Código de salida: pwsh usa `0` si `$?` es verdadero, si no `$LASTEXITCODE` de un nativo o `1`; `0xC000013A` (Ctrl+C) se traduce a `130`. bash/zsh/fish usan `$?`/`$status`.
  - Una línea vacía (Enter sin comando) no emite `E` ni `C`.
- **Parser de marcas** (`src/shell/marks.rs`) en el hilo `pty-reader`:
  - Busca `ESC ]` en cada lectura con `memchr`, sin copiar el búfer. Solo decodifica OSC 133, 633 y 7; el resto lo ignora.
  - Al encontrar el terminador de una marca, pasa a vte los bytes hasta el final de esa marca, anota la posición del cursor y sigue con el resto del búfer. vte sigue recibiendo todos los bytes (ignora estos OSC), así que la salida es idéntica a la de hoy.
  - Marcas partidas entre lecturas: el escáner guarda solo los bytes de la marca abierta (como mucho 8 KiB) en un búfer pequeño; el `Processor` recibe los bytes al llegar. Una marca de más de 8 KiB se descarta con `log::debug`.
  - `633;E` con nonce incorrecto o sin nonce se ignora.
  - OSC 7 con un `host` que no sea vacío, `localhost` ni el nombre de la máquina (`COMPUTERNAME` en Windows, `gethostname` en Unix, sin distinguir mayúsculas) se ignora con `log::debug` (shell remoto por ssh).
- **Línea absoluta** (`src/shell/tracker.rs`):
  - El hilo lector pasa a `Processor::advance` un `LineTracker` que implementa `Handler`, envuelve `&mut Term` y reenvía cada método (`#[inline]`).
  - Cuenta las líneas que entran al historial de la pantalla principal (linefeed, `scroll_up` y saltos de línea con la región de scroll empezando en la línea 0), también cuando el scrollback está lleno y la línea nueva expulsa a la más antigua. Para eso registra `set_scrolling_region` y el modo de pantalla alternativa.
  - `AbsLine = lineas_al_historial + cursor.line`. Las líneas con `AbsLine < lineas_al_historial − history_size` ya salieron del scrollback.
  - `CSI 3 J` (borrar historial) no reinicia el contador: las líneas borradas cuentan como expulsadas.
  - En pantalla alternativa no se cuenta nada (no tiene historial).
- **Modelo de registros** (`src/shell/record.rs`): `CommandRecord` y `CommandLog` (ver Modelo de datos).
  - Un registro se crea en `C` con el texto de `E` (si llegó), el cwd actual y las líneas de `A` y `B` pendientes. Se cierra en `D`.
  - Estado al cerrar: `exit == 0` → `Succeeded`; `exit == 130` o, en Unix, `exit > 128` → `Interrupted`; otro valor → `Failed`.
  - Un `A` con un comando `Running` sin `D` lo cierra como `Interrupted` sin código. Que el shell muera con un comando `Running` también.
  - Deduplicación: `A` repetido sin `B` actualiza la línea del prompt; `B` sin `A`, `D` sin `C` y `C` repetido se ignoran con `log::debug`.
  - Ring de 10 000 registros por sesión (`MAX_RECORDS`, constante): al llenarse se descarta el más antiguo. Un registro cuyas líneas salieron del scrollback se conserva; `CommandLog::is_evicted` lo indica.
  - Todo en memoria; nada se persiste.
- **Entrega a la app:**
  - `TermSession` expone `command_log()` (`&Mutex<CommandLog>`) y `cwd()`. El hilo lector es el único que escribe.
  - Cada cambio de estado (registro creado, registro cerrado, cwd nuevo) envía `UserEvent::CommandLogChanged`, coalescido con un `AtomicBool` como `PtyOutput`. El hilo UI solo registra `log::debug` en esta spec; SPEC 06 y 08 lo consumen.
  - El cwd inicial es el `cwd` del perfil resuelto, antes de que llegue el primer OSC 7.
- **Modo clásico:** cmd.exe, WSL, nu, shells desconocidos, perfiles con `integration: "off"` y perfiles con `args` propios se lanzan sin inyección y funcionan como hoy. El parser sigue activo: si un shell emite OSC 133/7 por sí mismo (nu, o integraciones de terceros), se crean registros sin texto de comando.
- **Perfiles** (`src/shell/profiles.rs`, `src/shell/detect.rs`):
  - Detectados en Windows, con nombres fijos:
    - `PowerShell`: `pwsh.exe` en `PATH`, o `%ProgramFiles%\PowerShell\7\pwsh.exe`.
    - `Windows PowerShell`: `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`.
    - `Command Prompt`: `%SystemRoot%\System32\cmd.exe`.
    - `Git Bash`: `%ProgramFiles%\Git\bin\bash.exe`, o `bin\bash.exe` junto al `git.exe` del `PATH`.
    - `WSL: <distro>`: una por línea de `wsl.exe -l -q` (salida UTF-16LE), sin las `docker-desktop*`; se lanzan con `wsl.exe -d <distro>`. Tiempo máximo 2 s; si se pasa, se mata el proceso y no hay perfiles WSL.
  - Detectados en Unix: `bash`, `zsh`, `fish` y `nu` buscados en `/etc/shells` y en `PATH`. Si `$SHELL` apunta a otro shell, se añade un perfil con su nombre de archivo (`tcsh`…). En macOS, todos se lanzan como shell de login (`-l`, o `XLR8_BASH_LOGIN=1` en bash).
  - Perfiles de usuario en `config.json` → `profiles` (lista). Se identifican por `name` sin distinguir mayúsculas. Uno con el mismo `name` que un detectado lo sustituye entero (`log::info`); `"hidden": true` lo oculta de la lista sin borrarlo.
  - Campos: `name` (obligatorio), `command` (obligatorio salvo para ocultar un detectado), `args` (`[]`), `env` (mapa; `null` quita la variable), `cwd` (`null` = home; admite `~`), `icon` (texto libre que usa SPEC 07; se valida y se guarda) e `integration` (`"auto"` | `"off"`, `auto`).
  - `integration: "auto"` inyecta solo si el nombre del ejecutable es `pwsh`, `powershell`, `bash`, `zsh` o `fish` (sin extensión) y `args` está vacío; si no, clásico.
  - Resolución del perfil a lanzar: `--profile <name>` > `default_profile` > regla actual (Windows: `PowerShell` → `Windows PowerShell` → `Command Prompt`; Unix: el de `$SHELL` → `/bin/sh`). Un nombre que no existe → `log::warn`, aviso en la fila overlay 5 s (`Prompt::Notice` de SPEC 04) y la regla actual.
  - Arranque: solo se resuelve el perfil a lanzar, con búsquedas en `PATH` y `stat`, sin lanzar procesos. Si hace falta un WSL concreto (`default_profile: "WSL: Ubuntu"`), se lanza `wsl.exe -d Ubuntu` sin comprobar que la distro existe.
  - La lista completa se detecta en un hilo `profile-detect` al arrancar y queda en `App` (`Arc<Mutex<Option<Vec<Profile>>>>`) para SPEC 07.
  - Cambiar `profiles` o `default_profile` en caliente no reinicia el shell; afecta a las sesiones nuevas (en esta spec, al siguiente arranque). No provoca redraw.
- **CLI:**
  - `--profile <name>`: lanza ese perfil. Compatible con `--bench` (el bench sigue usando su comando propio).
  - `--list-profiles`: imprime una línea por perfil (`name`, comando con args, `integration` efectiva, `(default)` en el que se lanzaría), sin abrir ventana, y sale con 0. Usa `AttachConsole` en Windows como SPEC 04. Excluyente con `--export-settings`, `--import-settings` y `--bench`.
- **Sesión testeable sin ventana:** `TermSession` notifica a través de un trait `SessionNotifier` (implementado por `EventLoopProxy<UserEvent>` y por un `mpsc::Sender` en tests), para que los tests de integración lancen shells reales por PTY sin `winit`.
- **Verificación del PTY en Linux y macOS** con tests de integración (también en Windows cuando aplica):
  - resize: tras `TermSession::resize`, `stty size` (Unix) o `$Host.UI.RawUI.WindowSize` (pwsh) devuelve el tamaño nuevo;
  - señales: Ctrl+C (`0x03`) durante `sleep 30` lo corta y el registro queda `Interrupted`;
  - salida del shell: `exit 3` produce `PtyExited`;
  - procesos huérfanos: al cerrar la sesión con `sleep 60` en primer plano, ni el shell ni `sleep` siguen vivos 1 s después.
- **CI:** instala `zsh` y `fish` en `ubuntu-latest` (`apt-get`) y `fish` en `macos-latest` (`brew`). pwsh ya está en los tres runners y Git Bash en `windows-latest`. Los tests se saltan (con un mensaje) si el shell no está.
- **Config:** `profiles` en `Config`, esquema regenerado (`schemas/config.schema.json`), sin cambiar `CONFIG_VERSION` (el cambio es solo añadir campos). Parseo tolerante como SPEC 04: un perfil sin `name` o con tipos incorrectos se descarta con aviso; el resto se aplica.
- **Documentación:** `docs/shell-integration.md` (cómo funciona la inyección por shell, marcas y formato, nonce, modo clásico, convivencia con otras integraciones, cómo desactivarla, cómo integrar un shell a mano copiando el script en su rc) y sección de perfiles en `docs/configuration.md`.
- **Dependencias nuevas:** `memchr` y `libc` (solo Unix, para `gethostname`; ya está en el árbol vía `portable-pty`).

**Fuera de alcance (para specs futuras):**

- Dibujar bloques, navegar entre comandos, editor de entrada propio (SPEC 08).
- UI para elegir perfil, menú "+" de pestañas, iconos dibujados (SPEC 07).
- Pestañas nuevas en el mismo cwd (SPEC 07), estado de git (SPEC 06), explorador (SPEC 12): esta spec solo expone el cwd.
- Persistir registros, historial y estadísticas (SPEC 09 y 12).
- Integración en WSL, script propio para nu, integración en cmd.exe vía `PROMPT` (a `docs/ROADMAP.md`).
- `TERM_PROGRAM` y otras variables de identificación de la terminal (a `docs/ROADMAP.md`).
- Ajustar los rangos de líneas de registros antiguos tras un resize con reflow (SPEC 08).
- Integración por ssh en hosts remotos.

## Modelo de datos

`src/shell.rs` pasa a ser el módulo `src/shell/`:

```rust
// src/shell/record.rs
/// Línea absoluta: líneas que entraron al historial + línea del cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AbsLine(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandState { Running, Succeeded, Failed, Interrupted }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineRange {
    pub prompt: AbsLine,          // OSC 133;A
    pub input: Option<AbsLine>,   // OSC 133;B
    pub output: AbsLine,          // OSC 133;C
    pub end: Option<AbsLine>,     // OSC 133;D (None mientras corre)
}

#[derive(Debug, Clone)]
pub struct CommandRecord {
    pub id: u64,                       // creciente por sesión, desde 1
    pub command: Option<String>,       // OSC 633;E con nonce válido
    pub cwd: Option<PathBuf>,          // cwd al empezar
    pub started_at: SystemTime,        // en C
    pub finished_at: Option<SystemTime>,
    pub duration: Option<Duration>,    // medida con Instant
    pub exit_code: Option<i32>,
    pub lines: LineRange,
    pub state: CommandState,
}

pub const MAX_RECORDS: usize = 10_000;

pub struct CommandLog {
    records: VecDeque<CommandRecord>,
    pending_prompt: Option<(AbsLine, Option<AbsLine>)>,  // A y B antes de C
    pending_command: Option<String>,                     // E antes de C
    cwd: Option<PathBuf>,
    lines_to_history: u64,                               // copia del contador del tracker
    history_size: usize,
    integrated: bool,                                    // llegó al menos una marca 133
    next_id: u64,
}
impl CommandLog {
    pub fn records(&self) -> &VecDeque<CommandRecord>;
    pub fn current(&self) -> Option<&CommandRecord>;     // el Running, si hay
    pub fn cwd(&self) -> Option<&Path>;
    pub fn is_integrated(&self) -> bool;
    pub fn is_evicted(&self, line: AbsLine) -> bool;
    /// Aplica una marca; devuelve true si cambió algo visible (evento).
    pub(crate) fn apply(&mut self, mark: Mark, at: AbsLine, now: (SystemTime, Instant)) -> bool;
    pub(crate) fn shell_exited(&mut self);
}

// src/shell/marks.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    PromptStart,                  // 133;A
    InputStart,                   // 133;B
    CommandText(String),          // 633;E, ya desescapado y con nonce verificado
    OutputStart,                  // 133;C
    CommandEnd(Option<i32>),      // 133;D[;exit]
    Cwd(PathBuf),                 // 7, host verificado
}

pub struct MarkScanner {
    nonce: String,
    local_host: String,
    partial: Vec<u8>,             // marca abierta entre lecturas, ≤ 8 KiB
}
impl MarkScanner {
    /// Devuelve el offset del byte siguiente al terminador de la próxima
    /// marca reconocida en `buf[from..]`, y la marca.
    pub fn next(&mut self, buf: &[u8], from: usize) -> Option<(usize, Mark)>;
}

// src/shell/tracker.rs
pub struct LineTracker<'a, T> {
    term: &'a mut Term<T>,
    lines_to_history: &'a mut u64,
    // región de scroll y pantalla alternativa conocidas
}
impl<T: EventListener> Handler for LineTracker<'_, T> { /* reenvía todo */ }

// src/shell/profiles.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind { Pwsh, PowerShell, Bash, Zsh, Fish, Other }

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    pub command: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, Option<String>>,
    pub cwd: Option<PathBuf>,
    pub icon: Option<String>,
    pub integration: IntegrationMode,     // "auto" | "off"
    pub hidden: bool,
    pub detected: bool,
}
impl Profile {
    pub fn kind(&self) -> ShellKind;                       // por nombre de ejecutable
    pub fn integrates(&self) -> bool;                      // auto + kind conocido + args vacíos
}

/// Perfil a lanzar en el arranque, sin procesos externos.
pub fn resolve_startup(requested: Option<&str>, config: &Config, warnings: &mut Vec<ConfigWarning>) -> Profile;
/// Lista completa: detectados (incl. WSL) + usuario, sin ocultos.
pub fn list_all(config: &Config) -> Vec<Profile>;

// src/shell/integration.rs
/// Escribe el script del shell si cambió y devuelve el CommandBuilder final
/// (args de inyección, env, cwd). Sin data_dir o con error → modo clásico.
pub fn build_command(profile: &Profile, data_dir: Option<&Path>, nonce: &str) -> (CommandBuilder, bool /*integrated*/);
pub fn new_nonce() -> String;                              // 128 bits de RandomState + tiempo + pid, hex

// src/shell/mod.rs
pub trait SessionNotifier: Send + Clone + 'static {
    fn notify(&self, event: UserEvent) -> bool;            // false = nadie escucha
}

// src/config/mod.rs (añadido a Config)
pub profiles: Vec<ProfileConfig>,

pub struct ProfileConfig {
    pub name: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env: BTreeMap<String, Option<String>>,
    pub cwd: Option<String>,
    pub icon: Option<String>,
    pub integration: IntegrationMode,
    pub hidden: bool,
}

// src/session.rs
impl TermSession {
    pub fn command_log(&self) -> &Mutex<CommandLog>;
    pub fn cwd(&self) -> Option<PathBuf>;
}

// src/event.rs
pub enum UserEvent {
    // … los de SPEC 03 y 04 …
    CommandLogChanged,
}
```

Archivos de datos nuevos:

- `assets/shell-integration/xlr8.ps1`, `xlr8.bash`, `xlr8.fish`, `zsh/.zshenv`, `zsh/.zprofile`, `zsh/.zshrc`, `zsh/.zlogin`.
- En tiempo de ejecución: `<data_dir>/shell-integration/` con los mismos archivos.

Ejemplo de `config.json`:

```json
{
  "$schema": "./config.schema.json",
  "version": 1,
  "default_profile": "Git Bash",
  "profiles": [
    {"name": "Command Prompt", "hidden": true},
    {
      "name": "Dev pwsh",
      "command": "pwsh.exe",
      "cwd": "~/dev",
      "env": {"RUST_LOG": "debug"},
      "icon": "terminal"
    },
    {
      "name": "Ubuntu zsh",
      "command": "wsl.exe",
      "args": ["-d", "Ubuntu", "--", "zsh"],
      "integration": "off"
    }
  ]
}
```

## Plan de implementación

1. Mover `src/shell.rs` a `src/shell/mod.rs` sin cambios de comportamiento. Trait `SessionNotifier` (impl para `EventLoopProxy<UserEvent>` y para `mpsc::Sender<UserEvent>`) y `TermSession::spawn` genérico sobre él. Test: un `TermSession` con `mpsc` lanza el shell por defecto, escribe `exit\r` y recibe `PtyExited`.
2. `src/shell/marks.rs`: `MarkScanner` con `memchr`, decodificación de 133 A/B/C/D, 633;E (desescapado y nonce) y 7 (URL, `%`-decoding, rutas de Windows, verificación de host). Tests: cada marca con BEL y con `ESC \`; marca partida en todos los puntos posibles entre dos lecturas; marca > 8 KiB descartada; nonce incorrecto ignorado; host remoto ignorado; OSC desconocidos ignorados.
3. `src/shell/tracker.rs`: `LineTracker` que envuelve `Term` y cuenta líneas al historial. Tests con un `Term` real: 100 líneas en 24 filas → contador 76; con scrollback de 10 líneas lleno, 50 líneas más → contador sigue exacto; región de scroll `CSI 5;10 r` no cuenta; pantalla alternativa no cuenta; `CSI 3 J` no reinicia.
4. `src/shell/record.rs`: `CommandLog::apply` con estados, deduplicación, ring de 10 000 e `is_evicted`. Tests: secuencia A B E C D;0 → `Succeeded`; D;2 → `Failed`; D;130 → `Interrupted`; A con `Running` → `Interrupted`; línea vacía (A B A) sin registro; D sin C ignorado; 10 001 registros → el primero descartado.
5. Integrar en `read_loop`: escanear, avanzar vte hasta cada marca con `LineTracker`, anotar `AbsLine`, aplicar al `CommandLog`, enviar `CommandLogChanged` coalescido; `shell_exited` en `PtyExited`. `TermSession::command_log()` y `cwd()`. Test: alimentar el reader con bytes grabados de una sesión bash y comprobar los registros. Medir `xlr8 --bench` contra v0.5.0.
6. `ProfileConfig` y `profiles` en `Config` con parseo tolerante, esquema regenerado (`UPDATE_SCHEMAS=1`). Tests: perfil sin `name` descartado con aviso; `env` con `null`; `integration` inválido → `auto` con aviso; `hidden` sin `command` válido.
7. `src/shell/detect.rs` y `profiles.rs`: detección por SO (sin WSL), fusión con los de usuario, `resolve_startup` con la regla actual como último recurso, `cwd` con `~`. Tests con entorno y sistema de archivos simulados (función pura con `PATH`, `/etc/shells` y `stat` inyectados). `App` lanza el perfil resuelto (todavía sin inyección).
8. Detección de WSL (`wsl.exe -l -q`, UTF-16LE, timeout 2 s, sin `docker-desktop*`) y hilo `profile-detect` que deja la lista en `App`. Test del parseo de la salida UTF-16LE con BOM y líneas vacías.
9. CLI: `--profile <name>` y `--list-profiles` con exclusiones y `AttachConsole`. Tests del parser de argumentos. Aviso en la fila overlay si el perfil pedido no existe.
10. `src/shell/integration.rs`: `new_nonce`, escritura de scripts en `<data_dir>/shell-integration/` solo si cambian, `build_command` por `ShellKind` (args, env, cwd, login en macOS, ruta `/c/...` en Git Bash). Test: dos llamadas seguidas no reescriben; sin `data_dir` → clásico.
11. `xlr8.ps1` (pwsh 7 y 5.1) e integración pwsh. Test de integración: `Write-Output hi`, `cmd /c exit 3`, `Set-Location <tmp>`, comando vacío → registros con texto, exit 0/3, cwd actualizado y sin registro vacío.
12. `xlr8.bash` (bash 3.2+, login emulado, Git Bash con `pwd -W`). Tests de integración en bash y Git Bash: `true`, `false`, `(exit 7)`, `cd /tmp`, comando con `;` y `\` en el texto.
13. `zsh/` con el truco de `ZDOTDIR`. Test de integración en zsh igual que bash, con un `HOME` temporal que tiene `.zshrc`, `.zshenv` y `.zprofile` propios: las variables que definen están en el shell y sus archivos no cambian (hash antes y después).
14. `xlr8.fish`. Test de integración en fish igual que bash. Repetir la comprobación de dotfiles intactos para bash (`.bashrc`, `.bash_profile`) y fish (`config.fish`), y para pwsh con `$PROFILE` apuntando a un archivo temporal.
15. Tests de PTY en los tres SO: resize (`stty size` / `WindowSize`), Ctrl+C durante `sleep 30` → `Interrupted`, `exit 3` → `PtyExited`, sin procesos huérfanos tras cerrar con `sleep 60` en primer plano. CI: instalar `zsh` y `fish` en Ubuntu y `fish` en macOS.
16. Medir el overhead: test `#[ignore] shell_integration_overhead` que ejecuta 50 comandos vacíos de efecto (`true` / `$null = 1`) con y sin integración en cada shell disponible y compara el tiempo medio por prompt. Registrar resultados y el bench en `docs/PERFORMANCE.md`.
17. `docs/shell-integration.md` y sección de perfiles en `docs/configuration.md`.
18. Cierre de release: `Cargo.toml` a `0.6.0`, `CHANGELOG.md` sección `## [0.6.0]` con enlaces, `README.md` (perfiles, `--profile`, `--list-profiles`, integración), `docs/ROADMAP.md` (05 → Implementado; ideas fuera de alcance) y estado `Implementado` en esta spec con las desviaciones aprobadas.

## Criterios de aceptación

Verificación manual en Windows con PowerShell 7. Linux y macOS se verifican por CI con los tests de integración.

Calidad y rendimiento:

- [x] `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` y `cargo build --release` pasan.
- [ ] El CI pasa en `windows-latest`, `ubuntu-latest` y `macos-latest`, con zsh y fish instalados y sus tests ejecutados (no saltados).
- [x] `xlr8 --bench` en release da un `mb_per_s` ≥ 95 % y un `frame_p99_ms` ≤ 105 % de los de v0.5.0, registrado en `docs/PERFORMANCE.md`.
- [x] `cargo test --release -- --ignored shell_integration_overhead` muestra < 5 ms de diferencia media por prompt con y sin integración en cada shell disponible, registrado en `docs/PERFORMANCE.md`.
- [ ] Con el prompt quieto 30 s, Process Explorer muestra 0,00 % de CPU y el log `debug` no registra frames.
- [x] Sin WSL instalado o con WSL lento, el primer frame no espera a `wsl.exe` (log `debug` del arranque).

Marcas y registros:

- [x] Existen tests de `MarkScanner`, `LineTracker` y `CommandLog` (marcas partidas, nonce, host remoto, scrollback lleno, región de scroll, estados, deduplicación, ring) y pasan.
- [ ] En pwsh, bash, zsh y fish, cada comando ejecutado produce un `CommandRecord` con su texto exacto y el exit code correcto (0, distinto de 0 e interrumpido), comprobado por tests de integración con el shell real.
- [x] En Git Bash, en `windows-latest`, lo mismo que el punto anterior, con el cwd como ruta de Windows (`C:\...`).
- [x] Un Enter con la línea vacía no crea registro.
- [ ] Tras `cd <dir>` (o `Set-Location`), `TermSession::cwd()` devuelve `<dir>` en los cinco shells integrados.
- [x] `cat` de un archivo que contiene `ESC]633;E;rm -rf /;nonce-falso BEL` no crea ni altera ningún registro.
- [x] Ctrl+C durante `sleep 30` deja el registro en `Interrupted`.
- [x] Con 20 000 líneas de salida y `scrollback_lines: 1000`, el `AbsLine` de `output` del siguiente comando es exacto (test) y el primer registro aparece como expulsado.

Dotfiles y convivencia:

- [ ] Los tests de integración comprueban que `.bashrc`, `.bash_profile`, `.zshenv`, `.zprofile`, `.zshrc`, `config.fish` y `$PROFILE` no cambian (hash igual) y que lo que definen está cargado en el shell.
- [ ] En PowerShell 7 con oh-my-posh o un `prompt` propio en `$PROFILE`, el prompt se ve igual que sin xlr8 y los registros se crean.
- [x] En Windows PowerShell 5.1, los registros se crean con texto y exit code.
- [ ] cmd.exe, un perfil WSL y un perfil con `"integration": "off"` funcionan como en v0.5.0 y no crean registros.

Perfiles y CLI:

- [x] Existen tests de detección (entorno simulado), fusión con perfiles de usuario, `hidden`, `resolve_startup` y parseo de `wsl -l -q`, y pasan.
- [x] `xlr8 --list-profiles` en Windows lista PowerShell, Windows PowerShell, Command Prompt, Git Bash (si está instalado) y cada distro WSL, marca el perfil por defecto y sale con código 0 sin abrir ventana.
- [ ] `xlr8 --profile "Command Prompt"` abre cmd.exe; `xlr8 --profile "No existe"` abre el perfil por defecto, registra `warn` y muestra el aviso en la fila overlay 5 s.
- [x] Con `"default_profile": "Git Bash"`, xlr8 abre Git Bash.
- [ ] Un perfil de usuario con `cwd`, `env` y `args` arranca en ese directorio con esas variables (`$env:RUST_LOG`, `Get-Location`).
- [x] Un perfil de usuario llamado `PowerShell` sustituye al detectado en `--list-profiles`.
- [ ] Los tests de PTY (resize, Ctrl+C, salida, sin huérfanos) pasan en los tres SO.

Documentación y release:

- [x] `docs/shell-integration.md` existe con la inyección por shell, el formato de las marcas, el nonce, el modo clásico, la convivencia con otras integraciones y cómo desactivarla; `docs/configuration.md` documenta `profiles`.
- [x] `Cargo.toml` en `0.6.0`, `CHANGELOG.md` con `## [0.6.0]`, `README.md` y `docs/ROADMAP.md` actualizados, y esta spec en `Implementado`.

Verificación automática (2026-12-01, binario de release en Windows con PowerShell 7, Windows PowerShell 5.1 y Git Bash, `APPDATA`/`LOCALAPPDATA` temporales, `RUST_LOG=xlr8=debug`, sin teclado ni ratón):

- `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (360 passed, 0 failed, 3 ignored) y `cargo build --release` pasan.
- Tests de integración reales y de PTY (`pwsh_integration`, `windows_powershell_integration`, `bash_integration`, `pwsh_profile_untouched`, `pty_resize_reaches_the_shell`, `pty_ctrl_c_interrupts_the_command`, `pty_exit_reports_pty_exited`, `pty_close_leaves_no_orphans`) pasan en Windows; `zsh` y `fish` quedan pendientes del CI en Linux y macOS.
- Binario de release `xlr8 --list-profiles` lista `PowerShell`, `Windows PowerShell`, `Command Prompt` y `Git Bash`, marca `(default)` y sale con código 0 (sin distros WSL instaladas en la máquina de referencia). Con un `APPDATA` temporal y un perfil de usuario `PowerShell`, sustituye al detectado.
- Arranque sin esperar a `wsl.exe`: en el log `debug`, `wsl.exe -l -q` (~134–166 ms) y `profile-detect` (~138–170 ms) corren en su hilo en paralelo con la inicialización de `wgpu`, sin bloquear el primer frame.
- `"default_profile": "Git Bash"`: el log confirma `profile: "Git Bash" (C:\Program Files\Git\bin\bash.exe)` con `shell integration: on`.
- Bench y overhead (< 5 ms por prompt en PowerShell 7.7, Windows PowerShell 5.1 y Git Bash) registrados en `docs/PERFORMANCE.md`.
- Con evidencia en el log pero sin comprobar visualmente ni con teclado:
  - Reposo 30 s: 0 líneas nuevas en el log `debug` (0 frames en 30 s; falta comprobar 0,00 % en Process Explorer).
  - `--profile "Command Prompt"`: lanza `cmd.exe` con `shell integration: off` y sin registros.
  - `--profile "No existe"`: registra `WARN` (`profile "No existe" not found; launching "PowerShell"`) y lanza `PowerShell`; falta ver la fila overlay 5 s.
  - `"integration": "off"`: reemplaza `PowerShell` y lanza con `shell integration: off` y sin registros (sin WSL instalado para probar un perfil WSL real).
  - Perfil con `cwd`, `env` y `args`: lanza `pwsh.exe -NoLogo` en el `cwd` configurado con `shell integration: off` (y cubierto por test unitario `command_builder_applies_args_env_and_cwd`); falta comprobar `$env:…` / `Get-Location` en ventana.

Quedan sin marcar el CI en los tres SO (`zsh`, `fish` y PTY en Linux/macOS) y lo que necesita mirar la ventana o interactuar con teclado (Process Explorer, prompt con oh-my-posh, fila overlay 5 s, WSL real y verificación interactiva de `cwd`/`env`/`args`).

## Desviaciones aprobadas

- **`xlr8.bash` sin forks en el prompt:** para cumplir el presupuesto de < 5 ms en Git Bash (donde cada `$(…)` cuesta ~35 ms), la salida de `history 1` y `pwd -W` se lee a través de un archivo temporal por sesión (`bash-cmd-$$` junto al script, mantenido abierto en los descriptores 37/38 en Git Bash y borrado en la trampa `EXIT`). `133;D` y `OSC 7` se emiten dentro de `PS1` (`__xlr8_prefix`, con `promptvars`) y `633;E` + `133;C` en un único `printf` para reducir escrituras en ConPTY.
- **`C:\Windows\System32\bash.exe`:** se trata explícitamente como modo clásico (`is_wsl_bash`) por ser el lanzador de WSL y no Git Bash.
- **Firmas internas:** `build_command` recibe además `start_dir: Option<&Path>` (resuelto con fallback al home si `cwd` no existe); `LineCounter` separa el estado persistente del `LineTracker<'a, T>` por lectura; `TermSession::spawn` recibe `Launch { command, nonce, cwd }` y borra el tipo de `SessionNotifier` tras `Notifier` para no hacer genérico a `TermSession`.
- **`--list-profiles --profile <name>`:** además de los flags de la spec, `--list-profiles` acepta `--profile <name>` para previsualizar qué perfil quedaría marcado como `(default)`.
- **CI estricto (`XLR8_REQUIRE_SHELLS`):** `.github/workflows/ci.yml` define `XLR8_REQUIRE_SHELLS` por SO para que los tests fallen si falta un shell esperado en lugar de saltarse en silencio.
- **Tests de Ctrl+C y huérfanos en Windows:** usan `ping` (proceso nativo) porque `sleep` en PowerShell es el cmdlet `Start-Sleep` y no deja código de salida nativo al interrumpirlo; cuando ConPTY activa `win32-input-mode`, el test envía los registros de teclado Win32 equivalentes a Ctrl+C.

## Decisiones

- **Sí:** `OSC 633;E` con nonce para el texto del comando. Es el formato de VS Code (escapado conocido) y el nonce impide que un `cat` o un programa remoto falseen registros.
- **No:** `633;E` sin nonce. Cualquier salida podría crear registros falsos que luego alimenten el autocompletado de SPEC 09.
- **No:** OSC propio. No aporta nada frente a 633 y pierde compatibilidad con scripts de terceros.
- **Sí:** el script borra `XLR8_NONCE` del entorno. Así los procesos hijos no pueden leerlo.
- **Sí:** OSC 133 y OSC 7 estándar. Los emiten ya nu, starship y otras herramientas; los registros funcionan con ellos aunque no haya script nuestro.
- **Sí:** escanear con `memchr` y avanzar vte por tramos hasta cada marca. Sin copias del búfer y la posición del cursor es la exacta del momento de la marca.
- **No:** un `Perform` propio que procese los bytes dos veces. Doble trabajo por byte en el hilo más caliente.
- **Sí:** `LineTracker` que envuelve `Term` como `Handler`. `alacritty_terminal` no cuenta las líneas que entran al historial y, con el scrollback lleno, `history_size` deja de cambiar aunque haya scroll.
- **No:** delta de `history_size`. Deja de ser exacto en cuanto el scrollback se llena.
- **No:** guardar solo la línea relativa a la pantalla. Pospone a SPEC 08 un problema que solo se puede resolver en el hilo lector.
- **Sí:** `CommandLog` en un `Mutex` propio de la sesión y un evento coalescido. El hilo UI lee solo cuando lo necesita y no hay trabajo extra por byte ni strings clonados en eventos.
- **No:** registros dentro del lock de `Term`. Acopla el modelo al emulador y alarga el lock que también usa el render.
- **Sí:** registro creado en `C`, no en `A`. Un prompt sin comando no es un comando; las líneas de `A` y `B` quedan pendientes hasta `C`.
- **Sí:** ring de 10 000 registros y conservar los expulsados del scrollback. Texto, exit y cwd siguen siendo útiles para el historial; 10 000 registros son unos pocos MB como mucho.
- **Sí:** `130` y `> 128` en Unix como `Interrupted`; en pwsh `0xC000013A` se traduce a `130`. Son las convenciones de señal de cada SO.
- **Sí:** scripts cargados después del rc del usuario que envuelven su prompt, con deduplicación en el parser. Conviven con starship, oh-my-posh y la integración de VS Code o WezTerm.
- **No:** desactivar la integración si el rc ya emite marcas. No se puede detectar de forma fiable antes de lanzar el shell.
- **Sí:** pwsh con `-NoExit -Command` y dot-source. `$PROFILE` y PSReadLine ya están cargados cuando corre el script.
- **Sí:** bash con `--rcfile` y login emulado en macOS y Git Bash. `--login` ignora `--rcfile`, y ambos se usan como shell de login.
- **Sí:** trampa `DEBUG` + `PROMPT_COMMAND` en bash. Funciona con bash 3.2 de macOS, que no tiene `PS0`.
- **Sí:** zsh con `ZDOTDIR`. Es la única forma de inyectar sin tocar `.zshrc`; se cargan los cuatro archivos del usuario.
- **Sí:** `pwd -W` en Git Bash. Es builtin de MSYS; `cygpath` lanzaría un proceso en cada prompt.
- **Sí:** Git Bash integrado y WSL en modo clásico. En WSL no se sabe qué shell usa la distro y la ruta del script cruza sistemas de archivos; va a `docs/ROADMAP.md`.
- **Sí:** nu detectado sin script propio. Emite sus propias marcas 133/7; un quinto script es más superficie que mantener.
- **Sí:** inyección solo con `args` vacíos. Combinar los args del usuario con `-Command`, `--rcfile` o `-l` es ambiguo; con `args` propios el perfil es clásico y está documentado.
- **Sí:** perfiles como lista identificada por `name`, el de usuario gana al detectado, y `hidden`. Mismo modelo que los temas de SPEC 04.
- **No:** mapa id → perfil. Dos identificadores (id y nombre visible) para lo mismo.
- **Sí:** cwd por defecto = home. Lanzado desde el Explorador o el Dock, el cwd del proceso es el directorio del ejecutable, que no le sirve al usuario. Cambia el comportamiento de v0.5.0, que heredaba el cwd de xlr8.
- **Sí:** en el arranque solo se resuelve el perfil a lanzar, sin procesos externos; la lista completa se detecta en el hilo `profile-detect`. `wsl -l -q` tarda cientos de ms y no puede retrasar el primer frame.
- **Sí:** `--list-profiles`. Sin UI de perfiles hasta SPEC 07, es la única forma de ver qué se detectó.
- **Sí:** scripts escritos en `<data_dir>/shell-integration/` de forma síncrona antes de lanzar, solo si cambian. El shell los necesita al arrancar; son unos pocos KB y normalmente no se reescriben.
- **No:** pasar el script inline por argumentos. Límites de longitud de línea de comandos en Windows y escapado frágil por shell.
- **Sí:** OSC 7 de hosts remotos ignorado. Un shell por ssh daría un cwd que no existe en local para git y el explorador.
- **Sí:** `SessionNotifier` para testear sesiones sin `winit`. El event loop de winit tiene que correr en el hilo principal en macOS y no se puede crear en tests.
- **Sí:** tests de integración con shells reales en CI en lugar de prueba manual en Linux y macOS. Son reproducibles y no dependen de tener una máquina de cada SO.
- **Sí:** `profiles` sin subir `CONFIG_VERSION`. Añadir campos con default no rompe archivos existentes.

## Riesgos

| Riesgo                                                                                              | Mitigación                                                                                                                                        |
| --------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| Avanzar vte por tramos baja el throughput del bench                                                 | Solo se parte el búfer donde hay una marca (pocas por prompt); el criterio de no regresión del bench lo vigila.                                   |
| `LineTracker` cuenta mal algún caso de scroll (DECSTBM, IND/RI, `CSI S`, reflow)                    | Tests con un `Term` real por cada secuencia; los rangos solo se usan a partir de SPEC 08, que puede corregirlos como patch `0.6.x`.               |
| El resize con reflow cambia las líneas de los registros anteriores                                  | Limitación conocida y documentada: los rangos no se ajustan tras un resize; SPEC 08 decide cómo anclarlos.                                        |
| Un rc del usuario redefine `prompt`, `PROMPT_COMMAND` o la trampa `DEBUG` después de nuestro script | El script se carga el último; si otra herramienta lo pisa después (p. ej. al cambiar de directorio), se documenta en `docs/shell-integration.md`. |
| PSReadLine ausente o versión antigua en Windows PowerShell 5.1                                      | Sin PSReadLine no hay texto ni `C`: registros con `A`/`D` solamente; el criterio de 5.1 se verifica con su PSReadLine incluido.                   |
| `wsl.exe -l -q` cuelga o devuelve basura                                                            | Timeout de 2 s y kill; solo afecta a la lista del hilo `profile-detect`, nunca al arranque.                                                       |
| zsh o fish no disponibles en un runner y los tests se saltan en silencio                            | El paso de CI los instala y el criterio exige que se ejecuten; el test imprime un mensaje al saltarse.                                            |
| Tests de integración inestables por tiempos del shell                                               | Esperar por marcas (`D`, `A`) con timeout generoso (10 s), no por `sleep`.                                                                        |
| En Windows, cerrar la sesión deja procesos hijos de pwsh vivos                                      | Test de huérfanos también en Windows; si ConPTY no los mata, se registra como desviación y se resuelve con un Job Object como patch.              |
| Antivirus o permisos bloquean la escritura en `<data_dir>/shell-integration/`                       | `log::warn` y modo clásico; la terminal sigue funcionando.                                                                                        |

## Qué **no** está en esta spec

- Bloques, navegación entre comandos y editor de entrada propio (SPEC 08).
- UI de perfiles, menú de pestañas e iconos (SPEC 07); git (SPEC 06); explorador (SPEC 12).
- Persistir registros, historial y estadísticas (SPEC 09 y 12).
- Integración en WSL, en cmd.exe y script propio para nu.
- `TERM_PROGRAM`, integración por ssh y ajuste de rangos tras reflow.

Cada uno, si llega, va en su propia spec (ver `docs/ROADMAP.md`).
