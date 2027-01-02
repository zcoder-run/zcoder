# zc-gui Specification

## Intent

Define the desktop GUI crate `zc-gui`: the GPUI process launched by the daemon, how it connects to the router, how its windows, states, and views are structured, and how it themes.

Scope:

- process entry (`run_app`) and the `ControlEvent` seam with the root binary

- connection roles: one app-control connection per process and one workspace connection per window

- window lifecycle and control-event routing

- frontend model controllers (FMC), states, and views

- theming and shared UI preferences

Out of scope:

- app-open policy, GUI launch, and the instance-claim lock (`src/app_launch.rs` in the root binary)

- router transport and contract (`zc-router`)

- bench and run domain logic (`zc-base`)

Public surface:

```rust
// zc-gui
pub use gui::{ControlEvent, run_app};

pub enum ControlEvent {
	Activate(zc_router::AppActivateReq),
	Disconnected,
	Reconnected(zc_router::RouterClient),
}

pub fn run_app(
	space_dir: String,
	client: zc_router::RouterClient,   // workspace connection for the initial window
	control: zc_router::RouterClient,  // app-control connection
	socket_path: simple_fs::SPath,
	runtime: tokio::runtime::Handle,
	events: tokio::sync::mpsc::Receiver<ControlEvent>,
);
```

## Code Design

### System Overview

**Goal:** show the GUI process parts, the two connection kinds, and the supervisor that feeds control events.

```mermaid
flowchart LR
    daemon[zc base]
    supervisor[Supervisor]
    catalog[Catalog FMC]
    app[App]
    window[Window]

    daemon <-->|control UDS| supervisor
    daemon <-->|control UDS| catalog
    supervisor -->|ControlEvent| app
    app -->|connect| catalog
    app -->|opens| window
    window <-->|workspace UDS| daemon
```

- **daemon**: the `zc base` process hosting `RouterServer`; serves both connection kinds.

- **supervisor**: the root binary's control supervisor (`src/app_launch.rs`); receives `AppActivate` over the shared app-control connection, forwards `ControlEvent::Activate`, and drives reconnect with backoff.

- **catalog**: the process-wide `SpaceCatalogFmc`; queries and watches the workspace catalog over the shared app-control connection.

- **app**: the `run_app` foreground; wires globals, actions, window lifecycle, and the control-event loop, connects the catalog FMC, and opens windows.

- **window**: one per workspace window; `RootView` and its `BenchFmc` use a dedicated workspace connection created at attach time.

Cross-cutting:

- The supervisor and the catalog FMC share one app-control connection, a single `RouterClient` cloned at startup.

- Each window holds its own workspace connection; a new window attaches a fresh one.

- `ControlEvent::Reconnected` carries the new control client, and the app loop reconnects the catalog FMC with it.

### Frontend Data Flow

**Goal:** show how router data reaches the rendered views through the FMC and state layers.

```mermaid
flowchart LR
    router[RouterClient]
    fmc[FMC]
    state[State]
    view[View]

    router -->|events| fmc
    fmc -->|typed event| state
    state -->|notify| view
    view -->|actions| state
    state -->|RPC| fmc
    fmc -->|request| router
```

- **RouterClient**: the router client handle for the connection kind.

- **FMC**: a GPUI entity per domain (`BenchFmc`, `SpaceCatalogFmc`); runs router work off the UI thread and emits typed events; does not cache view data or call `notify`.

- **State**: a GPUI entity per concern (`BenchState`, `SpaceCatalogState`); owns fetching, displayed data, loading, error, and generation, and notifies GPUI when observable state changes.

- **View**: a rendered GPUI entity (`RootView`, `SpaceView`, `TitleView`, `SpaceNavView`, `RunPopupView`); reads state in `render` and delegates actions to state.

Cross-cutting:

- The app-control connection drives `SpaceCatalogFmc`; workspace connections drive `BenchFmc`.

- `BenchFmc` watches `ModelChange` events; `SpaceCatalogFmc` watches catalog invalidations.

### Startup Sequence

**Goal:** show startup order from the root binary to the first window.

```mermaid
sequenceDiagram
    participant launch as app_launch
    participant daemon as zc base
    participant gui as zc-gui

    launch->>daemon: AppControl attach
    launch->>daemon: workspace attach
    launch->>gui: run_app(workspace, control, events)
    gui->>daemon: catalog connect
    gui->>gui: open initial window
```

- `app_launch` creates the app-control and initial workspace connections, spawns the supervisor, and calls `run_app`.

- `run_app` connects the catalog FMC with the control client before opening the initial window with the workspace client.

### Window Lifecycle

- `open_root_window` restores bounds, opens the window, wraps the `RootView` in `gpui_component::Root`, and registers the `SpaceWindow`.

- The `SpaceWindows` global tracks each open window by `WindowId`, `WindowHandle<Root>`, and `Entity<RootView>`.

- `setup_window_lifecycle` removes the closed window and quits the app when no window remains.

- The initial window uses the workspace client passed to `run_app`.

- A new window from `ControlEvent::Activate { new_window: true }` attaches a new workspace client through `SpaceIo::attach` on the Tokio runtime, checks the resolved space id, and opens a window.

### Control Events

`run_app` reads `ControlEvent` values from the supervisor:

1. `Activate` with `new_window = false`: activate the last window and call `RootView::switch_space`. If already attached to the requested space, it focuses the prompt; otherwise it attaches.

2. `Activate` with `new_window = true`: attach a new workspace client to the requested directory, verify the space identity, and open a new window.

3. `Disconnected`: disconnect the catalog FMC and every space view.

4. `Reconnected(control)`: reconnect the catalog FMC with the new control client and restore each space view's attachment.

### Connections

- App-control, one per process: queries `WorkspaceCatalog`, receives `WorkspaceCatalogChanged`, and receives `AppActivate`; shared by the supervisor and `SpaceCatalogFmc`.

- Workspace, one per window: sends bench and run RPCs and receives `ModelChange` events; owned by `BenchFmc`.

- Both connections announce `ClientKind::App`; the app-control connection uses `ClientRole::AppControl` and the workspace connection uses the default workspace role.

- `SpaceIo` carries the Tokio runtime handle and socket path needed to attach new workspace clients.

### Views and States

- `RootView`: per-window view; owns the current `space_dir`, `space_id`, `RouterClient`, and attach task; creates `TitleView` and `SpaceView`, handles `SpaceSelected`, and attaches with retry.

- `SpaceView`: main layout; owns `BenchState`, the prompt `TextareaState`, and `TextPopup`; renders `SpaceNavView` and the main pane.

- `TitleView`: title bar with the workspace switcher and theme toggle, plus the workspace menu popup.

- `SpaceNavView`: bench list sidebar with a create button.

- `RunPopupView`: interactive modal for User Prompt, AI Prompt, AI Response, and User Response. It renders a `TabContainerView` from live state and delegates activation to `BenchState`. The modal traverses tabs and AI Prompt message controls with Tab and Shift-Tab. `AiPromptView` lays out calls, roles, and stored fields; `ZcContentView` displays literal text without owning a scrollbar.

- `BenchState`: benches, selection, latest run, refresh, submission, errors, and grouped run-popup state; created per `SpaceView`.

- `SpaceCatalogState`: catalog entries and status; created once in `run_app` and shared across windows.

- `BenchFmc`: per-window FMC bound to a workspace client; runs RPCs on the Tokio runtime and emits `ActiveChanged`, `RunChanged`, and `Disconnected`.

- `SpaceCatalogFmc`: process-wide FMC bound to the app-control client; queries the catalog with a 5 second timeout and retries after failure.

The rendered hierarchy is detailed in `dev/specs/spec-gui-layout.md`.

### Run Details Lifecycle

- `BenchFmc` exposes workspace-scoped availability and per-tab reads. The latest-run display does not preload popup content.

- The popup checks availability before choosing an opening body. It tries AI Response, User Prompt, User Response, and AI Prompt in that order, advancing on absence but not on read failure.

- `BenchState` caches bodies for the displayed run. A refresh marks cached entries stale without clearing visible content. Only the active body or an explicitly requested body is refreshed while the popup is open; inactive bodies are loaded when activated.

- Tab focus is separate from selection. The popup keeps the active body and its scroll position while a different tab loads or fails, and restores each tab's own scroll position when returning to it within the modal.

- Dismissal stops scheduling body refreshes while preserving the cache for the same run and connection. Bench or run replacement and disconnection clear the cache. Request identity, revision, and current tab intent prevent obsolete replies from replacing visible content.

### Module Layout

```text
crates/zc-gui/src/
  lib.rs                  # public re-exports: ControlEvent, run_app
  gui/
    mod.rs                # module registry
    app.rs                # run_app, window lifecycle, control-event loop
    actions/              # shortcuts: color mode, zoom, quit, text popup keys
    assets/               # embedded SVG icons (AppAssets, AppIcon)
    comp/                 # reusable components: Bico, popup, TextPopup, Timer
    fmc/                  # frontend model controllers: BenchFmc, SpaceCatalogFmc
    global/               # app-wide shared state: UiPrefsState
    support/              # low-level helpers: oklch color
    theme/                # color schemes, semantic colors, component theme
    view/                 # rendered views and their state
    win/                  # window bounds persistence
```

- `actions/` binds app-wide shortcuts through `app.bind_keys` and `app.on_action`.

- `comp/` holds `Bico` (icon button), `popup` (centered overlay below an anchor), and `TextPopup` (modal with focus management).

- `theme/` holds `ColorScheme` (OKLCH scales), `ThemeColors` (semantic groups), `component_theme` (gpui_component mapping), fonts, and `ThemeMode`.

- `win/` holds `WindowBoundsStore`, which persists bounds to `last_windows.toml`.

### Theming and Preferences

- `support::color::oklch` converts OKLCH to GPUI `Hsla`.

- `ColorScheme` holds `chrome`, `prime`, and `slate` scales for a `ThemeMode` (`Dark` or `Light`).

- `ThemeColors` global holds `BaseColors`, `ChatColors`, and `SideBarColors`.

- `apply_component_theme` maps the scheme onto the `gpui_component::Theme` and sets the normal and mono fonts.

- `UiPrefsState` global holds the zoom (`rem_size`) and color mode and applies both on change.

### Window Bounds

- `WindowBoundsStore` loads and saves `last_windows.toml` under the base `.cache` directory.

- It saves on window bounds change through `observe_window_bounds` and ignores invalid values.

- Writes are atomic through a temp file rename.

## Design Considerations

- The GUI runs in its own process, so a window close or renderer failure does not tear down execution or persistence.

- Splitting connections by role matches the router contract: one app-control connection for catalog and activation, and one workspace connection per window for RPCs and model events.

- The `ControlEvent` seam keeps reconnect and lock handling in the supervisor while zc-gui focuses on rendering.

- The FMC, state, and view split keeps router work off the render path; views read state and delegate actions.

- The catalog FMC and bench FMC stay decoupled because they bind to different connection kinds and event streams.

- OKLCH theming keeps the palette perceptually uniform and lets semantic groups hide raw scale steps from views.

- Window bounds persistence is best-effort and atomic, so a bad write cannot leave a partial file.
