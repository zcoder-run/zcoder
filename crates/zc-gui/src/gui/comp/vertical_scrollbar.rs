use gpui::{
	Bounds, DispatchPhase, HitboxBehavior, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
	MouseUpEvent, Pixels, ScrollHandle, Styled, canvas, fill, point, px, size,
};
use std::cell::Cell;
use std::rc::Rc;

pub(in crate::gui) struct VerticalScrollbar {
	scroll: ScrollHandle,

	/// Pointer distance from the top of the thumb while it is being dragged.
	grab: Rc<Cell<Option<Pixels>>>,
}

const SCROLLBAR_THUMB_WIDTH: Pixels = px(6.);
const SCROLLBAR_THUMB_MIN_LENGTH: Pixels = px(24.);

/// Viewport integration.
impl VerticalScrollbar {
	pub(in crate::gui) const WIDTH: Pixels = px(12.);

	pub(in crate::gui) fn scroll_handle(&self) -> &ScrollHandle {
		&self.scroll
	}

	/// Painted from the app colors and the metrics of the scroll area, which is laid out earlier in the same frame.
	pub(in crate::gui) fn overlay(&self, color: Hsla) -> impl IntoElement + use<> {
		let scroll = self.scroll.clone();
		let grab = self.grab.clone();
		canvas(
			|bounds, win, _| win.insert_hitbox(bounds, HitboxBehavior::Normal),
			move |track, hitbox, win, _| {
				let Some(thumb) = ScrollThumb::from_scroll(track, &scroll) else {
					grab.set(None);
					return;
				};

				// -- Paint
				let thumb_bounds = Bounds {
					origin: point(
						track.origin.x + (track.size.width - SCROLLBAR_THUMB_WIDTH) / 2.,
						track.origin.y + thumb.top,
					),
					size: size(SCROLLBAR_THUMB_WIDTH, thumb.length),
				};
				win.paint_quad(fill(track, color.opacity(0.08)));
				win.paint_quad(fill(thumb_bounds, color.opacity(0.5)).corner_radii(px(3.)));

				// -- Start drag, or jump to the clicked track position
				win.on_mouse_event({
					let scroll = scroll.clone();
					let grab = grab.clone();
					move |event: &MouseDownEvent, phase: DispatchPhase, win, app| {
						if !phase.bubble() || event.button != MouseButton::Left || !hitbox.is_hovered(win) {
							return;
						}
						let pointer = event.position.y - track.origin.y;
						let on_thumb = pointer >= thumb.top && pointer <= thumb.top + thumb.length;
						let distance = if on_thumb {
							pointer - thumb.top
						} else {
							thumb.length / 2.
						};
						grab.set(Some(distance));
						scroll.set_offset(point(scroll.offset().x, thumb.offset_at(pointer - distance)));
						app.stop_propagation();
						win.refresh();
					}
				});

				// -- Drag
				win.on_mouse_event({
					let grab = grab.clone();
					move |event: &MouseMoveEvent, phase: DispatchPhase, win, app| {
						if !phase.capture() {
							return;
						}
						let Some(distance) = grab.get() else {
							return;
						};
						if event.pressed_button != Some(MouseButton::Left) {
							grab.set(None);
							return;
						}
						let top = event.position.y - track.origin.y - distance;
						scroll.set_offset(point(scroll.offset().x, thumb.offset_at(top)));
						app.stop_propagation();
						win.refresh();
					}
				});

				// -- End drag
				win.on_mouse_event(move |_: &MouseUpEvent, phase: DispatchPhase, _, _| {
					if phase.capture() {
						grab.set(None);
					}
				});
			},
		)
		// -- Layout
		.absolute()
		.top_0()
		.right_0()
		.bottom_0()
		.w(Self::WIDTH)
	}
}

/// Empty scroll state.
impl Default for VerticalScrollbar {
	fn default() -> Self {
		Self {
			scroll: ScrollHandle::new(),
			grab: Rc::default(),
		}
	}
}

// region:    --- Support

/// Vertical thumb geometry, relative to the top of the track.
#[derive(Clone, Copy)]
struct ScrollThumb {
	top: Pixels,
	length: Pixels,
	travel: Pixels,
	max_scroll: Pixels,
}

/// Constructors
impl ScrollThumb {
	/// Returns `None` when the content fits in the viewport.
	fn new(track: Pixels, viewport: Pixels, content: Pixels, offset: Pixels) -> Option<Self> {
		let max_scroll = content - viewport;
		if viewport <= px(0.) || max_scroll <= px(0.) || track <= px(0.) {
			return None;
		}
		let length = (track * (viewport / content)).max(SCROLLBAR_THUMB_MIN_LENGTH.min(track / 2.));
		let travel = track - length;
		if travel <= px(0.) {
			return None;
		}
		let top = travel * (-offset / max_scroll).clamp(0., 1.);
		Some(Self {
			top,
			length,
			travel,
			max_scroll,
		})
	}

	fn from_scroll(track: Bounds<Pixels>, scroll: &ScrollHandle) -> Option<Self> {
		let viewport = scroll.bounds();
		let first = scroll.bounds_for_item(0)?;
		let last = scroll.bounds_for_item(scroll.children_count().checked_sub(1)?)?;
		// Child bounds exclude the scroll offset, so the gap above the first child is the container padding.
		let padding = first.top() - viewport.top();
		let content = last.bottom() - first.top() + padding * 2.;
		Self::new(track.size.height, viewport.size.height, content, scroll.offset().y)
	}
}

/// Scroll position.
impl ScrollThumb {
	/// Scroll offset that places the top of the thumb at `top`, zero or negative as GPUI expects.
	fn offset_at(&self, top: Pixels) -> Pixels {
		self.max_scroll * -(top / self.travel).clamp(0., 1.)
	}
}

// endregion: --- Support

// region:    --- Tests

#[cfg(test)]
mod tests {
	type Result<T> = core::result::Result<T, Box<dyn std::error::Error>>;

	use super::*;

	#[test]
	fn test_gui_comp_vertical_scrollbar_scroll_thumb() -> Result<()> {
		// -- Setup & Fixtures
		let height = px(100.);

		// -- Exec
		let fits = ScrollThumb::new(height, height, height, px(0.));
		let thumb = ScrollThumb::new(height, height, px(400.), px(-150.)).ok_or("should have a thumb")?;

		// -- Check
		assert!(fits.is_none());
		assert_eq!(thumb.length, px(25.));
		assert_eq!(thumb.top, px(37.5));
		assert_eq!(thumb.offset_at(thumb.top), px(-150.));
		assert_eq!(thumb.offset_at(px(500.)), px(-300.));
		Ok(())
	}

	#[test]
	fn test_gui_comp_vertical_scrollbar_scroll_thumb_short_viewport() -> Result<()> {
		// -- Setup & Fixtures
		let height = px(20.);

		// -- Exec
		let thumb = ScrollThumb::new(height, height, px(100.), px(-80.)).ok_or("should have a thumb")?;

		// -- Check
		assert_eq!(thumb.length, px(10.));
		assert_eq!(thumb.top, px(10.));
		assert_eq!(thumb.offset_at(thumb.top), px(-80.));
		Ok(())
	}
}

// endregion: --- Tests
