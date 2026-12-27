//! A refused queue command (WP11.2e, `docs/rules/announcements.md`): queue full, nothing to cancel. The
//! words are `production_look.ron`, the signal is the announcement `announce.refused`. Presentation only.

use sf_data::production_look::RefusedLook;
use sf_sim::{Command, EntityId, PlayerId, ProductionError, ProductionRejection};

use crate::announce::{Announcement, Announcer};
use crate::sim_snapshot::SimSnapshot;

/// The command that takes the last item out of the queue of `factory`; `None` when there is nothing in it.
pub fn cancel_last(snap: &SimSnapshot, factory: EntityId) -> Option<Command> {
    let last = snap.factory_of(factory)?.queue.len().checked_sub(1)?;
    Some(Command::CancelUnit {
        factory,
        index: u8::try_from(last).unwrap_or(u8::MAX),
    })
}

/// The refusal that stands in the notice strip.
#[derive(Clone, Debug, Default)]
pub struct QueueNotice {
    /// How many refusals of the sim have been looked at.
    seen: u64,
    now: Option<(ProductionError, u64)>,
}

impl QueueNotice {
    /// Says `reason` when it is one of the two this covers; `announcer` is `None` outside a match.
    pub fn say(&mut self, reason: ProductionError, now_ms: u64, announcer: Option<&mut Announcer>) {
        if !matches!(
            reason,
            ProductionError::QueueFull | ProductionError::NothingToCancel
        ) {
            return;
        }
        self.now = Some((reason, now_ms));
        if let Some(a) = announcer {
            a.raise_live(Announcement::Refused, now_ms);
        }
    }

    /// Looks at the refusals of the sim (`SimHandle::rejected_production`: how many in all and the last
    /// ones) and says each new one of `local`.
    pub fn take(
        &mut self,
        total: u64,
        last: &[ProductionRejection],
        local: PlayerId,
        now_ms: u64,
        mut announcer: Option<&mut Announcer>,
    ) {
        let new = usize::try_from(total.saturating_sub(self.seen))
            .unwrap_or(usize::MAX)
            .min(last.len());
        self.seen = total;
        for r in last[last.len() - new..]
            .iter()
            .filter(|r| r.player == local)
        {
            self.say(r.reason, now_ms, announcer.as_deref_mut());
        }
    }

    /// The line that stands at `now_ms`.
    pub fn line(&self, now_ms: u64, words: &RefusedLook) -> Option<String> {
        let (reason, at) = self.now?;
        if now_ms.saturating_sub(at) >= u64::from(words.show_ms) {
            return None;
        }
        Some(match reason {
            ProductionError::QueueFull => words.queue_full.clone(),
            _ => words.nothing_to_cancel.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::announce::{Facts, Mute};
    use sf_audio::AudioConfig;
    use sf_data::production_look::ProductionLook;
    use sf_sim::Tick;

    fn rejection(player: PlayerId, reason: ProductionError) -> ProductionRejection {
        ProductionRejection {
            tick: Tick(1),
            player,
            reason,
        }
    }

    fn settled() -> Announcer {
        let mut a = Announcer::new(AudioConfig::embedded().announce);
        a.reset_loaded();
        a.observe(Facts::default(), 0);
        a.observe(
            Facts {
                tick: 1,
                ..Facts::default()
            },
            0,
        );
        a
    }

    #[test]
    fn a_refusal_of_the_local_player_shows_its_line_and_raises_the_signal() {
        let words = ProductionLook::embedded().refused;
        let (me, other) = (PlayerId(0), PlayerId(1));
        let mut a = settled();
        let mut n = QueueNotice::default();
        let log = [
            rejection(other, ProductionError::QueueFull),
            rejection(me, ProductionError::NotStanding),
        ];
        n.take(2, &log, me, 1000, Some(&mut a));
        assert_eq!(n.line(1000, &words), None, "not mine, or not of this WP");
        assert!(a.take_raised().is_empty());

        let log = [rejection(me, ProductionError::QueueFull)];
        n.take(3, &log, me, 2000, Some(&mut a));
        assert_eq!(n.line(5999, &words), Some("Queue full".to_owned()));
        assert_eq!(n.line(6000, &words), None);
        assert_eq!(a.take_raised(), [Announcement::Refused]);
        a.speak(2000, &mut Mute);

        // Seen once: the same log again says nothing.
        n.take(3, &log, me, 9000, Some(&mut a));
        assert_eq!(n.line(9000, &words), None);
        assert!(a.take_raised().is_empty());

        n.say(ProductionError::NothingToCancel, 10_000, None);
        assert_eq!(n.line(10_000, &words), Some("Nothing to cancel".to_owned()));
    }

    #[test]
    fn cancel_last_needs_something_in_the_queue() {
        let snap = SimSnapshot::blank();
        assert_eq!(cancel_last(&snap, EntityId::new(1, 0)), None);
    }
}
