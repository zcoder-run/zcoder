use gpui::{
	App, InteractiveElement, IntoElement, MouseDownEvent, ParentElement, Pixels, Styled, Window, deferred, div,
};

/// Overlays a centered popup below an anchor in a relatively positioned parent.
pub(in crate::gui) fn popup(
	anchor_height: Pixels,
	max_width: Pixels,
	content: impl IntoElement,
	on_dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
	div()
		// -- Layout
		.absolute()
		.top_0()
		.left_0()
		.w_full()
		.flex()
		.justify_center()
		// -- Content
		.child(
			deferred(
				div()
					// -- Layout
					.w_full()
					.max_w(max_width)
					.pt(anchor_height)
					// -- Content
					.child(content)
					// -- Behavior
					// Include the anchor in the dismissal bounds so its click can toggle the popup.
					.on_mouse_down_out(on_dismiss),
			)
			.with_priority(1),
		)
}
