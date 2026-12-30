//! Reusable GUI components.

// region:    --- Modules

mod bico;
mod popup;
mod text_popup;
pub(super) mod timer;

pub(super) use bico::Bico;
pub(super) use popup::popup;
pub(super) use text_popup::{TextPopup, bind_text_popup_keys};

// endregion: --- Modules
