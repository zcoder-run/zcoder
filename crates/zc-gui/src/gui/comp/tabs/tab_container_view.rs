use super::{TabBarView, TabContentView};
use gpui::{App, IntoElement, ParentElement, Rems, RenderOnce, Styled, Window, div, rems};

#[derive(IntoElement)]
pub(in crate::gui) struct TabContainerView {
	bar: TabBarView,
	content: TabContentView,
	options: TabOptions,
}

pub(in crate::gui) struct TabOptions {
	pub content_padding_x: Rems,
	pub content_padding_bottom: Rems,
}

/// Constructor.
impl TabContainerView {
	pub(in crate::gui) fn new(bar: TabBarView, content: TabContentView, options: impl Into<TabOptions>) -> Self {
		Self {
			bar,
			content,
			options: options.into(),
		}
	}
}

/// Rendering.
impl RenderOnce for TabContainerView {
	fn render(self, _win: &mut Window, _app: &mut App) -> impl IntoElement {
		div()
			// -- Layout
			.size_full()
			.min_w_0()
			.min_h_0()
			.flex()
			.flex_col()
			.gap_2()
			// -- Content
			.child(self.bar)
			.child(
				div()
					.flex()
					.flex_col()
					.flex_1()
					.min_w_0()
					.min_h_0()
					.px(self.options.content_padding_x)
					.pb(self.options.content_padding_bottom)
					.child(self.content),
			)
	}
}

/// Default content insets.
impl Default for TabOptions {
	fn default() -> Self {
		Self {
			content_padding_x: rems(0.75),
			content_padding_bottom: rems(0.5),
		}
	}
}

// region:    --- Froms

/// Optional container configuration.
impl From<Option<TabOptions>> for TabOptions {
	fn from(options: Option<TabOptions>) -> Self {
		options.unwrap_or_default()
	}
}

// endregion: --- Froms
