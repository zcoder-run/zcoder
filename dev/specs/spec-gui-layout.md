# GUI Layout

## Intent

Describe the rendered hierarchy of a GUI workspace window, including where the workspace switcher and latest bench result appear.

For the GUI process, connection roles, window lifecycle, and theming, see `dev/specs/spec-zc-gui.md`.

## Code Design

### View Hierarchy

Each workspace window mounts a `zc_gui::gui::view::root_view::RootView` inside `gpui_component::Root`. The tree shows visual containment, not entity ownership. Typed views use fully qualified Rust names; other labels name layout regions or controls. Conditional elements are marked in parentheses.

```text
gpui_component::Root
`-- zc_gui::gui::view::root_view::RootView
    `-- zc_gui::gui::view::space_view::SpaceView
        |-- Bench sidebar
        |   `-- Scrollable bench list or status message
        `-- Main pane
            |-- zc_gui::gui::view::title_view::TitleView
            |   |-- Title bar
            |   |   |-- Workspace switcher
            |   |   `-- Theme toggle
            |   `-- Workspace menu (when open, overlaid below the title bar)
            |       `-- Scrollable workspace list or catalog status
            |-- Bench content
            |   |-- Refresh error and Retry button (when available)
            |   |-- Scrollable latest result
            |   |   |-- Status, optional metrics, and run details button
            |   |   |-- Prompt and answer or error
            |   |   `-- Placeholder (when there is no run to show)
            |   |-- Prompt submission error (when present)
            |   `-- Prompt textarea and Send button (when a bench is selected)
            `-- Workspace attachment error (when present)
        `-- Run details modal (when open, overlaid on the workspace)
            |-- Tab bar: User Prompt, AI Prompt, AI Response, and User Response
            |-- Loading, unavailable, or retry feedback (when present)
            `-- One scrollable content body
```

- `app.rs` creates the component root and the `RootView` for each window. `RootView` creates both `TitleView` and `SpaceView`, but `SpaceView` renders `TitleView` inside the main pane.

- The sidebar sits beside the main pane and reserves title-bar height at the top. The title bar belongs to the main pane and does not span the sidebar.

- The workspace menu is a deferred popup anchored below the title bar. The bench list and latest result have their own scroll areas.

- The run details modal is centered and uses 80% of the workspace window's width and height, updating as the window resizes. Its tab bar wraps at narrow widths and leaves room for the close control. Unavailable tabs remain activatable to explain why their content is missing. The current body stays visible while another tab loads or fails.

- Left and Right move focus within the tab bar without selecting a tab. Tab and Shift-Tab traverse the tabs and the visible AI Prompt message controls. Each tab retains its scroll position while the modal is open.

All source paths below are relative to `crates/zc-gui/src/gui/`:

- `app.rs` and `view/root_view.rs`: window setup and view composition.

- `view/space_view.rs`: sidebar, main pane, latest result, and prompt composer.

- `view/title_view.rs` and `comp/popup.rs`: title bar, workspace menu, and popup positioning.

- `view/space/run_popup_view.rs`, `comp/tabs/`, and `comp/text_popup.rs`: run details tabs, content, and modal interaction.

## Design Considerations

The tree shows where elements appear, while the notes distinguish that layout from entity ownership. The workspace menu is marked as an overlay because opening it does not push the bench content down.
