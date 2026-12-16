use crate::r#match::ball::events::{BallEvent, BallEventDispatcher};
use crate::r#match::player::events::{PlayerEvent, PlayerEventDispatcher};
use crate::r#match::{MatchContext, MatchField, ResultMatchPositionData};
use std::vec::Drain;

pub enum Event {
    BallEvent(BallEvent),
    PlayerEvent(PlayerEvent),
}

/// The event payload is stored out of line, including during dispatch.
pub const INLINE_EVENT_CAP: usize = 0;
pub const DISPATCH_REMAINING_INLINE_CAP: usize = 0;

/// State results are returned by value millions of times per match.
/// Keep the empty case to a Vec header and retain the tick buffer on drain.
#[derive(Default)]
pub struct EventCollection {
    events: Vec<Event>,
}

pub type EventDrain<'a> = Drain<'a, Event>;

impl EventCollection {
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(cap: usize) -> Self {
        Self {
            events: Vec::with_capacity(cap),
        }
    }

    #[inline]
    pub fn with_event(event: Event) -> Self {
        Self {
            events: vec![event],
        }
    }

    #[inline]
    pub fn add(&mut self, event: Event) {
        self.events.push(event);
    }

    #[inline]
    pub fn add_ball_event(&mut self, event: BallEvent) {
        self.add(Event::BallEvent(event))
    }

    #[inline]
    pub fn add_player_event(&mut self, event: PlayerEvent) {
        self.add(Event::PlayerEvent(event))
    }

    pub fn add_range<I: IntoIterator<Item = Event>>(&mut self, events: I) {
        self.events.extend(events);
    }

    pub fn add_from_collection(&mut self, events: EventCollection) {
        if self.events.capacity() == 0 {
            self.events = events.events;
        } else {
            self.events.extend(events.events);
        }
    }

    #[inline]
    pub fn has_events(&self) -> bool {
        !self.events.is_empty()
    }

    #[inline]
    pub fn clear(&mut self) {
        self.events.clear();
    }

    #[inline]
    pub fn drain(&mut self) -> EventDrain<'_> {
        self.events.drain(..)
    }
}

pub struct EventDispatcher;

impl EventDispatcher {
    pub fn dispatch(
        events: &mut EventCollection,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
        process_remaining_events: bool,
    ) {
        Self::dispatch_iter(
            events.drain(),
            field,
            context,
            match_data,
            process_remaining_events,
        );
    }

    fn dispatch_iter(
        events: impl Iterator<Item = Event>,
        field: &mut MatchField,
        context: &mut MatchContext,
        match_data: &mut ResultMatchPositionData,
        process_remaining_events: bool,
    ) {
        let mut remaining_events: EventCollection = EventCollection::new();

        for event in events {
            match event {
                Event::BallEvent(ball_event) => {
                    if context.logging_enabled {
                        match ball_event {
                            BallEvent::TakeMe(_) => {}
                            _ => match_data.add_match_event(
                                context.total_match_time,
                                "ball",
                                format!("{:?}", ball_event),
                            ),
                        }
                    }

                    if process_remaining_events {
                        BallEventDispatcher::dispatch(
                            ball_event,
                            field,
                            context,
                            &mut remaining_events,
                        );
                    } else {
                        // Depth-2 dispatch intentionally DROPS follow-up
                        // events (matching the old "compute the Vec, don't
                        // add it" behaviour) — hand the dispatcher a
                        // throwaway sink.
                        let mut sink = EventCollection::new();
                        BallEventDispatcher::dispatch(ball_event, field, context, &mut sink);
                    }
                }
                Event::PlayerEvent(player_event) => {
                    // ⚠ **The console line is NOT written here.**
                    //
                    // It used to be — at EMISSION, before any handler had
                    // looked at the event — so a pass the engine went on
                    // to refuse still printed in the replay viewer's
                    // console as `Player: PassTo(...)`. For a defect
                    // reported as "I see a ball pass event when the ball
                    // is flying", the console was corroborating an event
                    // that never happened.
                    //
                    // `PlayerEventDispatcher::dispatch` writes it instead,
                    // after the handler has run and with the outcome. A
                    // pass in the console is now a pass that was struck.
                    let player_remaining_events =
                        PlayerEventDispatcher::dispatch(player_event, field, context, match_data);

                    if process_remaining_events && !player_remaining_events.is_empty() {
                        remaining_events.add_range(player_remaining_events);
                    }
                }
            }
        }

        if process_remaining_events && remaining_events.has_events() {
            Self::dispatch_iter(remaining_events.drain(), field, context, match_data, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BallEvent, Event, EventCollection};

    #[test]
    fn merging_and_draining_preserve_event_order_and_tick_storage() {
        let claimed = |id| Event::BallEvent(BallEvent::Claimed(id));
        let mut tick = EventCollection::with_capacity(8);
        let capacity = tick.events.capacity();
        tick.add(claimed(1));
        let mut changes = EventCollection::with_event(claimed(2));
        changes.add_range([claimed(3), claimed(4)]);
        tick.add_from_collection(changes);
        let ids: Vec<_> = tick
            .drain()
            .map(|event| match event {
                Event::BallEvent(BallEvent::Claimed(id)) => id,
                _ => panic!("unexpected event"),
            })
            .collect();
        assert_eq!(ids, [1, 2, 3, 4]);
        assert!(!tick.has_events());
        tick.add_range([claimed(5), claimed(6)]);
        assert!(matches!(
            tick.drain().next(),
            Some(Event::BallEvent(BallEvent::Claimed(5)))
        ));
        assert!(!tick.has_events());
        assert_eq!(tick.events.capacity(), capacity);

        let mut empty = EventCollection::new();
        empty.add_from_collection(EventCollection::with_event(claimed(7)));
        assert!(empty.has_events());
        empty.clear();
        assert!(!empty.has_events());
    }
}
