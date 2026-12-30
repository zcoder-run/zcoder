#![allow(unused)]

use crate::gui::support::color::oklch;
use gpui::Hsla;

/// Thirteen fixed ordinal steps, from 050 (lightest) to 950 (darkest).
#[derive(Clone, Copy, Debug)]
pub(in crate::gui) struct Scale([Hsla; 13]);

/// Constructor
impl Scale {
	/// Converts OKLCH steps in order: 050, 100, 150, 200, 300, 400, 500, 600, 700, 800, 850, 900, 950.
	pub(super) fn new_oklch(steps: [(f32, f32, f32); 13]) -> Self {
		Self(steps.map(|(lightness, chroma, hue)| oklch(lightness, chroma, hue)))
	}
}

/// Swatches
impl Scale {
	pub fn s050(&self) -> Hsla {
		self.0[0]
	}

	pub fn s100(&self) -> Hsla {
		self.0[1]
	}

	pub fn s150(&self) -> Hsla {
		self.0[2]
	}

	pub fn s200(&self) -> Hsla {
		self.0[3]
	}

	pub fn s300(&self) -> Hsla {
		self.0[4]
	}

	pub fn s400(&self) -> Hsla {
		self.0[5]
	}

	pub fn s500(&self) -> Hsla {
		self.0[6]
	}

	pub fn s600(&self) -> Hsla {
		self.0[7]
	}

	pub fn s700(&self) -> Hsla {
		self.0[8]
	}

	pub fn s800(&self) -> Hsla {
		self.0[9]
	}

	pub fn s850(&self) -> Hsla {
		self.0[10]
	}

	pub fn s900(&self) -> Hsla {
		self.0[11]
	}

	pub fn s950(&self) -> Hsla {
		self.0[12]
	}
}
