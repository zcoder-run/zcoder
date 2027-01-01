use super::ColorScheme;
use super::semantic_base::BaseColors;
use crate::gui::support::color::oklch;
use gpui::Hsla;

#[allow(dead_code)]
pub(in crate::gui) struct SideBarColors {
	pub bkg: Hsla,
	pub txt_row: Hsla,
	pub bkg_hover: Hsla,
	pub bkg_selected_row: Hsla,
	pub bkg_selected_hover: Hsla,
	pub txt_selected_row: Hsla,
}

/// Sidebar
impl SideBarColors {
	pub(super) fn from_scheme(s: &ColorScheme, base: &BaseColors) -> Self {
		Self {
			bkg: s.dl(oklch(0.17, 0.014, 255.), s.slate.s150()),
			txt_row: s.dl(s.slate.s400(), s.slate.s700()),
			bkg_hover: s.dl(oklch(0.21, 0.016, 255.), base.bkg_hover),
			bkg_selected_row: s.dl(oklch(0.25, 0.018, 255.), base.bkg_selected),
			bkg_selected_hover: s.dl(oklch(0.29, 0.020, 255.), base.bkg_hover),
			txt_selected_row: s.dl(s.chrome.s100(), base.txt_selected),
		}
	}
}
