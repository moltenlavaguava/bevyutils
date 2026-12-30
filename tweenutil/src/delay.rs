use std::{any::TypeId, time::Duration};

use bevy::{ecs::change_detection::MutUntyped, prelude::*};
use bevy_tweening::{Sequence, TotalDuration, TweenState, Tweenable};

/// Delay tween from the bevy_tweening crate
/// TODO: add license if this actually goes anywhere
/// A time delay that doesn't animate anything.
///
/// This is generally useful for combining with other tweenables into sequences
/// and tracks, for example to delay the start of a tween in a track relative to
/// another track. The `menu` example (`examples/menu.rs`) uses this technique
/// to delay the animation of its buttons.
#[derive(Debug, Clone)]
pub struct ClonableDelay {
    timer: Timer,
}

impl ClonableDelay {
    /// Chain another [`Tweenable`] after this tween, making a [`Sequence`] with
    /// the two.
    #[must_use]
    pub fn then(self, tween: impl Tweenable + 'static) -> Sequence {
        Sequence::with_capacity(2).then(self).then(tween)
    }

    /// Create a new [`Delay`] with a given duration.
    ///
    /// # Panics
    ///
    /// Panics if the duration is zero.
    #[must_use]
    pub fn new(duration: Duration) -> Self {
        assert!(!duration.is_zero());
        Self {
            timer: Timer::new(duration, TimerMode::Once),
        }
    }

    /// Check if the delay completed.
    pub fn is_completed(&self) -> bool {
        self.timer.is_finished()
    }

    /// Get the current tweenable state.
    pub fn state(&self) -> TweenState {
        if self.is_completed() {
            TweenState::Completed
        } else {
            TweenState::Active
        }
    }
}

impl Tweenable for ClonableDelay {
    fn cycle_duration(&self) -> Duration {
        self.timer.duration()
    }

    fn total_duration(&self) -> TotalDuration {
        TotalDuration::Finite(self.cycle_duration())
    }

    fn set_elapsed(&mut self, elapsed: Duration) {
        // need to reset() to clear is_finished() unfortunately
        self.timer.reset();
        self.timer.set_elapsed(elapsed);
        // set_elapsed() does not update finished() etc. which we rely on
        self.timer.tick(Duration::ZERO);
    }

    fn elapsed(&self) -> Duration {
        self.timer.elapsed()
    }

    fn step(
        &mut self,
        _tween_id: Entity,
        delta: Duration,
        _target: MutUntyped,
        _target_type_id: &TypeId,
        _notify_completed: &mut dyn FnMut(),
    ) -> (TweenState, bool) {
        self.timer.tick(delta);

        let state = self.state();

        // // If completed this frame, notify the user
        // if (state == TweenState::Completed) && !was_completed {
        //     if self.send_completed_events {
        //         let event = CycleCompletedEvent {
        //             id: tween_id,
        //             entity,
        //             progress,
        //         };

        //         // send regular event
        //         events.send(event);

        //         // trigger all entity-scoped observers
        //         //commands.trigger_targets(event, entity);
        //     }
        //     if let Some(system_id) = &self.system_id {
        //         commands.run_system(*system_id);
        //     }
        // }

        (state, false)
    }

    fn rewind(&mut self) {
        self.timer.reset();
    }

    fn target_type_id(&self) -> Option<TypeId> {
        None
    }
}
