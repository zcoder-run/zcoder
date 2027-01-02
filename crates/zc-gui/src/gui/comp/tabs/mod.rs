//! Caller-controlled tabs with a separate keyboard focus model.

// region:    --- Modules

mod tab_bar_view;
mod tab_container_view;
mod tab_content_view;
mod tab_item_view;

pub(in crate::gui) use tab_bar_view::{TabBarView, bind_tab_bar_keys};
pub(in crate::gui) use tab_container_view::{TabContainerView, TabOptions};
pub(in crate::gui) use tab_content_view::TabContentView;
pub(in crate::gui) use tab_item_view::TabItemView;

// endregion: --- Modules
