# The campaign file (WP10.5a)

A campaign is a **linear list of missions** with their briefings, what each one unlocks and the story
interludes. Code: `crates/sf_data/src/campaign.rs` (`Campaign`, `roster_for`). Shipped file:
`assets/campaigns/f1.ron` (Meridian Compact). Tests: `crates/sf_data/tests/campaign.rs`.

**Where the line falls.** WP10.5a is the data side only, in `sf_data`: the format, the loader, the checks and
`roster_for`. The campaign menu, the progress save, the briefing playback and playing the missions in order are
**WP10.5b**; the screen, the progress and the result are built in WP12.8-6 (`docs/rules/menus.md` "The campaign"), the
briefing is a later package. Choices between branches are not in v1 (an unknown field such as `choices` is refused); a campaign
is a list in the order it is played, and a `choices` field may come later.

## The format

`Campaign { id, faction, title, start_roster, missions, interludes }` (RON, `deny_unknown_fields`, no floats).

* `faction`: `Meridian` or `Veyran`; its number (1, 2) is the digit in the mission ids.
* `missions`: in play order. Per mission: `id`, `title`, `place`, `about`, `mission`, `briefing`, `unlocks`, `planned_unlocks`,
  `full_roster`.
  * `id` is `F<faction>-M<nn>`, unique, and runs `M01, M02, ...` in file order (ten for `f1`).
  * `place` and `about` (WP12.8-6): where the mission is (at most 40 characters) and one line of what it is about (at
    most 100), for the campaign screen. Required, one line each, in our own words from `content/missions/`.
  * `mission: None` means "not yet playable". `Some(path)` is relative to the root, must start with `assets/`,
    must exist and must load with `MissionDef::from_ron` (`mission.rs` is untouched). The file
    of mission `nn` is `assets/missions/f1_mnn.ron`; a test holds the two together (a file that is there must be named, a
    file that is not there cannot be).
  * `briefing`: the Fountain script, relative to the root (`content/briefings/F1-M01.fountain`).
  * `unlocks`: kinds that become buildable **during** the mission (and stay so). Each must exist in `unit_defs.ron`
    and be open to the campaign's faction.
  * `planned_unlocks`: names the unlock table gives that have **no definition yet**. Not checked against the
    definitions, never part of a roster, and not allowed to be also in `unlocks`.
  * `full_roster`: from this mission on every kind of the faction is buildable ("full roster", F1-M10). A flag, not a
    list.
* `interludes`: `title`, exactly one of `after` / `before` (a mission id), optional `script` (a path, checked to
  exist when set). Several interludes at one mission play in file order. None of the three F1 interludes has a script yet.
* `start_roster`: the kinds buildable before any mission's unlocks.

Paths are relative to a root the caller passes to `Campaign::check(defs, root)`; no absolute path is in the
code. `Campaign::from_ron` checks what the file says by itself (shape, ids and their order, doubles, empty names,
interlude targets, path shapes: no `..` anywhere in the path, also inside a name such as `a..b.ron`, no leading `/`); `check` checks it against the world (kinds against the
unit definitions and the faction, briefing and script files, mission files through the mission loader). Every
check has its own message and its own test.

## The unlock source (decision 17-12-2026)

The canonical unlock table is **`content/units.md`, "Tech tree per campaign (cumulative)"** (canonical per
`content/STATUS.md`). Its rule: *unlocks listed for a mission apply during that mission.* The "Teaches / new
unlocks" column of `content/campaign.md` is a teaching summary and is not the source (the first version of this
file took it from there and was wrong). `assets/campaigns/f1.ron` is the machine form of the F1 column,
pinned against it by `tests/campaign.rs`, which also checks it against `UNLOCKED_AFTER` in
`tests/buildings.rs` (every structure at exactly that mission, none before M10 that is not in it) and that every
kind's `requires` are in the roster of the same mission.

## `roster_for`

`roster_for(&campaign, &defs, index) -> Vec<String>`: the kinds the player may build **during** the mission at
`index` (0 is the first): the start roster plus the unlocks of the missions `0..=index`, sorted, without doubles.
If one of those missions has `full_roster`, every kind in `defs` open to the campaign's faction (neutral roles and
the other faction's roles are not in it). An index past the last mission is the roster of the whole campaign. It
takes `defs` because the full roster cannot be known without them.

## F1 data

`start_roster` is only `construction_center` (the base structure): the row of M01 already holds the rest.
Unlocks: M01 power_plant, barracks, refinery, rifleman, harvester; M02 engineer, scout; M03 vehicle_factory,
light_tank, rocket_trooper, repair_truck, light_transport; M04 defence_tower; M05 decoy_emplacement; M06
amphibious_transport, shipyard; M07 sniper; M08 heavy_tank, radar; M09 siege_artillery, advanced_defences; M10
full roster. (Radar stays locked in M07 and enemy objects grant no unlocks, as the table says.)

## Not yet in the game

**None.** Every name in the F1 column exists in `assets/config/unit_defs.ron` today, so every `planned_unlocks`
list in `f1.ron` is empty. The field exists for a name that has no definition when a campaign is written (and is
tested with one). That a kind has a definition does not mean the game can build it yet; this file only names it.

## Not done

The briefing before a mission (the rest of WP10.5b), choices between branches, the Veyran campaign file (`f2.ron`), the interlude scripts,
and the mission files themselves (WP10.1 format, authored per mission).

## Briefing playback (WP12.8-7)

* A mission of `assets/campaigns/f1.ron` may name a `scene` (a cutscene RON under `assets/`). Starting the mission
  from the campaign screen or with "Continue" plays it first; "Try again" (a restart) does not.
* While it plays the mission is not loaded and the sim is held, so no tick of the mission runs.
* Space, Esc or a left click starts the mission at once; Enter goes to the next picture; P pauses; the fullscreen
  key (F11 or Alt+Enter, which does not go to the next picture) and resizing work. At its end the mission starts by
  itself. The game goes on starting behind the briefing (sound and ground); `--briefing` closes the start menu.
* Voices follow the voice and master volume; the music plays at `music_under_voices` (0.25) of its own setting.
  Both numbers' file: `assets/config/briefing.ron`.
* A scene that cannot be read, or names a file that is missing, is skipped with a warning.
* `--briefing F1-M01` starts a mission with its briefing; with `--shots <dir>` it writes the pictures and exits.
