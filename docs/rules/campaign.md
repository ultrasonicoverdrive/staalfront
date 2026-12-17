# The campaign file (WP10.5a)

A campaign is a **linear list of missions** with their briefings, what each one unlocks and the story
interludes. Code: `crates/sf_data/src/campaign.rs` (`Campaign`, `roster_after`). Shipped file:
`assets/campaigns/f1.ron` (Meridian Compact). Tests: `crates/sf_data/tests/campaign.rs`.

**Where the line falls.** WP10.5a is the data side only, in `sf_data`: the format, the loader, the checks and
`roster_after`. The campaign menu, the progress save, the briefing playback and playing the missions in order are
**WP10.5b**. Choices between branches are not in v1 (an unknown field such as `choices` is refused); a campaign
is a list in the order it is played, and a `choices` field may come later.

## The format

`Campaign { id, faction, title, start_roster, missions, interludes }` (RON, `deny_unknown_fields`, no floats).

* `faction`: `Meridian` or `Veyran`; its number (1, 2) is the digit in the mission ids.
* `missions`: in play order. Per mission: `id`, `title`, `mission`, `briefing`, `unlocks`, `planned_unlocks`,
  `full_roster`.
  * `id` is `F<faction>-M<nn>`, unique, and runs `M01, M02, ...` in file order (ten for `f1`).
  * `mission: None` means "not yet playable". `Some(path)` is relative to the root, must start with `assets/`,
    must exist and must load with `MissionDef::from_ron` (`mission.rs` is untouched). Today no F1 mission has a
    mission file, so every entry of `f1.ron` is `None`.
  * `briefing`: the Fountain script, relative to the root (`content/briefings/F1-M01.fountain`).
  * `unlocks`: kinds that become buildable after winning the mission. Each must exist in `unit_defs.ron` and be
    open to the campaign's faction.
  * `planned_unlocks`: names `content/campaign.md` gives that have **no definition yet**. Not checked against the
    definitions, never part of a roster, and not allowed to be also in `unlocks`.
  * `full_roster`: after winning it every kind of the faction is buildable ("full roster", F1-M10). A flag, not a
    list.
* `interludes`: `title`, exactly one of `after` / `before` (a mission id), optional `script` (a path, checked to
  exist when set). None of the three F1 interludes has a script yet.
* `start_roster`: the kinds buildable in the first mission before any unlock.

Paths are relative to a root the caller passes to `Campaign::check(defs, root)`; no absolute path is in the
code. `Campaign::from_ron` checks what the file says by itself (shape, ids and their order, doubles, empty names,
interlude targets, path shapes: no `..`, no leading `/`); `check` checks it against the world (kinds against the
unit definitions and the faction, briefing and script files, mission files through the mission loader). Every
check has its own message and its own test.

## `roster_after`

`roster_after(&campaign, &defs, index) -> Vec<String>`: the kinds buildable in the mission at `index` (0 is the
first): the start roster plus every unlock of the missions **before** `index`, sorted, without doubles. If a mission
before `index` has `full_roster`, every kind in `defs` open to the campaign's faction (neutral roles and the other
faction's roles are not in it). An index past the last mission is the roster after the whole campaign. It takes
`defs` because the full roster cannot be known without them.

## The start roster of F1 (a choice, not from campaign.md)

`construction_center`, `refinery`, `harvester`, `rifleman`: the base, the economy basics the first mission
teaches ("basic construction, infantry control and harvesting") and the basic infantry. `power_plant` and
`barracks` are the unlocks of F1-M01 itself, as `campaign.md` says.

## Unlocks of F1 (from the "Teaches / new unlocks" column)

M01 power_plant, barracks; M02 engineer, scout; M03 repair_truck; M04 defence_tower; M05 decoy_emplacement;
M06 amphibious_transport; M07 sniper; M08 heavy_tank, radar; M09 siege_artillery, advanced_defences; M10 full
roster.

## Not yet in the game

**None.** Every name in the F1 column of `campaign.md` exists in `assets/config/unit_defs.ron` today (including
`decoy_emplacement`, `amphibious_transport` and `sniper`), so every `planned_unlocks` list in `f1.ron` is empty.
The field exists for a name that has no definition when a campaign is written (and is tested with one).
That a kind has a definition does not mean the game can build it yet (the tech tree and production are other
rules); this file only names it.

## Not done

The game side (WP10.5b), choices between branches, the Veyran campaign file (`f2.ron`), the interlude scripts,
and the mission files themselves (WP10.1 format, authored per mission).
