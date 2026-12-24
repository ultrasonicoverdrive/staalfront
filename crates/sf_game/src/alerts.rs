//! The alert at the top left of the HUD (WP11.17m-2, `docs/rules/hud.md`, "Alerts"): one line, for some
//! seconds, when something of the player's is hit or runs out. The events are the announcer's
//! ([`crate::announce`]), so what is heard and what is read is one thing; the words and the time are
//! `hud.ron`. Presentation only.

use sf_data::hud_look::AlertWords;

use crate::announce::Announcement;

/// The words of `a` and how much it matters (more goes before less); `None` = it is not shown.
pub fn alert_of(a: Announcement, words: &AlertWords) -> Option<(u8, &str)> {
    match a {
        Announcement::BaseUnderAttack => Some((3, &words.base_attacked)),
        Announcement::HarvesterUnderAttack => Some((3, &words.harvester_attacked)),
        Announcement::StructureLost => Some((3, &words.structure_lost)),
        Announcement::LowPower => Some((2, &words.low_power)),
        Announcement::InsufficientFunds => Some((1, &words.no_credits)),
        Announcement::StorageFull => Some((1, &words.storage_full)),
        _ => None,
    }
}

/// The alert that stands now.
#[derive(Clone, Debug, Default)]
pub struct AlertBoard {
    now: Option<(Announcement, u64)>,
}

impl AlertBoard {
    /// Takes what was raised at `now_ms`, in order. One alert stands at a time: a new one takes the place
    /// of one that matters no more than it does; one that matters less is let go.
    pub fn take(&mut self, raised: &[Announcement], now_ms: u64, show_ms: u16, words: &AlertWords) {
        self.expire(now_ms);
        for &a in raised {
            let Some((rank, _)) = alert_of(a, words) else {
                continue;
            };
            let standing = self.now.and_then(|(n, _)| alert_of(n, words));
            if standing.is_none_or(|(r, _)| r <= rank) {
                self.now = Some((a, now_ms + u64::from(show_ms)));
            }
        }
    }

    fn expire(&mut self, now_ms: u64) {
        self.now = self.now.filter(|(_, until)| *until > now_ms);
    }

    /// The line that stands at `now_ms`.
    pub fn line(&mut self, now_ms: u64, words: &AlertWords) -> Option<String> {
        self.expire(now_ms);
        let (a, _) = self.now?;
        alert_of(a, words).map(|(_, text)| text.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Announcement as A;

    #[test]
    fn one_alert_stands_for_its_time_and_the_weightier_one_stays() {
        let words = &crate::hud_layout::shipped_look().words.alerts;
        let mut board = AlertBoard::default();
        board.take(&[A::UnitReady], 0, 5000, words);
        assert_eq!(board.line(0, words), None, "a unit that is ready");
        board.take(&[A::LowPower], 1000, 5000, words);
        assert_eq!(board.line(5999, words), Some(words.low_power.clone()));
        assert_eq!(board.line(6000, words), None, "it goes after its time");
        board.take(&[A::BaseUnderAttack], 10_000, 5000, words);
        board.take(&[A::InsufficientFunds], 11_000, 5000, words);
        assert_eq!(board.line(11_000, words), Some(words.base_attacked.clone()));
        board.take(&[A::HarvesterUnderAttack], 12_000, 5000, words);
        let harvester = Some(words.harvester_attacked.clone());
        assert_eq!(board.line(16_999, words), harvester, "its own five seconds");
        assert_eq!(board.line(17_000, words), None);
    }

    /// Six of the announcer's events are shown, each with its own words; the others are only heard.
    #[test]
    fn the_events_that_are_shown_have_their_own_words() {
        let words = &crate::hud_layout::shipped_look().words.alerts;
        let shown: Vec<_> = A::ALL
            .into_iter()
            .filter_map(|a| alert_of(a, words).map(|(_, text)| (a, text)))
            .collect();
        for (a, text) in [
            (A::BaseUnderAttack, "Base under attack"),
            (A::HarvesterUnderAttack, "Harvester under attack"),
            (A::StructureLost, "Structure lost"),
            (A::LowPower, "Low power"),
            (A::InsufficientFunds, "Not enough credits"),
            (A::StorageFull, "Ore storage full"),
        ] {
            assert!(shown.contains(&(a, text)), "{a:?}: {shown:?}");
        }
        assert_eq!(shown.len(), 6, "{shown:?}");
    }

    /// Without sound the alerts still come, once for each event and not again inside the repeat gap: what is
    /// raised is handed on whether it is heard or not.
    #[test]
    fn an_alert_comes_without_sound_too() {
        use crate::announce::{Announcer, Mute};
        use sf_audio::AudioConfig;
        let look = crate::hud_layout::shipped_look();
        let words = &look.words.alerts;
        let mut announcer = Announcer::new(AudioConfig::embedded().announce);
        let mut board = AlertBoard::default();
        assert!(announcer.raise(A::BaseUnderAttack, 1000));
        let raised = announcer.take_raised();
        assert_eq!(raised, [A::BaseUnderAttack]);
        board.take(&raised, 1000, look.alert_ms, words);
        announcer.speak(1000, &mut Mute);
        assert_eq!(board.line(1000, words), Some(words.base_attacked.clone()));
        assert!(announcer.take_raised().is_empty(), "handed on once");
        assert!(
            !announcer.raise(A::BaseUnderAttack, 1100),
            "the same attack"
        );
        assert!(announcer.take_raised().is_empty());
        // The runner takes what was raised before it asks whether there is sound.
        let src = include_str!("runner.rs").replace("\r\n", "\n");
        let taken = src.find("self.announcer.take_raised();").expect("taken");
        let sound = src[taken..].find("match &mut self.audio {").expect("sound");
        assert!(src[taken..taken + sound].contains("self.alerts"));
    }
}
