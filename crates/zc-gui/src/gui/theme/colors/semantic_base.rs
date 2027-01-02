use super::ColorScheme;
use crate::gui::support::color::oklch;
use gpui::{Hsla, rgb};

#[allow(dead_code)]
pub(in crate::gui) struct BaseColors {
	// -- Shared chrome and foregrounds
	pub txt_primary: Hsla,
	pub win_border: Hsla,
	pub win_background: Hsla,
	pub bkg_switcher: Hsla,
	pub txt_switcher_inactive: Hsla,

	// -- Shared content and navigation surfaces
	pub bkg_navigation: Hsla,
	pub bkg_content: Hsla,
	pub bkg_surface_raised: Hsla,
	pub bkg_surface_emphasized: Hsla,
	pub bkg_popup: Hsla,
	pub bdr_popup: Hsla,

	// -- Shared text hierarchy
	pub txt_content: Hsla,
	pub txt_emphasis: Hsla,
	pub txt_secondary: Hsla,
	pub txt_muted: Hsla,

	// -- Shared input and interaction colors
	pub bkg_input: Hsla,
	pub bdr_input: Hsla,
	pub txt_placeholder: Hsla,
	pub bkg_hover: Hsla,
	pub bkg_selected: Hsla,
	pub bkg_selected_hover: Hsla,
	pub txt_selected: Hsla,
	pub bkg_accent: Hsla,

	// -- Icon colors by interaction state
	pub ico_default: Hsla,
	pub ico_active: Hsla,
	pub ico_disabled: Hsla,
	pub bkg_icon_tab_selected: Hsla,
	pub ico_tab_selected: Hsla,

	// -- Tab bar and tab states
	pub bkg_tab_selected: Hsla,
	pub txt_tab_selected: Hsla,
	pub txt_tab_inactive: Hsla,
	pub bkg_tab_hover: Hsla,
	pub bdr_tab_bar: Hsla,
}

/// Scheme mapping
impl BaseColors {
	pub(super) fn from_scheme(s: &ColorScheme) -> Self {
		let window_black = oklch(0., 0., 0.);
		Self {
			txt_primary: s.dl(s.chrome.s100(), s.chrome.s900()),
			win_border: s.dl(s.chrome.s950(), s.chrome.s200()),
			win_background: s.dl(window_black, s.chrome.s050()),
			bkg_switcher: s.dl(s.chrome.s950(), s.chrome.s100()),
			txt_switcher_inactive: s.dl(s.chrome.s400(), s.chrome.s700()),

			bkg_navigation: s.dl(s.slate.s900(), s.slate.s100()),
			bkg_content: s.dl(window_black, s.slate.s150()),
			bkg_surface_raised: s.dl(s.slate.s800(), s.slate.s200()),
			bkg_surface_emphasized: s.dl(s.slate.s700(), s.slate.s300()),
			bkg_popup: s.dl(s.slate.s800(), s.slate.s150()),
			bdr_popup: s.dl(s.slate.s700(), s.slate.s300()),

			txt_content: s.dl(s.slate.s200(), s.slate.s800()),
			txt_emphasis: s.dl(s.slate.s200(), s.slate.s800()),
			txt_secondary: s.dl(s.slate.s300(), s.slate.s700()),
			txt_muted: s.dl(s.slate.s400(), s.slate.s700()),

			bkg_input: s.dl(s.slate.s900(), s.slate.s050()),
			bdr_input: s.dl(s.slate.s700(), s.slate.s500()),
			txt_placeholder: s.dl(s.slate.s400(), s.slate.s700()),
			bkg_hover: s.dl(oklch(0.40, 0.075, 255.), oklch(0.90, 0.045, 255.)),
			bkg_selected: s.dl(s.prime.s700(), s.prime.s300()),
			bkg_selected_hover: s.dl(s.prime.s600(), s.prime.s400()),
			txt_selected: s.dl(s.prime.s200(), s.prime.s900()),
			bkg_accent: s.dl(s.prime.s300(), s.prime.s500()),

			ico_default: s.dl(s.chrome.s050(), s.chrome.s950()),
			ico_active: s.dl(s.prime.s200(), s.prime.s900()),
			ico_disabled: s.chrome.s500(),
			bkg_icon_tab_selected: oklch(1., 0., 0.),
			ico_tab_selected: window_black,

			bkg_tab_selected: rgb(0xffffff).into(),
			txt_tab_selected: s.dl(rgb(0x111111).into(), s.chrome.s950()),
			txt_tab_inactive: s.dl(rgb(0xd4d4d4).into(), s.slate.s800()),
			bkg_tab_hover: s.dl(rgb(0x181818).into(), s.slate.s200()),
			bdr_tab_bar: s.dl(rgb(0x303030).into(), s.slate.s300()),
		}
	}
}
