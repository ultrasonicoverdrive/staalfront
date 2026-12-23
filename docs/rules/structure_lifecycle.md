# One structure, from ghost to gone (WP0.105)

One table for the whole life of a structure a player builds. It adds no rule: each row points at the file and code that
hold the rule. Placement is [`buildings.md`](buildings.md), going up is [`construction.md`](construction.md), the money is
[`economy.md`](economy.md) ("Paying while building"), repair and sale are [`repair_sell.md`](repair_sell.md). A structure
placed with `PlaceStructure` (missions, scenarios, start states) starts complete and skips the first rows.

Paths: `sf_sim` files are in `crates/sf_sim/src/`, game files in `crates/sf_game/src/`. Announcements are made in a match
only (`announcements.md`).

| State | Trigger | Result | Feedback to the player |
|---|---|---|---|
| build mode (game only) | a structure chosen on the sidebar (`runner.rs:2239`, `build_mode.rs:146-154`) or with the build key (`build_mode.rs:126-132`) | A ghost under the cursor. Its verdict per cell is the sim's own (`World::preview_placement`, `placement.rs:254`). | Ghost tints green, red, amber; the exit cell of a factory (`placement_view.rs:1-25`). |
| build mode | right click (`runner.rs:2110-2112`) or the sidebar's put-away (`runner.rs:2246`) | Mode off, nothing sent. Esc does **not** end it; Esc opens the menu (`menus.md`). | The ghost is gone. |
| build mode | left click (`runner.rs:2113-2117`, `build_mode.rs:201-205`) | `BuildStructure` sent. The mode stays on. | See the next two rows. |
| none to under construction | `BuildStructure` accepted (`placement.rs:474-481`) | Placed at once: the cells are taken, `build_left` is the build ticks, full hit points (`construction.md`). Accepted with no credits at all (`economy.md`, "Paying while building"). | `Building` (`announce.rs:309-312,352`); the stage model and the progress bar (`construction.md`, "The picture"). |
| none | `BuildStructure` refused, 13 reasons (`PlacementError`, `placement.rs:45-72`; recorded at `:487-494`) | Nothing placed. | The reason in words in the notice strip (`runner.rs:2136-2156`, `placement_view.rs:224-242`); `CannotDeploy` in a match (`runner.rs:2129-2135`). |
| under construction | a tick that power allows and that is paid (`construction.rs:137-150`) | `build_left` goes down by 1. | The bar rises; the stage model changes at its thresholds. |
| under construction, stalled | the owner cannot pay the tick (`construction.rs:143-149`) | Waits, nothing paid; tries every tick. With too little for several, the lower slot is paid first (`economy.md`, "Paying while building"). | Sidebar word "no credits" on the item (`sidebar.rs:551-553`); `InsufficientFunds` when the wait starts (`announce.rs:282-284`). |
| under construction, slowed | power shortage (`construction.rs:137-142`) | Advances on `speed` of every thousand ticks; nothing is paid on the others. | `LowPower` when the shortage starts. |
| under construction | the player wants to cancel | **Not possible.** Repair and Sell are refused `UnderConstruction` (`repair.rs:328-330`; `construction.md`, "Not done"). No refund path. WP6.12 will change this. | None. The repair and sell modes offer nothing on it (`repair_mode.rs:76-82`: NoGo cursor). |
| under construction, at zero hit points | shot down | With destruction settings (the game): removed, rubble, no completion, no refund (`construction.md`, "Hurt and destroyed"; `economy.md:697-699`). Without them (older scenarios): it stays as a wreck and never completes (`construction.rs:131-135`). | `StructureLost` (`announce.rs:388-413`). |
| under construction to standing | `build_left` reaches 0 (`construction.rs:150-158`) | It stands: counts for power, prerequisites, the build radius and storage. A refinery puts its free harvester in its own queue (`production.rs:894-901`). | `StructureReady` (`announce.rs:313-316,350`); `NewOptions` when the sidebar offers a kind for the first time. |
| standing to repairing | `Repair { on: true }`, hurt, not already repairing (`repair.rs:340-355`) | Gains `hp_per_tick` 1 per tick and pays per tick (`repair.rs:433-464`; `assets/config/repair.ron:10,15`). A structure without a price (the construction centre) repairs for free. | `Repairing` (`announce.rs:371-374`); the repair sign (`repair_view.rs:82-98`). |
| repairing, waiting | the owner cannot pay the tick (`repair.rs:453-458`) | The flag stays; no hit points, nothing paid. | The sign in its warning colours (`repair_view.rs:91`). No announcement (`announcements.md`, "Not done and gaps"). |
| repairing, slowed | power shortage (`repair.rs:442-445`) | Gains only on the ticks power allows. | `LowPower` when the shortage starts. |
| repairing to standing | full hit points, `Repair { on: false }`, no longer standing, or `Sell` (`repair.rs:356-361,368,437-439,461-463`) | The flag is cleared. | The sign is gone. |
| standing to selling | `Sell` (`repair.rs:365-373`) | Counts as gone at once: no prerequisite, no anchor, no storage, builds and fires nothing; power from the next count. Selling the construction centre defeats the owner in that tick (`selling_the_construction_centre_defeats_the_player_at_once`, `crates/sf_sim/tests/outcome.rs:641`). | `StructureSold` (`announce.rs:367-370`); the sale bar (`repair_view.rs:99`). |
| selling | any `Repair` or `Sell` (`repair.rs:331-333`) | Refused `BeingSold`. **A sale cannot be cancelled** (`repair_sell.md`, "Not done"). | None in the sim; the modes offer nothing on it (`repair_mode.rs:76-82`). |
| selling to gone | `sell_ticks` 100 pass (`repair.rs:419-423`; `repair.ron:18`) | Removed with `World::despawn`: cells free, no wreck, no death. Refund = price x 500 thousandths x hit points / maximum, into the store whatever its capacity (`repair.rs:177-182,467-486`; `repair.ron:22`). | The credits rise. No announcement and no `StructureLost` (a sale is no death, `announcements.md`). |
| selling to gone | destroyed during the sale (`repair.rs:22`) | Removed; no refund. | `StructureLost`. |
| standing to gone | destroyed | Removed; no refund. A factory's queue is lost with it (`production.md`, "States"). | `StructureLost`. |

## Gaps

* A structure under construction cannot be cancelled and gives nothing back; with no income, money put into it is lost
  for good. WP6.12 will add a cancel with a refund of what was paid.
* A sale cannot be cancelled.
* A repair that waits for money has no announcement, only the sign's colour.
