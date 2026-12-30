//! A state-only timer that notifies its owning GPUI entity when its duration
//! elapses. Dropping it cancels the pending notification.

#![allow(dead_code, reason = "Available for future views that need a cancellable timer")]

use gpui::{Context, Task};
use std::time::{Duration, Instant};

pub(in crate::gui) struct Timer {
	deadline: Instant,
	_task: Task<()>,
}

/// Construction.
impl Timer {
	pub(in crate::gui) fn new<T: 'static>(duration: Duration, cx: &mut Context<T>) -> Self {
		let deadline = Instant::now() + duration;
		let wait = cx.background_executor().timer(duration);
		let task = cx.spawn(async move |owner, cx| {
			wait.await;
			let _ = owner.update(cx, |_, cx| cx.notify());
		});

		Self { deadline, _task: task }
	}
}

/// Elapsed state.
impl Timer {
	pub(in crate::gui) fn is_elapsed(&self) -> bool {
		Instant::now() >= self.deadline
	}
}
