use super::ColorScheme;
use crate::gui::support::color::oklch;
use gpui::Hsla;

#[allow(dead_code)]
pub(in crate::gui) struct ChatColors {
	pub txt: Hsla,
	pub bkg: Hsla,
	pub bkg_outgoing: Hsla,
	pub txt_outgoing: Hsla,
	pub bkg_incoming: Hsla,
	pub txt_incoming: Hsla,
	pub bkg_composer: Hsla,
	pub bdr_composer: Hsla,
	pub txt_composer_placeholder: Hsla,
	pub bkg_send: Hsla,
	pub txt_prompt_user: Hsla,
	pub txt_prompt_system: Hsla,
	pub bar_prompt: Hsla,
	pub bar_work: Hsla,
	pub bar_answer: Hsla,
	pub bar_error: Hsla,
}

/// Chat conversation and composer
impl ChatColors {
	pub(super) fn from_scheme(s: &ColorScheme) -> Self {
		Self {
			txt: s.dl(s.slate.s200(), s.slate.s800()),
			bkg: s.dl(oklch(0.15, 0.012, 255.), s.slate.s100()),
			bkg_outgoing: s.dl(s.slate.s700(), s.slate.s300()),
			txt_outgoing: s.dl(s.slate.s200(), s.slate.s800()),
			bkg_incoming: s.dl(s.slate.s800(), s.slate.s200()),
			txt_incoming: s.dl(s.slate.s300(), s.slate.s700()),
			bkg_composer: s.dl(s.slate.s900(), s.slate.s050()),
			bdr_composer: s.dl(s.slate.s700(), s.slate.s500()),
			txt_composer_placeholder: s.dl(s.slate.s400(), s.slate.s700()),
			bkg_send: s.dl(s.prime.s300(), s.prime.s500()),
			txt_prompt_user: s.dl(oklch(0.76, 0.10, 245.), oklch(0.46, 0.13, 245.)),
			txt_prompt_system: s.dl(oklch(0.76, 0.12, 300.), oklch(0.45, 0.14, 300.)),
			bar_prompt: s.dl(s.prime.s400(), s.prime.s600()),
			bar_work: s.dl(oklch(0.78, 0.12, 92.), oklch(0.53, 0.10, 82.)),
			bar_answer: s.dl(oklch(0.73, 0.13, 150.), oklch(0.50, 0.11, 150.)),
			bar_error: s.dl(oklch(0.71, 0.15, 25.), oklch(0.51, 0.16, 25.)),
		}
	}
}
