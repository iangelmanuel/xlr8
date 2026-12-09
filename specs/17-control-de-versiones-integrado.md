# SPEC 17 — Control de versiones integrado

> **Estado:** Implementado
> **Depende de:** SPEC 06 (estado de git), SPEC 10 (centro de configuración), SPEC 13 (Changes y diff), SPEC 16 (panel de herramientas y ventanas de diff)
> **Fecha:** 2026-12-08
> **Versión:** v0.18.0
> **Objetivo:** Convertir la pestaña Changes en un panel de control de versiones completo (stage, commit, ramas, sincronización, stash, merge/rebase, tags, remotos, historial en grafo, publicar repositorios y mensaje de commit generado con IA vía OpenRouter) sin salir de xlr8.

## Por qué existe esta spec

Hasta v0.17.0 Changes solo lee: lista archivos cambiados y abre su diff.
Para hacer commit, cambiar de rama o hacer push hay que escribir los comandos de git en la terminal.
El usuario quiere manejar el control de versiones entero desde el panel, con el mismo nivel de detalle que las apps de desarrollo de escritorio, y que un modelo de IA elegido por él redacte el mensaje del commit.

Es una spec grande por decisión del usuario (se propuso partirla en dos o tres).
Para que siga siendo verificable, el plan va por fases commiteables y cada fase deja el panel usable.

Prioridad de xlr8: nada de git ni de red corre en el hilo de UI.
Las lecturas siguen en `git-worker` (SPEC 06/13); las escrituras van a un hilo nuevo `scm-worker`, en serie; la IA va a `ai-worker`.
En reposo, CPU 0 % y ningún proceso git periódico (el fetch automático está apagado por defecto).

## Alcance

**Dentro:**

- **Panel Source Control** (`src/ui/scm/`, nuevo; sustituye a `src/ui/files/changes.rs`): la pestaña Changes del panel de herramientas pasa a llamarse «Source Control» (mismo atajo `Ctrl+Shift+X`, mismo `open_changes`). Muestra el repo de la terminal enfocada. De arriba abajo:
  - **Cabecera del repo:** nombre de la carpeta raíz, chip de rama (abre el selector de ramas), botón de sincronización con `↓N ↑M`, refrescar y menú `…`.
  - **Banner de estado** solo durante una operación en curso: «Merging `<rama>`» o «Rebasing (3/7)» con Continue y Abort.
  - **Caja de mensaje:** editor multilínea (reutiliza el widget de SPEC 08/10) con el placeholder `Message (Ctrl+Enter to commit on "<rama>")` y un botón de IA (icono de destellos) a la derecha.
  - **Botón Commit partido:** Commit; el `▾` abre Commit (Amend), Commit & Push y Commit & Sync.
  - **Secciones plegables:** Merge Changes (conflictos), Staged Changes, Changes, Stashes y Graph. Cada cabecera muestra su contador y sus acciones al pasar el ratón.
- **Filas de archivo:** icono del tipo, nombre, carpeta atenuada, `+N −M` y letra de estado (`M`, `A`, `D`, `R`, `U`, `?`) con su color de tema.
  - Clic selecciona y abre el diff en su ventana del mosaico (SPEC 16). `Ctrl+clic` alterna, `Shift+clic` selecciona un rango.
  - Acciones al pasar el ratón: abrir archivo, descartar, stage o unstage. Aplican a toda la selección si la fila está seleccionada.
  - Teclado con el panel enfocado: `↑/↓` mueve, `Enter` abre el diff, `Space` hace stage/unstage, `Delete` descarta (con confirmación).
  - Menú contextual: Open Changes, Open File, Open in `<editor>`, Stage, Unstage, Discard, Copy path, Copy relative path, Reveal in file manager, Add to .gitignore.
  - Cabeceras de sección: Stage All, Unstage All, Discard All.
- **Stage por hunk** (`src/scm/patch.rs`): en la ventana de diff, modo Unstaged, cada hunk tiene Stage y Discard; en modo Staged, Unstage. En modo All no hay botones de hunk. El parche sale de `git diff --diff-algorithm=patience -U3` (con `--cached` en Staged) y se aplica con `git apply --cached`, `git apply --cached --reverse` o `git apply --reverse`. Si el hunk ya no coincide, toast «Hunk changed, refreshing» y el diff se recalcula.
- **Commit** (`src/scm/ops.rs`):
  - Commit con el mensaje de la caja; `Ctrl+Enter` en la caja hace Commit.
  - Mensaje vacío: el botón queda deshabilitado y la caja muestra «Message required».
  - Sin nada en staged: según `source_control.smart_commit`. `"ask"` (defecto) muestra el diálogo «No staged changes. Stage all and commit?» con Yes, Always y Cancel. `"always"` hace stage de todo y commit. `"never"` muestra el error.
  - Commit (Amend): sin mensaje reutiliza el del último commit (`--no-edit`).
  - Commit & Push y Commit & Sync encadenan la operación al terminar el commit.
  - Undo Last Commit (menú `…`): `git reset --soft HEAD~1`; el mensaje vuelve a la caja. Si el commit ya está en el upstream, pide confirmación.
  - Los hooks de git se ejecutan (sin `--no-verify`) y la firma sigue `commit.gpgsign`. Un fallo muestra la salida del hook en el toast y en Git Output.
- **Descartar:** por archivo, por selección, por hunk y Discard All. Siempre con confirmación (`source_control.confirm_discard`, defecto `true`; el diálogo tiene «Don't ask again»). Un archivo untracked se borra de forma definitiva y el diálogo lo dice («This file is untracked and will be deleted permanently»).
- **Ramas** (`src/ui/scm/branch_picker.rs`): el chip de rama y la entrada de paleta «Git: Checkout to…» abren un selector con búsqueda difusa (`src/ui/palette.rs::fuzzy_score`).
  - Entradas fijas arriba: «Create new branch…» y «Create new branch from…».
  - Después: ramas locales (con `↓N ↑M` y fecha relativa del último commit), ramas remotas y tags.
  - Elegir una rama remota crea la local con seguimiento (`git switch --track`). Elegir un tag deja HEAD separado (detached), indicado en el chip.
  - Menú `…` › Branch: Create, Create from…, Rename, Delete (con `-D` tras confirmar si no está mergeada), Publish (`git push -u <remote> <rama>`), Merge into current…, Rebase current onto….
  - Checkout con cambios que chocan: si git rechaza el checkout, diálogo con «Stash & Checkout» (stash, checkout; el stash queda), «Migrate Changes» (stash, checkout, `stash pop`; los conflictos aparecen en Merge Changes) y Cancel.
- **Sincronización:**
  - Botón de sincronización: sin upstream muestra «Publish Branch»; con upstream hace Sync (pull y después push) y muestra `↓N ↑M`.
  - Menú `…` › Pull, Pull (Rebase), Push, Push (Force with Lease, con confirmación), Fetch, Fetch (Prune), Fetch All Remotes, Sync.
  - Fetch automático: `source_control.auto_fetch_minutes` (0 = apagado, defecto). Encendido, solo corre con la ventana enfocada y sin otra operación en curso.
- **Merge, rebase y conflictos:**
  - Merge y rebase desde el menú Branch.
  - Merge Changes lista los archivos `U`. Por archivo: Open (visor con los marcadores), Open in `<editor>`, Accept Ours (`git checkout --ours` + `git add`), Accept Theirs y Mark Resolved (`git add`).
  - El banner ofrece Continue (deshabilitado mientras queden conflictos) y Abort. Continue ejecuta `git commit --no-edit` (merge) o `git rebase --continue` con `GIT_EDITOR=true`.
  - Un pull que deja conflictos entra en el mismo flujo.
- **Stash:** sección Stashes con cada entrada (`stash@{n}`, mensaje, fecha relativa); por entrada: Apply, Pop, Drop (con confirmación) y ver sus archivos (abren el diff del stash). Menú `…` › Stash: Stash, Stash (Include Untracked), Apply Latest, Pop Latest. El mensaje del stash se pide en un campo opcional.
- **Tags:** menú `…` › Tags: Create (nombre y mensaje opcional; con mensaje crea un tag anotado; en HEAD), Delete (local, con confirmación), Push Tags.
- **Remotos:** menú `…` › Remote: Add (nombre y URL), Remove (con confirmación), Rename. Push y Pull usan el upstream de la rama; sin upstream, el remoto `origin` o el único que exista; con varios y sin upstream, un selector de remoto.
- **Historial en grafo** (`src/scm/graph.rs`, `src/ui/scm/graph.rs`):
  - Sección Graph al pie del panel, plegable y redimensionable por su borde superior.
  - Barra: alcance «Current» (rama actual y su upstream, defecto) o «All» (todas las refs), Fetch, Pull, Push y refrescar.
  - Cada fila: carriles del grafo con su punto, asunto, insignias de refs (rama local en `accent`, HEAD marcada, rama remota con borde, tag con su icono), autor y fecha relativa.
  - Tooltip: hash completo, autor, email, fecha absoluta y mensaje completo.
  - Clic en un commit despliega debajo su lista de archivos con `+N −M`. Clic en un archivo abre en la ventana de diff el cambio frente al primer padre (frente al árbol vacío en el commit raíz).
  - Carga por páginas de `source_control.graph_page_size` (defecto 200) al acercarse al final del scroll. Lista virtualizada.
- **Repositorios** (`src/scm/gh.rs`):
  - Fuera de un repo, el panel muestra «Initialize Repository» (`git init` en el cwd de la terminal) y «Clone Repository».
  - Clone: diálogo con URL y carpeta destino (selector nativo de SPEC 10). Al terminar abre una terminal nueva en la carpeta clonada, en el grupo activo.
  - Publish: con un repo sin remotos, la cabecera muestra «Publish Repository». El diálogo pide nombre (defecto: carpeta; acepta `org/nombre`), descripción opcional y visibilidad Private (defecto) o Public. Ejecuta `gh repo create <nombre> --private|--public --source=. --remote=origin --push`.
  - Sin `gh` instalado: el diálogo explica cómo instalarlo, abre `https://cli.github.com` y ofrece «Add Remote…».
  - Con `gh` sin sesión (`gh auth status` falla): botón «Sign in with gh» que abre una terminal nueva con `gh auth login`, y «Add Remote…».
- **Mensaje con IA** (`src/ai/`, nuevo):
  - El botón de destellos manda a OpenRouter el diff staged (`git diff --cached`). Sin staged, manda el diff unstaged y los nombres de los untracked.
  - El diff se recorta a `source_control.ai.max_diff_kb` (defecto 60). Si se recorta, se añade la lista completa de archivos con su `+N −M`.
  - Los archivos que parecen secretos (`.env*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, `*.p12`, `*.pfx`) solo se mandan por nombre, nunca su contenido.
  - El prompt incluye los últimos `source_control.ai.recent_commits` asuntos (defecto 10) como guía de estilo y pide Conventional Commits en inglés. El prompt de sistema se puede sustituir con `source_control.ai.system_prompt`.
  - La respuesta llega en streaming y rellena la caja de mensaje; mientras tanto el botón es un spinner que cancela al pulsarlo. Si la caja tenía texto, se reemplaza y `Ctrl+Z` lo recupera.
  - Sin API key o sin modelo, el botón está deshabilitado con el tooltip «Set an OpenRouter API key and model in Settings › Source Control». Con ellos, el tooltip avisa de que el diff se envía a OpenRouter.
  - Errores (401, 402, 404 de modelo, 429, red, timeout de 60 s) se muestran en un toast con el mensaje de OpenRouter.
- **Settings › Source Control** (página nueva en `src/ui/settings/pages.rs`):
  - Opciones: fetch automático (minutos), confirmar descartes, smart commit, tamaño de página del grafo.
  - Bloque OpenRouter: API key (campo enmascarado con Save y Remove; indica si viene del keyring o de `OPENROUTER_API_KEY`) y modelo.
  - El campo de modelo abre una lista con búsqueda difusa sobre `GET https://openrouter.ai/api/v1/models` (id, nombre, contexto y precio por millón de tokens de entrada/salida). La lista se cachea 24 h en disco. También acepta escribir un id a mano.
  - Botón Test: una petición mínima que verifica key y modelo.
  - Más opciones: tope del diff en KB, commits recientes y prompt de sistema (multilínea, con «Reset»).
- **Git Output** (`src/scm/output.rs`): cada comando que lanza xlr8 (lecturas y escrituras) queda en un registro en memoria de 1 000 entradas con hora, carpeta, argumentos, código de salida y salida recortada a 64 KB. «Show Git Output» (menú `…` y paleta) lo abre como ventana de solo lectura en el mosaico (sesión sin PTY, como el diff). Los toasts de error tienen el enlace «Show Output».
- **Credenciales y procesos:**
  - Todo comando de git hereda el credential helper y el agente SSH del usuario.
  - xlr8 pone `GIT_TERMINAL_PROMPT=0` y `SSH_ASKPASS_REQUIRE=never`, con stdin nulo. No toca la configuración del credential helper: sus diálogos gráficos siguen funcionando. Ningún proceso queda esperando una contraseña en una consola que nadie ve.
  - Si una operación de red falla por autenticación o pasa su tiempo límite, el toast ofrece «Run in Terminal»: abre una terminal nueva en la raíz del repo con el mismo comando para que el usuario se autentique.
  - Las URLs con credenciales incrustadas (`https://user:token@host`) se redactan en Git Output, toasts y diálogos.
- **Paleta y atajos** (`src/bindings.rs`): entradas «Git: Commit», «Git: Commit (Amend)», «Git: Undo Last Commit», «Git: Checkout to…», «Git: Create Branch…», «Git: Pull», «Git: Push», «Git: Fetch», «Git: Sync», «Git: Stash», «Git: Pop Latest Stash», «Git: Generate Commit Message», «Git: Initialize Repository», «Git: Clone…», «Git: Publish Repository», «Show Git Output». Acciones nuevas en `bindings` sin combinación por defecto (configurables): `git_commit`, `git_checkout`, `git_sync`, `git_fetch`, `git_generate_message`, `git_output`. `Ctrl+Enter` (`Cmd+Enter`) solo actúa dentro de la caja de mensaje.
- **Indicador de operación:** mientras `scm-worker` ejecuta algo, el botón afectado muestra un spinner y la línea de estado el texto («Pushing…», «Pulling…», «Cloning…»). Las operaciones de red tienen Cancel (mata el proceso).
- **Documentación:** `docs/source-control.md` (nuevo), `docs/configuration.md`, `docs/shortcuts.md`, `schemas/config.schema.json`, `README.md`, `docs/ROADMAP.md`, `docs/SPEC_PLAN.md` (la release 1.0 pasa a SPEC 18).

**Fuera de alcance (para specs futuras):**

- Blame y anotaciones por línea.
- Rebase interactivo (reordenar, squash, editar commits).
- Stage por línea suelta (solo por hunk).
- Editor de conflictos propio de 3 vías o con botones por bloque.
- Acciones sobre commits del grafo: checkout, crear rama aquí, revert, cherry-pick, copiar hash (salvo desde el tooltip con selección de texto, que tampoco entra).
- Pull requests, issues y revisiones en GitHub u otros hosts.
- Publicar en hosts distintos de GitHub (GitLab, Bitbucket…) salvo vía «Add Remote…».
- Proveedores de IA distintos de OpenRouter, y IA para otras cosas (descripciones de PR, explicar diffs).
- Varios repositorios a la vez en el panel (lista de repositorios); el panel sigue a la terminal enfocada.
- Submódulos, worktrees, Git LFS y sparse checkout.
- Editar la configuración de git (`user.name`, `user.email`, firma). Si falta identidad, el error de git se muestra con la pista del comando.
- Guardar el borrador del mensaje de commit entre sesiones (vive en memoria por repo).

## Modelo de datos

### Operaciones de escritura (`src/scm/ops.rs`)

```rust
pub enum HunkAction { Stage, Unstage, Discard }
pub enum ConflictSide { Ours, Theirs }
pub enum CheckoutMode { Plain, StashFirst, Migrate }
pub enum CommitFollowUp { None, Push, Sync }

pub enum ScmOp {
    Stage(Vec<PathBuf>), Unstage(Vec<PathBuf>), Discard(Vec<PathBuf>),
    StageAll, UnstageAll, DiscardAll,
    Hunk { path: PathBuf, patch: String, action: HunkAction },
    Commit { message: String, amend: bool, stage_all: bool, then: CommitFollowUp },
    UndoLastCommit,
    Checkout { target: String, mode: CheckoutMode },
    CreateBranch { name: String, from: Option<String>, checkout: bool },
    RenameBranch { from: String, to: String },
    DeleteBranch { name: String, force: bool },
    PublishBranch { name: String, remote: String },
    Fetch { remote: Option<String>, prune: bool, all: bool },
    Pull { rebase: bool }, Push { force_with_lease: bool }, Sync,
    Merge { branch: String }, Rebase { onto: String },
    Continue, Abort,
    TakeSide { path: PathBuf, side: ConflictSide }, MarkResolved(Vec<PathBuf>),
    StashPush { message: Option<String>, include_untracked: bool },
    StashApply { index: u32, pop: bool }, StashDrop { index: u32 },
    CreateTag { name: String, message: Option<String> }, DeleteTag { name: String }, PushTags,
    AddRemote { name: String, url: String }, RemoveRemote { name: String },
    RenameRemote { from: String, to: String },
    Init { dir: PathBuf }, Clone { url: String, dest: PathBuf },
    Publish { name: String, description: Option<String>, private: bool },
}

pub struct ScmRequest { pub id: u64, pub repo: PathBuf, pub op: ScmOp }

pub enum ScmError {
    Git { code: i32, stderr: String },   // stderr ya redactado
    AuthRequired { command: Vec<String> }, // para «Run in Terminal»
    WouldOverwrite,                       // dispara el diálogo de checkout
    Conflicts,                            // el flujo sigue en Merge Changes
    HunkMismatch,
    Timeout, Cancelled, GhMissing, GhSignedOut,
}
```

- `scm-worker` (`src/scm/mod.rs`): hilo propio con cola FIFO; ejecuta una operación a la vez. Al terminar envía `UserEvent::ScmDone { id, result: Result<(), ScmError> }` y fuerza un refresco del `git-worker` para ese repo.
- Tiempo límite: 30 s para operaciones locales, 300 s para las de red (fetch, pull, push, sync, clone, publish), cancelables.
- Si existe `.git/index.lock`, reintenta una vez a los 500 ms; si persiste, `ScmError::Git` con «Another git process is running».

### Estado del repo (`src/git.rs`)

Nueva consulta `query_repo_info(root)` en `git-worker`, disparada con las mismas reglas que `query_changes`:

```rust
pub struct RepoInfo {
    pub head: HeadState,                    // Branch(String) | Detached(String /* hash corto */) | Unborn(String)
    pub upstream: Option<String>,           // "origin/main"
    pub ahead: u32, pub behind: u32,
    pub operation: Option<RepoOperation>,   // Merging { branch } | Rebasing { step, total }
    pub branches: Vec<BranchInfo>,          // locales y remotas
    pub tags: Vec<String>,
    pub remotes: Vec<RemoteInfo>,           // { name, fetch_url (redactada) }
    pub stashes: Vec<StashInfo>,            // { index, message, time }
}
pub struct BranchInfo { pub name: String, pub remote: bool, pub upstream: Option<String>,
                        pub ahead: u32, pub behind: u32, pub last_commit_time: i64 }
```

`FileChange` gana el estado `ChangeKind::Conflicted` para las entradas `u` de `--porcelain=v2`.

### Grafo (`src/scm/graph.rs`)

```rust
pub enum GraphScope { Current, All }
pub struct GraphPage { pub rows: Vec<GraphRow>, pub has_more: bool }
pub struct GraphRow {
    pub hash: String, pub parents: Vec<String>,
    pub subject: String, pub author: String, pub email: String, pub time: i64,
    pub refs: Vec<RefBadge>,             // LocalBranch | RemoteBranch | Tag | Head
    pub lane: u16,                       // carril del punto
    pub edges: Vec<GraphEdge>,           // { from_lane, to_lane, kind: Straight | MergeIn | BranchOut }
}
```

- Fuente: `git log --topo-order -z --format=%H%x00%P%x00%an%x00%ae%x00%at%x00%D%x00%s --skip=N -n <page>` (con `--all` en «All»).
- Los carriles se calculan en `scm-worker` de forma incremental entre páginas (el estado de carriles abiertos viaja con la petición de la página siguiente).
- Detalle de commit: `git show --numstat -z --format= <hash>` (con `-m --first-parent` en merges).

### Diff (`src/files/diff.rs`)

`DiffMode` gana `Commit { hash: String }` (frente al primer padre) y `Stash { index: u32 }`. Los botones de hunk solo existen en `Unstaged` y `Staged`.

### IA (`src/ai/`)

```rust
// src/ai/openrouter.rs
pub struct GenerateRequest { pub repo: PathBuf, pub model: String }
pub enum AiEvent { Delta(String), Done, Error(AiError) }
pub enum AiError { NoKey, Http { status: u16, message: String }, Network(String), Timeout, Cancelled }

// src/ai/models.rs — caché `openrouter_models.json` en el directorio de datos
pub struct ModelCache { pub version: u32 /* 1 */, pub fetched_at: i64, pub models: Vec<ModelInfo> }
pub struct ModelInfo { pub id: String, pub name: String, pub context_length: u32,
                       pub prompt_per_mtok: f64, pub completion_per_mtok: f64 }
```

- `ai-worker`: hilo propio; un solo trabajo a la vez; uno nuevo cancela el anterior.
- Petición: `POST https://openrouter.ai/api/v1/chat/completions` con `stream: true`, cabeceras `Authorization: Bearer <key>` y `X-Title: xlr8`. Ninguna otra cabecera ni dato del usuario.
- Cliente HTTP: crate `ureq` (bloqueante, rustls), dentro de `ai-worker`.
- API key (`src/ai/secret.rs`): crate `keyring`, servicio `xlr8`, cuenta `openrouter`. Windows Credential Manager, macOS Keychain y Secret Service en Linux por la vía pure-Rust (`zbus`, sin libdbus, igual que las notificaciones de SPEC 14). Si no hay key en el keyring, se usa `OPENROUTER_API_KEY`. Nunca se escribe en `config.json`, en logs ni en exportaciones de ajustes.

### Configuración (`src/config/mod.rs`)

```rust
pub struct SourceControlConfig {
    pub auto_fetch_minutes: u32,      // 0 = off (defecto); máx. 1440
    pub confirm_discard: bool,        // true
    pub smart_commit: SmartCommit,    // "ask" (defecto) | "always" | "never"
    pub graph_page_size: u32,         // 200; 50..=2000
    pub ai: AiConfig,
}
pub struct AiConfig {
    pub model: String,                // "" (sin modelo: botón deshabilitado)
    pub max_diff_kb: u32,             // 60; 4..=512
    pub recent_commits: u32,          // 10; 0..=50
    pub system_prompt: Option<String>,// null = prompt incluido
}
```

```json
"source_control": {
  "auto_fetch_minutes": 0,
  "confirm_discard": true,
  "smart_commit": "ask",
  "graph_page_size": 200,
  "ai": { "model": "", "max_diff_kb": 60, "recent_commits": 10, "system_prompt": null }
}
```

Se añade con `#[serde(default)]`: un `config.json` anterior sigue cargando. Se aplica en caliente.

### Estado en memoria

- Borrador del mensaje por raíz de repo (`HashMap<PathBuf, String>`), selección de filas, secciones plegadas y alto de la sección Graph. No se guardan entre sesiones.
- Registro de Git Output: anillo de 1 000 entradas.

## Plan de implementación

1. **Configuración.** `SourceControlConfig`, `AiConfig`, schema, `docs/configuration.md`. Tests de parseo, defaults y rangos. Sin efecto visual.
2. **Git Output y ejecución común.** `src/scm/output.rs` y una función única para lanzar git con entorno (`GIT_TERMINAL_PROMPT=0`, `SSH_ASKPASS_REQUIRE=never`), timeout, cancelación y redacción de URLs. `git-worker` pasa a usarla y registra sus comandos. Tests de redacción.
3. **`scm-worker`.** Hilo, cola FIFO, `ScmRequest`/`ScmDone`, refresco forzado del `git-worker`, reintento por `index.lock`. Operaciones Stage, Unstage, StageAll, UnstageAll. Tests con repo temporal.
4. **Panel Source Control (lectura).** `src/ui/scm/` sustituye a `changes.rs`: cabecera de repo, secciones Staged Changes y Changes, filas con selección múltiple y teclado. La pestaña se renombra. Mismo comportamiento de clic que Changes.
5. **Stage desde la UI.** Acciones de fila, de sección y de menú contextual conectadas a `scm-worker`; spinner y toasts de error con «Show Output»; ventana Git Output en el mosaico.
6. **Descartar.** Discard por archivo, selección y Discard All con diálogo de confirmación y «Don't ask again». Untracked borrado definitivo con aviso. Tests con repo temporal.
7. **Commit.** Caja de mensaje, botón partido, `Ctrl+Enter`, mensaje requerido, smart commit, Amend y Undo Last Commit. Tests: commit, amend con y sin mensaje, undo devuelve el mensaje.
8. **Stage por hunk.** `src/scm/patch.rs` (extraer hunk de `git diff` por rango de líneas), botones en la ventana de diff en Unstaged y Staged, `HunkMismatch`. Tests de parches con textos fijos y repo temporal.
9. **`RepoInfo`.** Consulta en `git-worker` (rama, upstream, ahead/behind, operación en curso, ramas, tags, remotos, stashes); chip de rama y `↓N ↑M` en la cabecera. Tests con repo temporal (rama, detached, unborn, merge y rebase en curso).
10. **Selector de ramas y checkout.** Popup con búsqueda, crear rama, crear desde…, checkout local, remota con tracking y tag detached; diálogo de cambios que chocan con Stash & Checkout y Migrate Changes. Tests.
11. **Gestión de ramas.** Rename, Delete (con `-D` confirmado), Publish Branch.
12. **Remotos y sincronización.** Add/Remove/Rename remote; Fetch, Fetch (Prune), Fetch All, Pull, Pull (Rebase), Push, Force with Lease, Sync; selector de remoto; Commit & Push y Commit & Sync; Cancel; `AuthRequired` con «Run in Terminal». Tests contra un remoto bare local.
13. **Fetch automático.** Temporizador con ventana enfocada y sin operación en curso; 0 lo apaga. Test del planificador sin red.
14. **Merge, rebase y conflictos.** Merge into current, Rebase onto, sección Merge Changes, Accept Ours/Theirs, Mark Resolved, banner con Continue/Abort. Tests con conflictos reales en repo temporal.
15. **Stash.** Sección Stashes, Stash, Include Untracked, Apply, Pop, Drop, Apply/Pop Latest, diff de un stash (`DiffMode::Stash`). Tests.
16. **Tags.** Create (ligero y anotado), Delete, Push Tags. Tests.
17. **Grafo: modelo.** `src/scm/graph.rs`: parseo de `git log`, carriles incrementales entre páginas, insignias de refs. Tests unitarios de carriles (lineal, rama y merge, octopus, varias raíces) y de paginación.
18. **Grafo: vista.** Sección Graph redimensionable, filas virtualizadas, carriles con conectores ortogonales de esquinas redondeadas, insignias, tooltip, alcance Current/All, barra de acciones, carga por páginas.
19. **Detalle de commit.** Lista desplegable de archivos y diff frente al primer padre (`DiffMode::Commit`), commit raíz frente al árbol vacío, merges con `--first-parent`. Tests del modelo.
20. **Init, Clone y Publish.** Estado vacío fuera de repo, `git init`, diálogo de Clone con terminal nueva al terminar, `src/scm/gh.rs` (detección, `gh auth status`, `gh repo create`), diálogo sin gh o sin sesión, «Add Remote…». Tests: init y clone de un bare local; construcción de argumentos de `gh` sin ejecutarlo.
21. **Secreto de IA.** `src/ai/secret.rs` con `keyring` y fallback a `OPENROUTER_API_KEY`. Verificar en Windows, Ubuntu y macOS que compila con MSRV 1.85 sin libdbus. Tests con un almacén falso.
22. **Modelos de OpenRouter.** `src/ai/models.rs`: descarga en `ai-worker`, caché de 24 h versionada, parseo. Tests con un JSON fijo (sin red).
23. **Settings › Source Control.** Página con las opciones, API key enmascarada (Save/Remove, origen), selector de modelo con búsqueda difusa, botón Test.
24. **Generar mensaje.** `src/ai/openrouter.rs`: construcción del prompt (diff recortado, archivos-secreto solo por nombre, commits recientes, prompt de sistema), streaming SSE, cancelación, errores en toast; botón de destellos en la caja con `Ctrl+Z` para recuperar el texto anterior. Tests de construcción del cuerpo, recorte, filtrado de secretos y parseo SSE con fixtures.
25. **Paleta y atajos.** Entradas «Git: …» y acciones nuevas en `bindings`; `docs/shortcuts.md`.
26. **Cierre de release.** `docs/source-control.md`, `README.md`, `docs/ROADMAP.md` (17 → Implementado, lo fuera de alcance; quitar «Stage/commit desde el panel de diff» y «Diff frente a otras ramas o commits, historial»; blame sigue pendiente), `docs/SPEC_PLAN.md` (fila 17 nueva, 1.0 pasa a SPEC 18), `CHANGELOG.md` `## [0.18.0]` con enlaces de comparación, versión `0.18.0` en `Cargo.toml`, estado `Implementado`.

## Criterios de aceptación

**Panel y stage:**

- [ ] La pestaña del panel de herramientas se llama «Source Control» y `Ctrl+Shift+X` la alterna.
- [x] Con 3 archivos cambiados, seleccionar 2 con `Ctrl+clic` y pulsar Stage deja exactamente esos 2 en Staged Changes (igual que `git diff --cached --name-only`).
- [x] Stage All, Unstage All y `Space` sobre una fila hacen lo que dicen (test de integración con repo temporal).
- [ ] Discard pide confirmación; con «Don't ask again» marcado la siguiente vez no la pide y `source_control.confirm_discard` pasa a `false`.
- [x] En un diff Unstaged con 2 hunks, Stage en el segundo deja solo ese hunk en `git diff --cached`.
- [x] Discard de un hunk revierte solo ese hunk en el working tree.

**Commit:**

- [ ] Escribir un mensaje y pulsar `Ctrl+Enter` crea el commit con ese mensaje exacto y vacía la caja.
- [ ] Con la caja vacía el botón Commit está deshabilitado.
- [x] Sin staged y `smart_commit: "ask"`, aparece el diálogo; Yes hace stage de todo y commit.
- [x] Commit (Amend) sin mensaje conserva el mensaje anterior y cambia el hash.
- [x] Undo Last Commit deja los cambios en staged y el mensaje en la caja.
- [x] Un hook `pre-commit` que sale con 1 impide el commit y su salida aparece en Git Output.

**Ramas, sync y remotos:**

- [x] El selector de ramas filtra al escribir y lista ramas locales, remotas y tags.
- [ ] Crear una rama desde el selector la crea y hace checkout; el chip muestra el nombre nuevo.
- [x] Checkout con cambios que chocan muestra el diálogo; «Migrate Changes» termina en la rama nueva con los cambios aplicados.
- [x] Contra un remoto bare local: Publish Branch fija el upstream, Push y Pull mueven los commits y `↓N ↑M` coincide con `git rev-list --left-right --count`.
- [x] Sync con 1 commit remoto y 1 local termina con ambos en local y remoto.
- [ ] Un push que necesita credenciales y no las tiene falla en menos de 300 s sin dejar procesos vivos y ofrece «Run in Terminal».
- [x] Add, Rename y Remove remote cambian `git remote -v`.
- [x] Con `auto_fetch_minutes: 0` no se lanza ningún `git fetch` en 10 minutos de reposo.

**Merge, conflictos, stash y tags:**

- [ ] Un merge con conflicto muestra el banner «Merging» y el archivo en Merge Changes; Continue está deshabilitado hasta Mark Resolved.
- [x] Accept Theirs deja el contenido de la otra rama y el archivo pasa a staged.
- [x] Abort de un rebase devuelve HEAD al commit previo.
- [x] Stash, Pop Latest y Drop cambian `git stash list` como se espera.
- [x] Create Tag con mensaje crea un tag anotado (`git cat-file -t` devuelve `tag`).

**Grafo:**

- [x] En un repo con una rama y un merge, el grafo dibuja dos carriles que se unen en el commit de merge (test del modelo de carriles).
- [x] Las insignias muestran HEAD, ramas locales, remotas y tags en sus commits.
- [x] Clic en un commit lista sus archivos con `+N −M` iguales a `git show --numstat`.
- [ ] Clic en un archivo del commit abre su diff frente al primer padre.
- [x] En un repo de 10 000 commits la primera página llega en menos de 300 ms y el hilo de UI no se bloquea; al bajar el scroll se carga la siguiente.

**Repositorios:**

- [ ] Fuera de un repo, Initialize Repository crea `.git` en el cwd de la terminal y el panel pasa a mostrar Changes.
- [ ] Clone de un bare local abre una terminal nueva en la carpeta clonada.
- [ ] Con `gh` autenticado, Publish Repository con Private crea el repo privado, añade `origin` y hace push.
- [ ] Sin `gh`, Publish muestra el diálogo con el enlace de instalación y «Add Remote…».

**IA:**

- [x] Sin API key o sin modelo, el botón de destellos está deshabilitado con su tooltip.
- [ ] La API key guardada desde Settings no aparece en `config.json`, en Git Output ni en la exportación de ajustes, y sobrevive a un reinicio.
- [ ] Con `OPENROUTER_API_KEY` y sin key en el keyring, Settings indica «Environment» y la generación funciona.
- [x] El selector de modelo filtra la lista de OpenRouter al escribir; con la caché de menos de 24 h no hace petición de red.
- [ ] Generar con cambios staged rellena la caja con un mensaje en streaming; pulsar el spinner lo cancela.
- [x] El cuerpo enviado nunca contiene el contenido de un `.env` staged, solo su nombre (test del constructor).
- [x] Un diff de 200 KB se recorta a `max_diff_kb` e incluye la lista completa de archivos (test).
- [ ] Un modelo inexistente muestra un toast con el error de OpenRouter.

**General:**

- [ ] Ninguna operación de git ni de red corre en el hilo de UI (los tiempos de frame no suben durante un push o un clone).
- [x] Las URLs `https://user:token@host/...` aparecen redactadas en Git Output y toasts (test).
- [ ] Panel y grafo con 2 000 archivos cambiados y 10 000 commits mantienen el frame time p99 dentro del presupuesto de SPEC 02.
- [x] `source_control` está en `schemas/config.schema.json` (test `schemas_up_to_date`), en `docs/configuration.md` y en Settings, y se aplica en caliente.
- [ ] fmt, clippy, tests y build de release pasan en Windows y Ubuntu, y el build compila en macOS.

Los criterios sin marcar necesitan una comprobación manual en la app (diálogos, toasts, el chip, streaming real contra OpenRouter, `gh`, keyring tras reiniciar, frame time) o CI en Ubuntu y macOS. Los marcados los cubren tests de integración con repos temporales o tests del modelo.

## Desviaciones aprobadas

- `UserEvent::ScmDone` lleva `repo` y `Result<ScmReply, ScmError>`; el refresco tras una operación lo pide la app al recibirlo, no el worker.
- `ScmOp::Ignore` añadido para «Add to .gitignore» (escapa los patrones y no los repite).
- `ScmOp::Hunk` lleva un `HunkRange` (cabecera y líneas) en vez del texto del parche: el worker recalcula el diff y recorta el hunk, así un hunk viejo da `HunkMismatch`.
- `DiffMode::Commit` usa `CommitId` (hash hexadecimal en línea) en vez de `String`, para que `DiffMode` siga siendo `Copy`.
- `TakeSide` mantiene la semántica literal de git: en un rebase «ours» es la rama de destino y «theirs» el commit que se reaplica (documentado en `docs/source-control.md`).
- Commit & Push y Commit & Sync llegan en el paso 12 junto al botón dividido.
- El panel conserva su campo de filtro.
- `ureq` 2.12 en vez de 3.x y `keyring` 3.6 en vez de 4.x: las versiones nuevas piden Rust 1.88, por encima del MSRV 1.85. `keyring` usa sus features pure-Rust (zbus 4), sin libdbus.
- El prompt de sistema propio se edita en un campo de una línea en Settings (la página config.json admite saltos de línea).
- El subset de iconos no tiene destellos, commit, stash, tag ni `…`: se usan los caracteres `✦` y `…` e iconos cercanos del subset; ampliar el subset queda en el ROADMAP.
- Las acciones de la paleta y los atajos, sin repo cargado, abren Source Control y piden repetir el comando con un toast.
- Ajustes pedidos por el usuario al revisar la release:
  - La caja del mensaje usa la fuente sans de la interfaz (`BODY`), mide de 3 a 10 líneas y hace salto de línea al ancho de la caja en vez de scroll horizontal; `↑`/`↓` se mueven por fila visual.
  - Con el mensaje vacío y sin cambios, el botón principal pasa a «Sync Changes N↓ M↑» (o Publish Branch / Publish Repository) para subir los commits sin abrir el menú.
  - El panel de herramientas ya no tiene ancho máximo propio (antes 960 px, y el arrastre lo dejaba en 480 px y 45 % de la ventana): llega hasta dejar 200 px a las terminales, para revisar diffs y páginas anchas.

## Decisiones

- **Sí:** una sola spec grande. El usuario lo eligió frente a partirla en dos o tres; el plan por fases mantiene cada paso commiteable.
- **Sí:** seguir con el CLI de git (como SPEC 06/13) para escribir. Respeta hooks, firma, credential helpers y config del usuario sin reimplementarlos.
- **No:** `gix` o `git2` para escrituras. No cubren hooks, firma ni todos los helpers igual que el CLI, y `git2` añade libgit2 en C.
- **Sí:** `scm-worker` separado del `git-worker` y en serie. Las lecturas siguen con su debounce; dos escrituras a la vez chocarían en `index.lock`.
- **Sí:** credenciales de git del usuario con `GIT_TERMINAL_PROMPT=0` y «Run in Terminal» como salida. xlr8 no guarda contraseñas de git ni abre su propio prompt.
- **No:** prompt propio vía `GIT_ASKPASS`. Más superficie de seguridad y duplica lo que ya hacen los credential helpers.
- **Sí:** publicar con `gh repo create`. Sin OAuth propio ni tokens de GitHub guardados por xlr8; la visibilidad (privado/público) es el permiso que se elige.
- **No:** API REST de GitHub con token propio. Otro secreto que custodiar y solo para GitHub.
- **Sí:** API key de OpenRouter en el keyring del SO, con fallback a `OPENROUTER_API_KEY`. Nunca en `config.json`, que se exporta y se comparte.
- **Sí:** `ureq` con rustls para HTTP. Bloqueante en su hilo, sin runtime async ni OpenSSL; es la dependencia más pequeña que hace streaming.
- **No:** `reqwest`. Trae tokio y mucho más tamaño para dos endpoints.
- **Sí:** streaming de la respuesta. El mensaje aparece al momento en vez de tras varios segundos.
- **Sí:** los archivos con pinta de secreto solo se envían por nombre. Evita mandar credenciales a un tercero por accidente.
- **Sí:** stage por hunk con los hunks de `git diff --diff-algorithm=patience`. Git aplica sus propios parches sin fallos de contexto; la vista usa Patience también, así coinciden casi siempre y `HunkMismatch` cubre el resto.
- **No:** stage por línea. Generar parches parciales correctos es delicado; queda para otra spec.
- **Sí:** conectores del grafo ortogonales con esquinas redondeadas. Se dibujan con los rects redondeados que ya existen; no hace falta un primitivo de línea diagonal ni un pipeline nuevo.
- **Sí:** carriles calculados en el worker. El hilo de UI solo pinta filas visibles.
- **Sí:** fetch automático opcional y apagado. El plan prohíbe polling continuo por defecto.
- **Sí:** resolver conflictos con Ours/Theirs, editor externo y Mark Resolved. Un editor de 3 vías es una spec propia.
- **Sí:** «Migrate Changes» como stash + checkout + pop. Se comporta igual con o sin choque y los conflictos caen en el flujo normal.
- **Sí:** el panel sigue al repo de la terminal enfocada. Una lista de repositorios añade estado y UI que no se pidió.
- **Sí:** reutilizar `fuzzy_score` de la paleta para ramas y modelos. Mismo comportamiento de búsqueda en toda la app.

## Riesgos

| Riesgo                                                                          | Mitigación                                                                                                                                                |
| ------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Un proceso git o ssh espera una contraseña en una consola invisible y se cuelga | `GIT_TERMINAL_PROMPT=0`, `SSH_ASKPASS_REQUIRE=never`, stdin nulo, timeout con kill y «Run in Terminal».                                                   |
| `keyring` en Linux arrastra libdbus o sube el MSRV                              | Elegir sus features pure-Rust (`zbus`) en el paso 21; si no es posible en 1.85, fallback solo a `OPENROUTER_API_KEY` en Linux y anotarlo como desviación. |
| Sin Secret Service en Linux (sesión mínima, WSL)                                | Settings indica que no hay keyring y que se use `OPENROUTER_API_KEY`.                                                                                     |
| El diff enviado a OpenRouter contiene datos sensibles                           | Tooltip que avisa del envío, archivos-secreto solo por nombre, tope de tamaño.                                                                            |
| Hunks de la vista y de git no coinciden                                         | Ambos con Patience; `HunkMismatch` refresca en vez de aplicar un parche equivocado.                                                                       |
| Operaciones destructivas por error                                              | Confirmación en Discard, Delete branch forzado, Force with Lease, Drop stash, Remove remote, Delete tag y Undo de un commit ya publicado.                 |
| Repos enormes (miles de archivos, cientos de miles de commits)                  | Listas virtualizadas, grafo por páginas, todo en workers, timeouts.                                                                                       |
| Formato de la API de OpenRouter cambia                                          | Parseo tolerante (campos desconocidos ignorados); errores mostrados tal cual en el toast.                                                                 |
| `index.lock` de otro git (la terminal del propio usuario)                       | Un reintento a los 500 ms y mensaje claro.                                                                                                                |

## Lo que **no** entra en esta spec

- Blame, rebase interactivo, stage por línea y editor de conflictos de 3 vías.
- Acciones sobre commits del grafo (checkout, revert, cherry-pick, crear rama aquí).
- Pull requests, issues y publicar en hosts distintos de GitHub.
- Otros proveedores de IA y otros usos de la IA.
- Varios repositorios a la vez, submódulos, worktrees y LFS.
- Editar la configuración de git y guardar el borrador del commit entre sesiones.

Cada una, si llega, va en su propia spec.
