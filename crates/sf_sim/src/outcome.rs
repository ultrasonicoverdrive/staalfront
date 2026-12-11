//! The outcome of a match (WP7.6, `docs/rules/match.md`): who is defeated and who wins.
//!
//! A world given match rules ([`World::with_match`]) knows which players take part. At the end of a
//! tick, after the dead have been removed ([`World::reap`]), it asks of each of them one question:
//! does this player still own **a standing construction centre** (a structure whose building function
//! is [`BuildingFunction::Anchor`])? A player for whom the answer is no is **defeated**, at that tick,
//! for good. When all but one of the players are defeated the last one **wins**, at that tick, for
//! good. When the last players fall in the same tick nobody wins: the match is a **draw**. Once the
//! result is decided nothing in this module changes any more, whatever happens in the world
//! afterwards (a defeated player's harvester may still be driving).
//!
//! **What counts.** Only a construction centre that stands ([`World::stands`]: complete, not being
//! sold, with hit points left). One under construction is not yet something to lose, and one being
//! sold is gone from the first tick of the sale (`docs/rules/repair_sell.md`), so selling the
//! construction centre defeats the player at once. Every other structure, every unit (armed or not),
//! a crate, an ore field and a neutral object count for nobody. (The rule before WP7.7 was "a standing
//! structure or an armed unit"; it is not kept anywhere, there is no flag. Tijmen, 08-11-2026: hunting
//! the last unit was tedious.) The match file refuses a player that never has a construction centre
//! (`sf_data::match_def`), and [`World::with_match`] refuses a building table without a kind of that
//! function.
//!
//! **The match begins** at the first check at which every player owns a standing construction centre.
//! Until then nobody can be defeated: the starting objects of a match enter the world through
//! commands, and a world whose second player appears a few ticks later must not end in its first
//! tick. A world in which some player never owns one has no result.
//!
//! **Cost.** The question is asked only after something changed the answer (the `dirty` flag, set by
//! [`World::despawn`], the one place an entity leaves, and by the start of a sale) and, before the
//! match began, at every tick. The scan walks the slots in ascending order and stops as soon as every
//! player still in the match has been found once, so a tick without a removal costs one flag test.
//! Only those two events can change the answer once the match began: a construction centre that stops
//! standing is removed by the same tick (destruction is required of a world with match rules) or starts
//! its sale, and a building table never changes.
//!
//! **Goals (WP10.1b, `docs/rules/mission.md`).** The rule above is the default goal of every player:
//! defeat `[NoStanding(Anchor)]`, victory `[LastInMatch]`. A player may be given other goals
//! ([`MatchRules::with_goals`]): it is defeated when **any** defeat goal holds and wins when **all** its
//! victory goals hold (an empty list never decides). When every player has the default goals the old
//! code path (`decide`) runs and the goals are not hashed, so a default world's checksum is the one
//! from before WP10.1b; otherwise `decide_goals` runs and the goals are in section `Z` and the rules
//! digest, in canonical (sorted) form.
//!
//! **Verdicts (WP10.2d, `docs/rules/triggers.md`).** The trigger actions `Win(p)` and `Lose(p)` reach
//! the outcome as [`Ruling`]s, handed over by the trigger stage in file order just before the check
//! of the same step. A tick with a ruling forces the check. `Lose(p)`: `p` is defeated in this tick.
//! `Win(p)`: every other player not yet defeated is defeated in this tick, and `p` wins (even if its
//! own victory goals do not hold: the trigger says so). The rulings and the goals of the tick are
//! then decided together, by the same code (`decide` or `decide_goals`), so a `Lose` and a goal
//! defeat of the other player in one tick is a draw, two `Win`s for different players are a draw, a
//! `Won` result still has every other player defeated, and each player gets one defeat tick. A
//! ruling for a player that is already defeated does nothing. The result of the tick does not depend
//! on the order of the rulings (they only add to a set of players defeated in this tick). The list is
//! scratch: emptied by every check, so it never lives longer than one step; not hashed, not saved.
//!
//! **Order and determinism.** Players are kept ascending. The scan reads the columns in slot order and
//! writes one flag per player; nothing depends on the order the entities were made in. Integers only.

use sf_math::hash::Fnv1a64;

use crate::buildings::BuildingFunction;
use crate::entities::NO_DEF;
use crate::ids::{Kind, PlayerId, Tick};
use crate::world::World;

/// The most players a match can have.
pub const MAX_MATCH_PLAYERS: usize = 8;

/// Written first into the hash of the section; bump when the layout changes.
const SECTION_TAG: &[u8] = b"sf_sim/outcome/v1";

/// Which players take part in the match, and the goals of each (WP10.1b).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MatchRules {
    players: Vec<PlayerId>,
    /// The goals of `players[p]` at `goals[p]`; [`Goals::default`] unless set.
    goals: Vec<Goals>,
}

/// One thing a goal asks about a player (WP10.1b, `docs/rules/mission.md`). Every goal that asks
/// about structures asks about the player's **own** structures, in a victory list too.
///
/// The derived `Ord` (used to keep goal lists sorted) orders `NoStanding` by the position of the
/// function in the enum [`BuildingFunction`], while the hash writes its `number()`. So reordering
/// `BuildingFunction` moves goal hashes. Kept as it is: another sort would move the `goal_roles` pin.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Goal {
    /// The player owns no standing structure with this building function.
    NoStanding(BuildingFunction),
    /// The player owns no standing structure of any of these kinds (sorted, without doubles).
    NoStandingKinds(Vec<Kind>),
    /// The player owns no standing structure and no armed unit.
    NothingLeft,
    /// Every other player is defeated. A victory goal only.
    LastInMatch,
}

/// A player's goals: defeated when **any** defeat goal holds; won when **all** victory goals hold and
/// there is at least one. Both lists are kept sorted and without doubles, so their order in a file
/// never reaches the hash.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Goals {
    defeat: Vec<Goal>,
    victory: Vec<Goal>,
}

impl Default for Goals {
    /// Today's rule (WP7.7): defeated without a standing construction centre, won as the last one left.
    fn default() -> Goals {
        Goals {
            defeat: vec![Goal::NoStanding(BuildingFunction::Anchor)],
            victory: vec![Goal::LastInMatch],
        }
    }
}

impl Goals {
    /// The goals in canonical form. Refused: `LastInMatch` among the defeat goals (it would defeat the
    /// winner), or `NoStandingKinds` without kinds.
    pub fn new(defeat: &[Goal], victory: &[Goal]) -> Result<Goals, MatchError> {
        fn canon(list: &[Goal]) -> Result<Vec<Goal>, MatchError> {
            let mut out = Vec::with_capacity(list.len());
            for g in list {
                out.push(match g {
                    Goal::NoStandingKinds(kinds) => {
                        let mut k = kinds.clone();
                        k.sort_unstable();
                        k.dedup();
                        if k.is_empty() {
                            return Err(MatchError::Goal);
                        }
                        Goal::NoStandingKinds(k)
                    }
                    other => other.clone(),
                });
            }
            out.sort();
            out.dedup();
            Ok(out)
        }
        if defeat.contains(&Goal::LastInMatch) {
            return Err(MatchError::Goal);
        }
        Ok(Goals {
            defeat: canon(defeat)?,
            victory: canon(victory)?,
        })
    }

    /// Whether these are [`Goals::default`] (compared without building one: it is asked at every
    /// checksum and every check of a world with match rules).
    pub fn is_default(&self) -> bool {
        matches!(
            self.defeat.as_slice(),
            [Goal::NoStanding(BuildingFunction::Anchor)]
        ) && matches!(self.victory.as_slice(), [Goal::LastInMatch])
    }

    /// The defeat goals, sorted.
    pub fn defeat(&self) -> &[Goal] {
        &self.defeat
    }

    /// The victory goals, sorted.
    pub fn victory(&self) -> &[Goal] {
        &self.victory
    }

    /// Both lists, each as its length and its goals in canonical order.
    fn write(&self, h: &mut Fnv1a64) {
        for list in [&self.defeat, &self.victory] {
            h.write_u64(list.len() as u64);
            for g in list {
                match g {
                    Goal::NoStanding(f) => {
                        h.write_u8(0);
                        h.write_u8(f.number());
                    }
                    Goal::NoStandingKinds(kinds) => {
                        h.write_u8(1);
                        h.write_u64(kinds.len() as u64);
                        for k in kinds {
                            h.write_bytes(&k.0.to_le_bytes());
                        }
                    }
                    Goal::NothingLeft => h.write_u8(2),
                    Goal::LastInMatch => h.write_u8(3),
                }
            }
        }
    }
}

/// Why match rules were refused.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum MatchError {
    /// Fewer than two players, or more than [`MAX_MATCH_PLAYERS`].
    PlayerCount,
    /// A player is listed twice.
    Duplicate(PlayerId),
    /// Goals for a player that does not take part.
    NotAPlayer(PlayerId),
    /// `LastInMatch` as a defeat goal, or `NoStandingKinds` without kinds.
    Goal,
}

impl MatchRules {
    /// The players taking part, in any order; at least two and at most [`MAX_MATCH_PLAYERS`], each once.
    pub fn new(players: &[PlayerId]) -> Result<MatchRules, MatchError> {
        if !(2..=MAX_MATCH_PLAYERS).contains(&players.len()) {
            return Err(MatchError::PlayerCount);
        }
        let mut sorted = players.to_vec();
        sorted.sort_unstable();
        if let Some(pair) = sorted.windows(2).find(|w| w[0] == w[1]) {
            return Err(MatchError::Duplicate(pair[0]));
        }
        let goals = vec![Goals::default(); sorted.len()];
        Ok(MatchRules {
            players: sorted,
            goals,
        })
    }

    /// The same rules with `goals` for `player` (WP10.1b). Refused for a player that does not take part.
    pub fn with_goals(mut self, player: PlayerId, goals: Goals) -> Result<MatchRules, MatchError> {
        let p = self
            .players
            .binary_search(&player)
            .map_err(|_| MatchError::NotAPlayer(player))?;
        self.goals[p] = goals;
        Ok(self)
    }

    /// The players taking part, ascending.
    pub fn players(&self) -> &[PlayerId] {
        &self.players
    }

    /// The goals of `player`; `None` for a player that does not take part.
    pub fn goals(&self, player: PlayerId) -> Option<&Goals> {
        let p = self.players.binary_search(&player).ok()?;
        Some(&self.goals[p])
    }

    /// Whether every player has the default goals: the rules of WP7.7, decided by the old code path
    /// and hashed exactly as before WP10.1b.
    pub fn default_goals(&self) -> bool {
        self.goals.iter().all(Goals::is_default)
    }

    /// The goals, only when some are not the default (so a default world hashes as before WP10.1b):
    /// a tag, then each player's goals in player order.
    fn write_goals(&self, h: &mut Fnv1a64) {
        if self.default_goals() {
            return;
        }
        h.write_bytes(b"goals");
        for g in &self.goals {
            g.write(h);
        }
    }
}

/// How a decided match ended.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// All the other players were defeated; this one won.
    Won(PlayerId),
    /// The last players were defeated in the same tick: nobody won.
    Draw,
}

/// The decided result of a match.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct MatchResult {
    /// The tick in which the match was decided: the tick of the last defeat.
    pub tick: Tick,
    /// Who won, or a draw.
    pub verdict: Verdict,
}

/// A verdict handed over by a trigger action (WP10.2d); see the module text.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Ruling {
    /// `Win(p)`.
    Win(PlayerId),
    /// `Lose(p)`.
    Lose(PlayerId),
}

/// What the rulings of one tick make of each player (indices into the player list).
#[derive(Default)]
struct Forced {
    /// Defeated in this tick by a ruling.
    falls: [bool; MAX_MATCH_PLAYERS],
    /// Named by a `Win` and not itself defeated before: wins unless it falls too.
    wins: [bool; MAX_MATCH_PLAYERS],
}

/// The state of the outcome: the rules, whether the match began, the defeats and the result.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Outcome {
    pub(crate) rules: MatchRules,
    /// Whether every player owned something that counts at some check.
    pub(crate) begun: bool,
    /// An entity left the world since the last check. Not state between steps (a step ends with
    /// the flag clear), so it is not hashed.
    pub(crate) dirty: bool,
    /// The defeats in the order they happened: ascending tick, ascending player within a tick.
    pub(crate) defeats: Vec<(PlayerId, Tick)>,
    pub(crate) result: Option<MatchResult>,
    /// The verdicts the trigger stage handed over in this step (WP10.2d), in file order. Scratch:
    /// empty between steps (every check takes them), not hashed, not saved.
    pub(crate) rulings: Vec<Ruling>,
}

impl Outcome {
    pub(crate) fn new(rules: MatchRules) -> Outcome {
        Outcome {
            rules,
            begun: false,
            dirty: false,
            defeats: Vec::new(),
            result: None,
            rulings: Vec::new(),
        }
    }

    /// What the rulings of this tick do, as a set of players (see the module text). A ruling for a
    /// player already defeated, or one that does not take part, does nothing.
    fn forced(&self, rulings: &[Ruling]) -> Forced {
        let players = &self.rules.players;
        let open = |p: PlayerId| {
            players
                .binary_search(&p)
                .ok()
                .filter(|_| !self.defeats.iter().any(|d| d.0 == p))
        };
        let mut f = Forced::default();
        for r in rulings {
            match *r {
                Ruling::Lose(p) => {
                    if let Some(i) = open(p) {
                        f.falls[i] = true;
                    }
                }
                Ruling::Win(p) => {
                    if let Some(i) = open(p) {
                        f.wins[i] = true;
                        for (q, &other) in players.iter().enumerate() {
                            if q != i && open(other).is_some() {
                                f.falls[q] = true;
                            }
                        }
                    }
                }
            }
        }
        f
    }

    /// The match rules for the rules digest (WP13.1c-3a): the number of players, then each,
    /// ascending. Destructured without `..`: a new rule fails to compile until it is hashed.
    pub(crate) fn write_rules(&self, h: &mut Fnv1a64) {
        let MatchRules { players, goals: _ } = &self.rules;
        h.write_u64(players.len() as u64);
        for p in players {
            h.write_u8(p.0);
        }
        // The goals (WP10.1b): only when not the default, so a default world's digest is as before.
        self.rules.write_goals(h);
    }

    pub(crate) fn write_hash(&self, h: &mut Fnv1a64) {
        h.write_bytes(SECTION_TAG);
        h.write_u64(self.rules.players.len() as u64);
        for p in &self.rules.players {
            h.write_u8(p.0);
        }
        self.rules.write_goals(h);
        h.write_u8(u8::from(self.begun));
        h.write_u64(self.defeats.len() as u64);
        for &(p, t) in &self.defeats {
            h.write_u8(p.0);
            h.write_u64(t.0);
        }
        match self.result {
            None => h.write_u8(0),
            Some(MatchResult {
                tick,
                verdict: Verdict::Won(p),
            }) => {
                h.write_u8(1);
                h.write_u64(tick.0);
                h.write_u8(p.0);
            }
            Some(MatchResult {
                tick,
                verdict: Verdict::Draw,
            }) => {
                h.write_u8(2);
                h.write_u64(tick.0);
            }
        }
    }
}

impl World {
    /// The same world with match rules (WP7.6): the players taking part, and with them the rule that
    /// decides who is defeated and who wins ([`crate::outcome`]). Give it last, after the unit table,
    /// the weapon table and the destruction settings (a world in which nothing is destroyed or
    /// nothing is armed has no match to decide): [`ConfigError::Match`] after the world has started,
    /// twice, without those, without a building table that has a construction centre (the kind of
    /// function [`BuildingFunction::Anchor`]: the default goals ask for one; WP10.1b keeps the
    /// requirement also when no player's goals need it), after the trigger rules (WP10.2a: they come
    /// after the match rules), or for a player list [`MatchRules::new`] refuses.
    pub fn with_match(mut self, rules: MatchRules) -> Result<World, crate::world::ConfigError> {
        if self.tick != Tick::ZERO
            || self.entities.len() != 0
            || !self.queue.is_empty()
            || self.outcome.is_some()
            || self.triggers.is_some()
            || self.units.is_empty()
            || self.arsenal.is_empty()
            || self.destruction.config.is_none()
            || !self
                .buildings
                .iter()
                .any(|b| b.function == BuildingFunction::Anchor)
        {
            return Err(crate::world::ConfigError::Match);
        }
        self.outcome = Some(Box::new(Outcome::new(rules)));
        Ok(self)
    }

    /// The players taking part in the match; empty in a world without match rules.
    pub fn match_players(&self) -> &[PlayerId] {
        self.outcome.as_ref().map_or(&[], |o| o.rules.players())
    }

    /// Whether the match has begun: every player owned something that counts at some check.
    pub fn match_begun(&self) -> bool {
        self.outcome.as_ref().is_some_and(|o| o.begun)
    }

    /// The tick in which `player` was defeated; `None` if not (yet) or not taking part.
    pub fn defeat_tick(&self, player: PlayerId) -> Option<Tick> {
        self.outcome
            .as_ref()?
            .defeats
            .iter()
            .find(|d| d.0 == player)
            .map(|d| d.1)
    }

    /// The defeats so far, in the order they happened.
    pub fn defeats(&self) -> &[(PlayerId, Tick)] {
        self.outcome.as_ref().map_or(&[], |o| &o.defeats)
    }

    /// The result, once decided; `None` before, and in a world without match rules.
    pub fn match_result(&self) -> Option<MatchResult> {
        self.outcome.as_ref()?.result
    }

    /// Whether the entity in slot `i` keeps its owner in the match: a construction centre (a structure
    /// of the building function [`BuildingFunction::Anchor`]) that stands.
    fn keeps_in_match(&self, i: usize) -> bool {
        self.buildings
            .get(self.entities.kind[i])
            .is_some_and(|b| b.function == BuildingFunction::Anchor)
            && self.is_standing(i)
    }

    /// The end of a tick (WP7.6): decides defeats and the win. A world without match rules pays one test
    /// of an `Option` here (the work is in a function of its own, so that this one stays small in the
    /// middle of `World::step`).
    #[inline]
    pub(crate) fn evaluate_match(&mut self, tick: Tick) {
        if self.outcome.is_some() {
            self.evaluate_match_rules(tick);
        }
    }

    /// The end of a tick in a world that has match rules: looks again if something was removed (or the
    /// match has not begun), otherwise only clears the flag.
    #[inline(never)]
    fn evaluate_match_rules(&mut self, tick: Tick) {
        let Some(mut outcome) = self.outcome.take() else {
            return;
        };
        // The verdicts of the trigger stage are for this check only: taken here, whatever happens.
        let rulings = std::mem::take(&mut outcome.rulings);
        if outcome.result.is_none() && (outcome.dirty || !outcome.begun || !rulings.is_empty()) {
            outcome.dirty = false;
            // Rulings only exist once the match has begun (the stage does not run before).
            let forced = outcome.forced(&rulings);
            if outcome.rules.default_goals() {
                self.decide(&mut outcome, tick, &forced);
            } else {
                self.decide_goals(&mut outcome, tick, &forced);
            }
        }
        outcome.dirty = false;
        self.outcome = Some(outcome);
    }

    fn decide(&self, outcome: &mut Outcome, tick: Tick, forced: &Forced) {
        let players = &outcome.rules.players;
        // Who still owns something that counts: a flag per player, set while walking the slots
        // in ascending order, which stops once every player in the match has been seen.
        let mut found = [false; MAX_MATCH_PLAYERS];
        let mut wanted = players.len();
        for p in 0..players.len() {
            if outcome.defeats.iter().any(|d| d.0 == players[p]) {
                // A defeated player is not looked for.
                found[p] = true;
                wanted -= 1;
            }
        }
        let mut seen = 0;
        if wanted > 0 {
            'slots: for i in 0..self.entities.len() {
                if !self.entities.alive[i] || self.entities.def[i] == NO_DEF {
                    continue;
                }
                let Ok(p) = players.binary_search(&self.entities.owner[i]) else {
                    continue;
                };
                if !found[p] && self.keeps_in_match(i) {
                    found[p] = true;
                    seen += 1;
                    if seen == wanted {
                        break 'slots;
                    }
                }
            }
        }
        if !outcome.begun {
            // The match begins when every player owns something that counts, all at once.
            if seen == wanted {
                outcome.begun = true;
            } else {
                return;
            }
        }
        let mut remaining = 0;
        let mut last = None;
        for (p, &player) in players.iter().enumerate() {
            let defeated_before = outcome.defeats.iter().any(|d| d.0 == player);
            if defeated_before {
                continue;
            }
            if found[p] && !forced.falls[p] {
                remaining += 1;
                last = Some(player);
            } else {
                outcome.defeats.push((player, tick));
            }
        }
        match (remaining, last) {
            (1, Some(winner)) => {
                outcome.result = Some(MatchResult {
                    tick,
                    verdict: Verdict::Won(winner),
                });
            }
            (0, _) => {
                outcome.result = Some(MatchResult {
                    tick,
                    verdict: Verdict::Draw,
                });
            }
            _ => {}
        }
    }

    /// Whether the entity in slot `i` answers `q` with yes for its owner (WP10.1b).
    fn answers(&self, i: usize, q: &Question<'_>) -> bool {
        let structure = self.stats_at(i).is_some_and(|s| s.footprint.is_some());
        match q {
            Question::Function(f) => {
                structure
                    && self
                        .buildings
                        .get(self.entities.kind[i])
                        .is_some_and(|b| b.function == *f)
                    && self.is_standing(i)
            }
            Question::Kinds(kinds) => {
                structure
                    && kinds.binary_search(&self.entities.kind[i]).is_ok()
                    && self.is_standing(i)
            }
            Question::Anything => {
                if structure {
                    self.is_standing(i)
                } else {
                    self.arsenal.is_armed(self.entities.def[i])
                }
            }
        }
    }

    /// Whether `player` owns anything that counts for [`Goal::NothingLeft`] (WP10.2b, the trigger
    /// event `AllDestroyed`): a structure that stands or an armed unit. The same question, answered
    /// by the same [`World::answers`], as the goal's own scan in `decide_goals`.
    pub(crate) fn owns_anything(&self, player: PlayerId) -> bool {
        (0..self.entities.len()).any(|i| {
            self.entities.alive[i]
                && self.entities.def[i] != NO_DEF
                && self.entities.owner[i] == player
                && self.answers(i, &Question::Anything)
        })
    }

    /// `decide` for rules with goals that are not all the default (WP10.1b, `docs/rules/mission.md`).
    /// Every goal but `LastInMatch` is "the player owns no X": the scan asks, per player still in the
    /// match, each distinct X its goals name, in ascending slot order, and stops once every such
    /// question was answered yes (an answer can only turn from no to yes while scanning, so the early
    /// exit holds per player per question). Then: defeats (any defeat goal), the start of the match
    /// (no player defeated by its goals), the winners (all victory goals, at least one) and the draw
    /// rule (nobody left, or two or more winners in the same tick).
    fn decide_goals(&self, outcome: &mut Outcome, tick: Tick, forced: &Forced) {
        let players = &outcome.rules.players;
        let goals = &outcome.rules.goals;
        let n = players.len();
        let mut defeated_before = [false; MAX_MATCH_PLAYERS];
        for (p, player) in players.iter().enumerate() {
            defeated_before[p] = outcome.defeats.iter().any(|d| d.0 == *player);
        }
        // The questions of each player still in, in goal order (defeat, then victory), without
        // doubles, in one list: player `p`'s are `asks[start[p]..start[p + 1]]`, each with its answer.
        let mut asks: Vec<(Question<'_>, bool)> = Vec::new();
        let mut start = [0usize; MAX_MATCH_PLAYERS + 1];
        for (p, g) in goals.iter().enumerate() {
            start[p] = asks.len();
            if !defeated_before[p] {
                for goal in g.defeat.iter().chain(g.victory.iter()) {
                    if let Some(q) = Question::of(goal)
                        && !asks[start[p]..].iter().any(|a| a.0 == q)
                    {
                        asks.push((q, false));
                    }
                }
            }
        }
        start[n] = asks.len();
        let wanted = asks.len();
        let mut seen = 0;
        if wanted > 0 {
            'slots: for i in 0..self.entities.len() {
                if !self.entities.alive[i] || self.entities.def[i] == NO_DEF {
                    continue;
                }
                let Ok(p) = players.binary_search(&self.entities.owner[i]) else {
                    continue;
                };
                for a in &mut asks[start[p]..start[p + 1]] {
                    if !a.1 && self.answers(i, &a.0) {
                        a.1 = true;
                        seen += 1;
                        if seen == wanted {
                            break 'slots;
                        }
                    }
                }
            }
        }
        // "The player owns no X" holds when the question was not answered yes.
        let holds_own = |p: usize, goal: &Goal| -> bool {
            match Question::of(goal) {
                Some(q) => asks[start[p]..start[p + 1]]
                    .iter()
                    .find(|a| a.0 == q)
                    .is_some_and(|a| !a.1),
                None => false,
            }
        };
        let mut falls = [false; MAX_MATCH_PLAYERS];
        for p in 0..n {
            falls[p] = !defeated_before[p]
                && (forced.falls[p] || goals[p].defeat.iter().any(|g| holds_own(p, g)));
        }
        if !outcome.begun {
            // The match begins at the first check at which no player is defeated by its goals.
            if falls.iter().any(|&f| f) {
                return;
            }
            outcome.begun = true;
        }
        for p in 0..n {
            if falls[p] {
                outcome.defeats.push((players[p], tick));
            }
        }
        let mut out = [true; MAX_MATCH_PLAYERS];
        for p in 0..n {
            out[p] = defeated_before[p] || falls[p];
        }
        let remaining = out[..n].iter().filter(|&&o| !o).count();
        if remaining == 0 {
            outcome.result = Some(MatchResult {
                tick,
                verdict: Verdict::Draw,
            });
            return;
        }
        let mut winners = (0..n).filter(|&p| {
            !out[p]
                && (forced.wins[p]
                    || (!goals[p].victory.is_empty()
                        && goals[p].victory.iter().all(|g| match g {
                            Goal::LastInMatch => (0..n).all(|o| o == p || out[o]),
                            other => holds_own(p, other),
                        })))
        });
        match (winners.next(), winners.next()) {
            (Some(w), None) => {
                outcome.result = Some(MatchResult {
                    tick,
                    verdict: Verdict::Won(players[w]),
                });
            }
            (Some(_), Some(_)) => {
                // Two goals reached in the same tick: nobody wins, as when the last fall together.
                outcome.result = Some(MatchResult {
                    tick,
                    verdict: Verdict::Draw,
                });
            }
            _ => {}
        }
    }
}

/// What a goal asks the scan: does the player own a standing X? (`LastInMatch` asks nothing.)
#[derive(PartialEq, Eq, Debug)]
enum Question<'a> {
    Function(BuildingFunction),
    Kinds(&'a [Kind]),
    Anything,
}

impl<'a> Question<'a> {
    fn of(goal: &'a Goal) -> Option<Question<'a>> {
        match goal {
            Goal::NoStanding(f) => Some(Question::Function(*f)),
            Goal::NoStandingKinds(k) => Some(Question::Kinds(k)),
            Goal::NothingLeft => Some(Question::Anything),
            Goal::LastInMatch => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes `write_goals` writes, as literals: the tag, then per player each list as its length and
    /// its goals, a goal as its tag (0 `NoStanding`, 1 `NoStandingKinds`, 2 `NothingLeft`, 3
    /// `LastInMatch`), a function as its permanent number, kinds as their count and each little-endian.
    #[test]
    fn the_goal_bytes_are_pinned() {
        let rules = MatchRules::new(&[PlayerId(0), PlayerId(1)])
            .unwrap()
            .with_goals(
                PlayerId(1),
                Goals::new(
                    &[
                        Goal::NothingLeft,
                        Goal::NoStandingKinds(vec![Kind(0x0302), Kind(5)]),
                        Goal::NoStanding(BuildingFunction::PowerPlant),
                    ],
                    &[Goal::LastInMatch],
                )
                .unwrap(),
            )
            .unwrap();
        let mut got = Fnv1a64::new();
        rules.write_goals(&mut got);
        let mut want = Fnv1a64::new();
        want.write_bytes(b"goals");
        // Player 0, the default: [NoStanding(Anchor)], [LastInMatch].
        want.write_u64(1);
        want.write_u8(0);
        want.write_u8(1);
        want.write_u64(1);
        want.write_u8(3);
        // Player 1: defeat sorted as NoStanding(PowerPlant), NoStandingKinds([5, 0x0302]), NothingLeft.
        want.write_u64(3);
        want.write_u8(0);
        want.write_u8(2);
        want.write_u8(1);
        want.write_u64(2);
        want.write_bytes(&[5, 0]);
        want.write_bytes(&[2, 3]);
        want.write_u8(2);
        want.write_u64(1);
        want.write_u8(3);
        assert_eq!(got.finish(), want.finish());
        // The default writes nothing at all.
        let mut empty = Fnv1a64::new();
        MatchRules::new(&[PlayerId(0), PlayerId(1)])
            .unwrap()
            .write_goals(&mut empty);
        assert_eq!(empty.finish(), Fnv1a64::new().finish());
    }

    /// The canonical order of a list: by variant (`NoStanding`, `NoStandingKinds`, `NothingLeft`,
    /// `LastInMatch`), then by function or kinds.
    #[test]
    fn the_sort_order_of_a_goal_list_is_pinned() {
        let g = Goals::new(
            &[],
            &[
                Goal::LastInMatch,
                Goal::NothingLeft,
                Goal::NoStandingKinds(vec![Kind(9)]),
                Goal::NoStandingKinds(vec![Kind(2), Kind(1)]),
                Goal::NoStanding(BuildingFunction::Radar),
                Goal::NoStanding(BuildingFunction::Anchor),
            ],
        )
        .unwrap();
        assert_eq!(
            g.victory(),
            &[
                Goal::NoStanding(BuildingFunction::Anchor),
                Goal::NoStanding(BuildingFunction::Radar),
                Goal::NoStandingKinds(vec![Kind(1), Kind(2)]),
                Goal::NoStandingKinds(vec![Kind(9)]),
                Goal::NothingLeft,
                Goal::LastInMatch,
            ]
        );
    }
}
