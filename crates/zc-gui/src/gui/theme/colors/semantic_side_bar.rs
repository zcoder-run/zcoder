use super::{ColorScheme, semantic_base::BaseColors};
use gpui::Hsla;

#[allow(dead_code)]
pub(in crate::gui) struct SideBarColors {
	pub bkg: Hsla,
	pub txt_row: Hsla,
	pub bkg_selected_row: Hsla,
	pub txt_selected_row: Hsla,
}

/// Sidebar
impl SideBarColors {
	pub(super) fn from_scheme(s: &ColorScheme, base: &BaseColors) -> Self {
		Self {
			bkg: s.dl(s.slate.s900(), s.slate.s150()),
			txt_row: s.dl(s.slate.s400(), s.slate.s700()),
			bkg_selected_row: base.bkg_selected,
			txt_selected_row: base.txt_selected,
		}
	}
}
