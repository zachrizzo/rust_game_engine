//! Change detection via ticks.

use std::ops::{Deref, DerefMut};

/// A monotonically increasing tick counter used for change detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Tick(pub u32);

impl Tick {
    pub const MAX: Tick = Tick(u32::MAX);

    #[inline]
    pub fn new(tick: u32) -> Self {
        Self(tick)
    }

    #[inline]
    pub fn get(self) -> u32 {
        self.0
    }

    /// Returns true if this tick is newer than `last_run` relative to `this_run`.
    #[inline]
    pub fn is_newer_than(self, last_run: Tick, this_run: Tick) -> bool {
        let dominated_by_this_run = self.0.wrapping_sub(this_run.0) > u32::MAX / 2;
        let after_last_run = self.0.wrapping_sub(last_run.0) <= u32::MAX / 2 && self != last_run;
        dominated_by_this_run && after_last_run
    }
}

/// Tracks when a component was added and last changed.
#[derive(Debug, Clone, Copy)]
pub struct ComponentTicks {
    pub added: Tick,
    pub changed: Tick,
}

impl ComponentTicks {
    #[inline]
    pub fn new(change_tick: Tick) -> Self {
        Self {
            added: change_tick,
            changed: change_tick,
        }
    }

    #[inline]
    pub fn is_added(&self, last_run: Tick, this_run: Tick) -> bool {
        self.added.is_newer_than(last_run, this_run)
    }

    #[inline]
    pub fn is_changed(&self, last_run: Tick, this_run: Tick) -> bool {
        self.changed.is_newer_than(last_run, this_run)
    }

    #[inline]
    pub fn set_changed(&mut self, change_tick: Tick) {
        self.changed = change_tick;
    }
}

/// Immutable reference wrapper with change detection metadata.
pub struct Ref<'a, T: ?Sized> {
    pub(crate) value: &'a T,
    pub(crate) ticks: &'a ComponentTicks,
    pub(crate) last_run: Tick,
    pub(crate) this_run: Tick,
}

impl<'a, T: ?Sized> Ref<'a, T> {
    pub fn new(value: &'a T, ticks: &'a ComponentTicks, last_run: Tick, this_run: Tick) -> Self {
        Self {
            value,
            ticks,
            last_run,
            this_run,
        }
    }

    #[inline]
    pub fn is_added(&self) -> bool {
        self.ticks.is_added(self.last_run, self.this_run)
    }

    #[inline]
    pub fn is_changed(&self) -> bool {
        self.ticks.is_changed(self.last_run, self.this_run)
    }
}

impl<T: ?Sized> Deref for Ref<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        self.value
    }
}

/// Mutable reference wrapper with change detection.
pub struct Mut<'a, T: ?Sized> {
    pub(crate) value: &'a mut T,
    pub(crate) ticks: &'a mut ComponentTicks,
    pub(crate) last_run: Tick,
    pub(crate) this_run: Tick,
}

impl<'a, T: ?Sized> Mut<'a, T> {
    pub fn new(
        value: &'a mut T,
        ticks: &'a mut ComponentTicks,
        last_run: Tick,
        this_run: Tick,
    ) -> Self {
        Self {
            value,
            ticks,
            last_run,
            this_run,
        }
    }

    #[inline]
    pub fn is_added(&self) -> bool {
        self.ticks.is_added(self.last_run, self.this_run)
    }

    #[inline]
    pub fn is_changed(&self) -> bool {
        self.ticks.is_changed(self.last_run, self.this_run)
    }
}

impl<T: ?Sized> Deref for Mut<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        self.value
    }
}

impl<T: ?Sized> DerefMut for Mut<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        self.ticks.changed = self.this_run;
        self.value
    }
}
