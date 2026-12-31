# zcoder Architecture Overview

## Intent

- Single entry point document for the `zcoder` architecture. Read this first to get the overall picture.

- Summarizes the Cargo workspace, the crate taxonomy, the dependency direction, the runtime flow, and the shared event contracts.

- Also covers the root binary crate `zcoder` (bin `zc`): CLI surface, `base` subcommand, startup orchestration, debug logging, and error model.

- Then drill into the crate specific specs for detail:

  - `dev/specs/spec-zc-common.md`: shared pure types and small utilities.
  - `dev/specs/spec-zc-core.md`: shared data types and event contracts.
  - `dev/specs/spec-zc-router.md`: Core message contract and routing.
  - `dev/specs/spec-zc-base.md`: database, model, executor, config, prompts, and the Core-facing loops.
  - `dev/specs/spec-zc-tui.md`: terminal UI overview, module boundaries, lifecycle, and runtime flow.
  - `dev/specs/spec-zc-tui-core.md`: TUI core runtime, events, app state, and event handling.
  - `dev/specs/spec-zc-tui-view.md`: TUI layout, section views, styles, and render helpers.
  - `dev/specs/spec-zc-gui.md`: GUI process, connections, window lifecycle, states, and theming.
  - `dev/specs/spec-gui-layout.md`: GUI window layout, workspace switcher, bench list, and latest run view.
  - `dev/specs/spec-zc-asset.md`: embedded asset runtime and `.zcoder` workspace materialization.

## Code Design

### System Overview

**Goal:** show the CLI, TUI, and desktop GUI processes and the services the daemon uses.

```mermaid
flowchart LR
    cli[zc cli]
    gui[zc-gui]
    base[zc base]
    database[(SQLite)]
    provider[AI provider]

    cli -->|UDS| base
    gui -->|UDS| base
    base -->|spawns| gui
    base -->|SQLite| database
    base -->|provider API| provider
```

- **zc cli**: the root binary in TUI mode, and the launcher path for `zc app`; connects through `RouterClient`. If the daemon is offline, it spawns `zc base` and retries the connection, or requests the desktop app open.

- **zc-gui**: the desktop window process launched by the daemon as `zc app --run <space_dir>`. It holds one app-control connection and one workspace connection per window, and runs GPUI windows over `zc-router` clients.

- **zc base**: the daemon hosts `RouterServer` and `zc-base`, owns execution and persistence, activates an existing GUI, and spawns a fresh GUI when requested.

- **SQLite**: stores model data. Only `zc-base` opens database connections or runs SQL.

- **AI provider**: receives chat requests from the executor in `zc-base` and returns responses.

### Crate Dependencies

**Goal:** show the workspace crates in dependency layers.

```mermaid
block-beta
    columns 3
    zcoder["zcoder"]:3
    tui["zc-tui"] gui["zc-gui"] base["zc-base"]
    router["zc-router"]:3
    core["zc-core"]:3
    common["zc-common"] asset["zc-asset"]
```

- **zcoder**: binary crate (bin `zc`); uses `zc-tui`, `zc-gui`, `zc-base`, `zc-router`, `zc-core`, and `zc-common`.

- **zc-tui**: uses `zc-router` with the `client` feature, `zc-core`, and `zc-common`. Uses `zc-base` only as a dev-dependency for test seeding.

- **zc-gui**: uses `zc-router` with the `client` feature, `zc-core`, and `zc-common`.

- **zc-base**: uses `zc-router`, `zc-core`, `zc-common`, and `zc-asset`.

- **zc-router**: uses `zc-core` and `zc-common`.

- **zc-core**: uses `zc-common`.

- **zc-common**: foundation, no internal deps.

- **zc-asset**: foundation, no internal deps.

- A part may depend only on layers below it, never sideways or up. Exception: the test-only `zc-tui` dependency on `zc-base` is within the same layer.

## Crate Table

| Crate               | Kind   | What it is for                                                                                                                              |
| ------------------- | ------ | ------------------------------------------------------------------------------------------------------------------------------------------- |
| `zcoder` (bin `zc`) | binary | CLI parsing, startup orchestration, debug logging, and orchestration-level error conversion.                                                |
 | `zc-common`         | lib    | Dependency-light shared utilities: `Id`, `MsgId`, bounded mpsc primitives, time, consts, dirs, jsons, and yaml.                             |
| `zc-core`           | lib    | Shared data types and event contracts only: model types, entity structs plus their derives, `ModelChangeEvent`, `ExecCmd`, and `ExecEvent`. |
 | `zc-router`         | lib    | The Core message contract, wire framing, client handle (`RouterClient`), and listener server (`RouterServer`).                             |
 | `zc-base`           | lib    | The server daemon, owning all data change, persistence (SQLite), executor, prompts, and workspace BMCs.                                      |
| `zc-tui`            | lib    | Terminal UI lifecycle, app state, event handling, and rendering; reaches Core through the router.                                           |
| `zc-gui`            | lib    | Desktop UI lifecycle, windows, app state, and GPUI rendering; reaches Core through the router.                                              |
| `zc-asset`          | lib    | Embedded asset runtime used to materialize the `.zcoder` workspace.                                                                         |

## Workspace Layout

```text
Cargo.toml              # root package, bin `zc`, workspace members and shared deps
src/
  main.rs               # startup orchestration and tracing setup
  cmd.rs                # CLI parsing with clap
  base_cmd.rs           # `zc base` daemon server entry point and lifecycle
  app_launch.rs         # app open policy, GUI launch, and control supervision
  base_spawner.rs       # connect-or-spawn for daemon clients
  error.rs              # root crate error type
crates/
  zc-common/            # shared pure types and small utilities
  zc-core/              # shared data types and event contracts
  zc-router/            # Core message contract and routing
  zc-base/              # database, model, executor, config, prompts, and Core loops
  zc-tui/               # terminal UI runtime, state, and rendering
  zc-gui/               # desktop UI runtime, windows, and rendering
  zc-asset/             # embedded asset runtime
dev/specs/              # architecture and behavior specs
.zcoder/                # generated runtime dir (config, debug logs, cache)
```

## Dependency Direction

Critical rules:

- `zc-core` never depends on `zc-router` or `zc-base`; it stays the shared types and contracts crate.

- Only `zc-base` opens a SQLite connection or runs SQL.

- `zc-router` is contract and routing only, and never touches the database or the model bus.

- `zc-tui` reaches persisted state only through the router contract, as owned data (`Run`, `Air`, events), never as a handle.

- `zc-gui` reaches Core and persisted state only through the router contract, as owned data and events, never as a handle.

- The root binary depends only on what it wires together: `zc-base`, `zc-router`, `zc-core`, `zc-tui`, `zc-gui`, and `zc-common`.

Details:

- `zc-tui` depends on `zc-router` for the Core message contract, on `zc-core` for the shared types, and on `zc-common` for channel primitives. It uses `zc-base` only as a dev-dependency, for test seeding.

- `zc-gui` depends on `zc-router` with the `client` feature for the Core message contract, on `zc-core` for the shared types, and on `zc-common` for utilities. It adds GPUI crates for windowing and rendering.

- `zc-base` depends on `zc-core` for the shared types and contracts, on `zc-router` for the message contract, on `zc-common` for channel primitives and utilities, and on `zc-asset` for workspace asset sync.

- `zc-router` depends on `zc-core` for the shared types and on `zc-common` for channel primitives.

- `zc-core` depends only on `zc-common`.

- `zc-common` and `zc-asset` stay dependency light and never depend on domain crates.

## Root Binary (zcoder)

The root binary (`zcoder`, bin `zc`) acts as the client entry point, the desktop app launcher and host, and the background server runner.

1. **Desktop App Invocation (`zc app [-n]`, or bare `zc`)**:
   - Resolves the current workspace directory.
   - Connects to `/tmp/zcoder-base.sock` as a launcher client (`ClientRole::Launcher`), spawning `zc base` if needed.
   - Sends `AppOpenReq` with the workspace directory, new-window flag, graphical launch context, and a 15 second deadline.
   - The daemon activates a registered GUI or, when none holds the instance claim, validates the graphical session and spawns `zc app --run <space_dir>`.

2. **Internal App Entry (`zc app --run <space_dir>`)**:
   - Requires an absolute workspace directory.
   - Retains and validates the daemon's locked instance claim inherited through stdin.
   - Opens an app-control connection (`ClientRole::AppControl`) and a workspace connection (`ClientKind::App`), then calls `zc_gui::run_app`.
   - Supervises the control connection and reconnects with backoff, forwarding activation and reconnection events to the GUI.

3. **Interactive Invocation (`zc [prompt] [--dir <dir]`)**:
   - Resolves workspace root (`find_space_dir`).
   - Sets up debug logging in `<space_dir>/.zcoder/debug-log/log.txt`.
   - Connects to `/tmp/zcoder-base.sock` using `RouterClient::uds`.
   - If not running, spawns `zc base` detached, retrying connection with backoff.
   - Starts the TUI (`zc_tui::start_tui`).

4. **Base Subcommand (`zc base`)**:
   - Runs out of `zbase_dir`, defaulting to `~/.config/zcoder-base/`. `ZCODER_BASE_DIR` overrides this location, with relative values resolved from the command's current directory.
   - Sets up debug logging in `<zbase_dir>/debug-log/log.txt`.
   - Connect-probes socket to ensure single-instance exclusivity.
   - Binds `RouterServer` on `/tmp/zcoder-base.sock`.
   - Monitors active connections and shuts down after `BASE_IDLE_GRACE_SECS` when connection count reaches zero.
   - Cleans up socket file on clean exit, `SIGINT`, or `SIGTERM`.
   - Serves app open requests through `run_app_open`, driving GUI activation and launch.

Module layout:

```text
src/
  main.rs           # startup orchestration, role dispatch, and tracing setup
  cmd.rs    # CLI parsing with clap
  base_cmd.rs       # `zc base` daemon server entry point and lifecycle
  app_launch.rs     # app open policy, GUI launch, and control supervision
  base_spawner.rs   # connect-or-spawn for daemon clients
  error.rs          # root crate Error and Result
```

Responsibilities:

- parse command-line input through `CliCmd`

- derive startup configuration values such as the base directory

- build `ZcBaseConfig` from the resolved workspace directory and the optional base directory

- connect to or spawn the base daemon through `base_spawner`

- obtain the single `RouterClient` and pass it to `zc_tui::start_tui`

- request desktop app open through a launcher connection and enforce platform graphical session checks

- spawn and supervise the internal GUI process, including the instance claim lock

- own only orchestration-level error conversion

- own debug logging setup

The root binary does not own:

- executor workflow logic

- AI provider calls

- file loading or file-change application

- terminal UI state, rendering, or event handling

- desktop window state, rendering, or GUI event handling

- shared event data definitions

CLI:

- `CliCmd` in `src/cmd.rs` is parsed with `clap`.

- It exposes an optional `prompt` positional, an optional `--dir` flag, and a `--base` flag.

- Subcommands include `base` and `app`; `app` accepts `-n`/`--new-window` and a hidden `--run <WORKSPACE>` internal entry flag.

- With no command, no prompt, and no `--dir`, the default action is to request the desktop app open.

Dependencies:

- `zc-base`: starts the base role (Core initialization and the router loop) and owns the executor error.

- `zc-tui`: owns the terminal UI lifecycle and the interactive loop.

- `zc-gui`: owns the desktop UI lifecycle, windows, and GPUI rendering.

- `zc-core`: shared model types and event contracts.

- `zc-router`: the Core message contract used at the frontend boundary.

## Startup Sequence

```text
root main (zc)
  -> parse CLI
  -> if command == Some(SubCmd::Base) or --base -> run_base_cmd()
  -> if command == Some(SubCmd::App { run: Some(space_dir), .. }) -> run_internal_app(space_dir, runtime)
  -> if command == Some(SubCmd::App { new_window, .. }) -> request_app_open(new_window)
  -> if no command, no prompt, no --dir -> request_app_open(false)
  -> otherwise run the TUI:
       resolve space_dir via find_space_dir(&from_dir)
       init tracing to space_log_file(&space_dir)
       connect_or_spawn(/tmp/zcoder-base.sock, client_info)
            -> RouterClient::uds connect probe
            -> if offline: spawn detached `current_exe() base` and retry with backoff
            -> Attach handshake: send ClientInfo, receive AttachOk(space_id)
       zc_tui::start_tui(router_client, cli_cmd.prompt).await
```

```text
zc app [-n] (or bare zc)
  -> launcher connection: connect_role_or_spawn(..., ClientRole::Launcher)
  -> AppOpenReq { space_dir, new_window, launch_context, deadline }
  -> daemon: resolve space_id via SpaceResolver
  -> if an app-control registration exists:
       AppActivateReq -> GUI focuses or switches workspace
  -> else:
       acquire instance claim lock, validate graphical session,
       spawn `zc app --run <space_dir>`
  -> GUI retains the inherited claim lock, opens app-control and workspace connections,
     and calls zc_gui::run_app
```

## Shared Constants

All path names, directory markers, socket paths, and timeouts are centralized in `zc-common::consts`:
- `BASE_SOCK_PATH`: `/tmp/zcoder-base.sock`
- `ZBASE_DIR_NAME`: `zcoder-base`
- `CONFIG_DIR_NAME`: `.config`
- `WKS_MARKER_DIR_NAME`: `.zcoder`
- `BASE_IDLE_GRACE_SECS`: `5`
- Path helpers live in `zc_common::dirs`.
- `ZCODER_BASE_DIR` optionally overrides `zbase_dir`. It may be absolute or relative to the current working directory of the `zc` command.

## Event Contracts

```rust
// zc-router::msg
pub struct RouterMsg {
    pub msg_id: MsgId,
    pub space_id: Id,
    pub data: RouterMsgData,
}

pub enum RouterMsgData {
    ModelRpcReq(ModelRpcReq),
    ModelRpcRes(ModelRpcReply),
    ModelChange(ModelChangeEvent),
    Exec(ExecCmd),
    ExecEvent(ExecEvent),
    Attach(ClientInfo),
    AttachOk(Id),
    AttachErr(String),
}

// zc-core::exec
pub enum ExecCmd {
    RunPrompt(String),
}

pub struct ExecReq {
    pub space_id: Id,
    pub cmd: ExecCmd,
}

pub enum ExecEvent {
    RunStart(Id),
    RunEnd(Id),
    RunError(Id),
}

// zc-core (types and contracts)
pub struct ModelChangeEvent {
    entity: EntityType,   // Run, Aixc, ...
    action: EntityAction, // Created, Updated, ...
    id: Option<Id>,
    rel_ids: RelIds,      // includes space_id: Option<Id>
}

// zc-tui::core
pub enum TuiEvent {
    Term(Event),
    Action(AppActionEvent),
    Exec(ExecEvent),
    Model(ModelChangeEvent),
    Tick(i64),
    DoRedraw,
}

pub enum AppActionEvent {
    Quit,
    RunPrompt(String),
}
```

- Executor command and event channels are aliased as `ExecCmdTx`/`ExecCmdRx` and `ExecEventTx`/`ExecEventRx`.

- Model RPC requests and replies use `ModelRpcReq` and `ModelRpcReply`, correlated by `msg_id` on `RouterMsg`.

- All UI signals share one `TuiEvent` stream so terminal input, actions, executor status, model changes, and ticks stay ordered in the UI loop.

## Runtime Flow

```text
CLI parse (zcoder)
  -> app open path:
       launcher connection -> [UDS wire] -> RouterServer -> daemon app open policy
       -> activate registered GUI or spawn `zc app --run <space_dir>`
       -> zc_gui::run_app with app-control and workspace RouterClients
  -> TUI path:
       connect_or_spawn(/tmp/zcoder-base.sock) -> RouterClient::uds
       -> zc_tui::start_tui(router_client, ...)
            -> tui_impl: ratatui init, TuiEvent channel, model event loop,
                         exec event loop, terminal reader, ping timer
            -> tui_loop: draw -> recv TuiEvent -> debounce -> handle
```

Action flow across processes:

```text
Terminal input -> TuiEvent::Term  -> tui_event_handlers
App intent     -> TuiEvent::Action -> state + RouterClient -> [UDS wire] -> RouterServer -> base
GUI input      -> BenchState -> RouterClient -> [UDS wire] -> RouterServer -> base
Base           -> event fanout -> client_filter(space_id) -> [UDS wire] -> RouterClient -> TuiEvent::Exec / Model -> TUI state update
Base           -> event fanout -> client_filter(space_id) -> [UDS wire] -> RouterClient -> GUI bench state update
```

## Execution Pipeline

The `RunPrompt` path spans the TUI or desktop GUI, the router, and `zc-base`.

1. The user submits a prompt from the TUI prompt view or the GUI prompt composer.

2. The TUI handler or GUI bench state marks the state as running and routes the intent to `zc-base` through the router.

3. `handle_run_prompt` in `zc-base` creates a `Run` row and emits `ExecEvent::RunStart(run_id)`.

4. Workspace assets are re-synced and the config is hot reloaded before each run.

5. The model is resolved from the explicit model, or from `[maestro] model` through `get_model`, and the base directory is resolved from `--dir`, `[workspace] working_dir`, or `space_dir`.

6. The user prompt is appended to the base chat request, and `exec_air_chat` performs the provider call while recording an `Air` row with timing, tokens, and cost.

7. Raw request and response payloads are cached to `.zcoder` cache files for inspection.

8. The response text is parsed for UDIFFX file changes, which are extracted and applied to the base directory.

9. The remaining text is parsed for `<AIPROG>` Lua scripts, which run through the AIPROG script engine with a directory context scoped to the base directory.

10. Script results and remaining text are combined into the final answer.

11. The `Run` row is updated with the answer and end state, and `ExecEvent::RunEnd(run_id)` is emitted.

12. On failure, the `Run` row is updated with the error and `ExecEvent::RunError(run_id)` is emitted.

13. `ModelChangeEvent` values emitted during the run drive the TUI and GUI work info displays, such as model name, elapsed time, tokens, and cost.

## Data and State

- Persistence uses SQLite through `rusqlite`, and all database access lives in `zc-base`.

- `ModelManager` is a process wide singleton created with `OnceLock` and exposed through `get_model_manager()` in `zc-base`.

- Entities include runs (`RunBmc`) and AI exchanges (`AirBmc`). The `Aixc` entity type maps to AI exchange rows in model events.

- The entity structs and the event contracts live in `zc-core`; the `Db`, the CRUD support, and the `RunBmc`/`AirBmc` accessors live in `zc-base`.

- Model change events are published on entity changes and forwarded to the TUI as `TuiEvent::Model`.

- TUI state is a pure render model: input buffer, waiting flag, status text, last prompt, last answer, last error, scroll positions, and optional system metrics.

- GUI state lives per window and per app: window attachment state (`space_dir`, `space_id`, active client), bench list and selected bench, latest run, prompt draft, and the workspace catalog shown by the title bar switcher. The app-control connection feeds activation and workspace catalog updates.

## Logging

- Debug tracing is written to `.zcoder/debug-log/log.txt` through a non-blocking file appender.

- The tracing subscriber is configured with an `EnvFilter` that enables `debug` for the application crates.

- The non-blocking guard is kept alive for the process lifetime so buffered logs are flushed.

- The detached GUI writes its diagnostics to `app.log` in the base data directory.

## Error Ownership

- Each crate owns its own `Error` and `Result`.

- `zc-common::Error` covers shared utility failures and is not a workspace wide error.

- `zc-core` mostly exposes plain types; any type-level failure is local to `zc-core`.

- `zc-router` owns the message contract errors, including `ModelRpcError` for a failed model RPC.

- `zc-base` owns the executor, config, provider, filesystem, database, model, and file change application errors.

- `zc-tui::Error` covers terminal, UI, and lifecycle failures.

- `zc-gui` has no crate-level error type; it surfaces `zc_router::Error` and user-facing UI messages.

- The root binary owns only orchestration-level conversion in `src/error.rs`:

  - `Custom`

  - `SimpleFs`

  - `ZcBase(zc_base::exec::Error)`

  - `ZcTui(zc_tui::Error)`

- Errors are converted at the crate boundary where they originate.

## Design Considerations

- The workspace is split by runtime responsibility rather than by technology, so the base and the TUI can evolve independently.

- A thin root binary makes startup easy to audit and prevents domain behavior from accumulating in the binary crate.

- A narrow `zc-common` avoids creating a large shared dependency that every crate must accept.

- `zc-core` is types and contracts only, so the compiler can enforce the boundary: no crate reaches SQLite through it.

- Only `zc-base` opens a connection, so the database has a single home and the later process split stays a transport swap.

- One app event stream in the TUI keeps terminal input, actions, executor status, model events, and ticks consistently ordered.

- The base boundary keeps long running work, AI calls, and file changes out of the UI loop.

- The asset runtime keeps workspace `.zcoder` state reproducible while preserving user edits.

- The module structure is intentionally modular so navigation, scrolling, popups, and richer run views can be added without turning `tui_loop.rs` or `main_view.rs` into catch all files.

- The desktop GUI runs in its own process detached from the daemon, so a renderer crash or window close does not tear down execution state or persistence.

- A single instance claim lock, inherited over stdin by the GUI, prevents two GUI processes for the same daemon socket; the daemon checks app-control registration before spawning.

- The GUI uses one app-control connection for activation and workspace catalog traffic, plus one workspace connection per window, so workspace switching and new windows are per-window router attachments.

- `zc-gui` sits beside `zc-tui` in the dependency stack and depends only on `zc-router`, `zc-core`, and `zc-common`, so both frontends share the same contract and neither can reach the database directly.
