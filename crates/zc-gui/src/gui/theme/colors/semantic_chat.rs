use super::ColorScheme;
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
}

/// Chat conversation and composer
impl ChatColors {
	pub(super) fn from_scheme(s: &ColorScheme) -> Self {
		Self {
			txt: s.dl(s.slate.s200(), s.slate.s800()),
			bkg: s.dl(s.slate.s850(), s.slate.s100()),
			bkg_outgoing: s.dl(s.slate.s700(), s.slate.s300()),
			txt_outgoing: s.dl(s.slate.s200(), s.slate.s800()),
			bkg_incoming: s.dl(s.slate.s800(), s.slate.s200()),
			txt_incoming: s.dl(s.slate.s300(), s.slate.s700()),
			bkg_composer: s.dl(s.slate.s900(), s.slate.s050()),
			bdr_composer: s.dl(s.slate.s700(), s.slate.s500()),
			txt_composer_placeholder: s.dl(s.slate.s400(), s.slate.s700()),
			bkg_send: s.dl(s.prime.s300(), s.prime.s500()),
		}
	}
}
