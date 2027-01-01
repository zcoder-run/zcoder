# GUI Component Specification

## Intent

Use this guide to choose an existing component in `crates/zc-gui/src/gui/comp/` before building a new control or overlay.

## Code Design

### System Overview

**Goal:** show what a view renders and what it retains as state.

```mermaid
flowchart LR
    view[View]
    controls[Controls]
    timer[Timer]

    view -->|render| controls
    view -->|owns| timer
    timer -->|entity notification| view
```

- **View**: chooses controls and owns their application state and actions.

- **Controls**: render icons, buttons, or overlays; `TextPopup` also manages modal focus.

- **Timer**: state-only helper that notifies its owning GPUI entity after a delay.

### Component Selection

- `Ico`: use for a noninteractive SVG. It standardizes icon size and takes an explicit color. Use `AppIcon` for named application assets.

- `Bico`: use for compact, icon-only controls. Add a tooltip to name the action. Use `Pill` when a tab needs a solid selected surface.

- `Pill`: use for a rounded action or tab when a visible label helps users distinguish choices. The icon and label are independently optional. Use `Bico` instead when an icon-only control is all the layout needs.

- `popup`: use for a lightweight menu or chooser below an anchor in a relatively positioned parent. It delegates outside-click dismissal to the caller and keeps the anchor inside the dismissal bounds so the trigger can toggle it.

- `TextPopup`: use for modal text or an editor that needs a backdrop and focus restoration. Use `open` for read-only content with keyboard dismissal, and `open_editor` when typing keys such as Enter and Space must remain available to the editor.

- Use `TextPopup::open_interactive` for read-only content with interactive controls. The content handles Tab, Shift-Tab, arrow navigation, and Enter or Space activation. The modal handles Escape, focus restoration, and notification on close.

- `ZcContentView`: defaults to `ZcContentRenderMode::Md` for Markdown. Select `Mono` to show the full prepared text in the theme's monospace font without interpreting Markdown. `from_json` decodes JSON strings, formats other JSON values as YAML, and keeps the original input if parsing or formatting fails. YAML gets a code fence only in `Md` mode. The caller owns fetching, surrounding layout, and scrolling.

- `VerticalScrollbar`: use for a bounded vertical scroll area with the main space view's scrollbar style. Track the scrolling element with `scroll_handle()`, reserve `WIDTH` for the gutter, and render `overlay()` after the viewport. Use symmetric vertical viewport padding if any. The run popup uses one scrollbar around the active tab's whole body, not one per `ZcContentView`.

- `Timer`: use when a view must redraw after a one-shot delay. Store it on the owning state, read `is_elapsed()` when needed, and drop it to cancel the pending notification.

## Design Considerations

- The run status row uses an icon-only `Bico` for details. The popup uses four labeled `Pill` tabs and a solid selected surface. Unavailable styling is independent of activation so a pill can explain why its content is missing.

- Prefer an anchored `popup` for local choices and `TextPopup` for content that needs modal focus. This keeps lightweight menus from taking over keyboard interaction.
