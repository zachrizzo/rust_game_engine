//! Event system: `Events<T>`, `EventReader<T>`, `EventWriter<T>`.

use std::marker::PhantomData;

/// Storage for events of type T, double-buffered for frame-based consumption.
pub struct Events<T> {
    /// Events from the current frame.
    current: Vec<T>,
    /// Events from the previous frame (drained each update).
    previous: Vec<T>,
    /// Total event count ever (used for reader cursors).
    event_count: usize,
}

impl<T> Events<T> {
    pub fn new() -> Self {
        Self {
            current: Vec::new(),
            previous: Vec::new(),
            event_count: 0,
        }
    }

    /// Sends (pushes) an event.
    pub fn send(&mut self, event: T) {
        self.current.push(event);
        self.event_count += 1;
    }

    /// Swaps buffers: previous is cleared, current becomes previous.
    /// Call this once per frame/tick.
    pub fn update(&mut self) {
        self.previous.clear();
        std::mem::swap(&mut self.current, &mut self.previous);
    }

    /// Drains all events from both buffers (previous first, then current).
    pub fn drain(&mut self) -> impl Iterator<Item = T> + '_ {
        self.previous.drain(..).chain(self.current.drain(..))
    }

    /// Returns an iterator over events from both buffers.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.previous.iter().chain(self.current.iter())
    }

    /// Total events ever sent (monotonic counter for cursor tracking).
    pub fn event_count(&self) -> usize {
        self.event_count
    }

    /// Number of events currently available to read.
    pub fn len(&self) -> usize {
        self.previous.len() + self.current.len()
    }

    pub fn is_empty(&self) -> bool {
        self.previous.is_empty() && self.current.is_empty()
    }

    /// Clears all events.
    pub fn clear(&mut self) {
        self.current.clear();
        self.previous.clear();
    }
}

impl<T> Default for Events<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Reads events of type T, tracking a cursor so events are only read once per reader.
pub struct EventReader<T> {
    last_event_count: usize,
    _marker: PhantomData<fn() -> T>,
}

impl<T> EventReader<T> {
    pub fn new() -> Self {
        Self {
            last_event_count: 0,
            _marker: PhantomData,
        }
    }

    /// Reads new events since the last time this reader was used.
    /// Returns an iterator over new event references.
    pub fn read<'a>(&mut self, events: &'a Events<T>) -> impl Iterator<Item = &'a T> {
        let total = events.event_count();
        let available = events.len();
        // How many events existed when we last read.
        let skip = if total >= self.last_event_count {
            let new_count = total - self.last_event_count;
            if new_count > available {
                0 // We missed some events.
            } else {
                available - new_count
            }
        } else {
            0
        };
        self.last_event_count = total;
        events.iter().skip(skip)
    }

    /// Returns true if there are events this reader hasn't seen yet.
    pub fn has_events(&self, events: &Events<T>) -> bool {
        events.event_count() > self.last_event_count
    }
}

impl<T> Default for EventReader<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Writes events of type T.
pub struct EventWriter<'a, T> {
    events: &'a mut Events<T>,
}

impl<'a, T> EventWriter<'a, T> {
    pub fn new(events: &'a mut Events<T>) -> Self {
        Self { events }
    }

    /// Sends an event.
    pub fn send(&mut self, event: T) {
        self.events.send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_events_send_and_read() {
        let mut events = Events::<u32>::new();
        events.send(1);
        events.send(2);

        let mut reader = EventReader::new();
        let read: Vec<_> = reader.read(&events).copied().collect();
        assert_eq!(read, vec![1, 2]);

        // Second read should yield nothing.
        let read: Vec<_> = reader.read(&events).copied().collect();
        assert_eq!(read, Vec::<u32>::new());

        // Send more and update.
        events.send(3);
        events.update();
        events.send(4);

        let read: Vec<_> = reader.read(&events).copied().collect();
        assert_eq!(read, vec![3, 4]);
    }

    #[test]
    fn test_events_update_double_buffer() {
        let mut events = Events::<&str>::new();
        events.send("a");
        events.update(); // "a" moves to previous
        events.send("b"); // "b" is in current

        let all: Vec<_> = events.iter().collect();
        assert_eq!(all, vec![&"a", &"b"]);

        events.update(); // "a" cleared, "b" moves to previous
        let all: Vec<_> = events.iter().collect();
        assert_eq!(all, vec![&"b"]);

        events.update(); // "b" cleared
        assert!(events.is_empty());
    }
}
