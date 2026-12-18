# PR #267 `wp/11.17a-ui-skin` (head fa05b6cd): outcome check and fix build plan

Read-only sweep, 18-12-2026. Base of the branch b07b36fa; the join is now da9b4450. Nothing was built or run
with cargo; evidence is the diff, the branch files, the committed pictures, `gh`, and `pick_tests.py --check`
run on an exported copy of the branch tree. Line numbers are those of the branch head.

## 1. Verdict in short

The theme, the materials, the state marks, the floor and the atlas are built as claimed, and no layout function
or hit rectangle changed. Not ready for review as it stands: the contrast check does not cover what the menus
and the sidebar really draw (two sources of truth), three sidebar text pairs are under the theme's own numbers,
text that no longer fits at UI scale 0.75 is neither clipped nor tested, seven-plus UI-drawing GPU targets were
never run locally, and the merge with the join conflicts in `docs/progress.md`.

## 2. What holds (with evidence)

| Claim | Evidence | Holds |
|---|---|---|
| No layout or hit rectangle changed | Diff touches no `*_layout.rs`, no `menu_layout`, `sidebar_layout`, no `scripts/`. `menu_view.rs` changes only drawing (title text, `button_ex`, text colours). `scripts/menus_e2e.py` unchanged; its points are for UI scale 1.0 at 1280x720, where every text was already >= 12 px except the loop sign, which is not a hit target. | yes, at scale 1.0 |
| Every state has a mark besides colour | `ui::tests::every_button_state_has_a_mark_besides_its_colour` compares quad shapes without colour for all 15 pairs and checks the widget picks Disabled and Selected; pixels in `ui_screenshot::button_states_show_their_marks_in_the_pixels`. | yes; see D7 for hover over selected |
| Worst texel per material | `Theme::worst_contrast_x100` (theme.rs) walks every texel of the generated image in the rule's region, plate at shade 255 (hover = brightest state), translucent texels over white. Pressed, idle, selected are darker plates, so better; disabled is exempt. Bilinear stretch cannot exceed the brightest texel. | yes for the texture; see D1, D2 for what it does not cover |
| Top bar over a bright field | Canvas `base` alpha is 255 and pinned in `the_shipped_theme_..._holds_its_numbers`; an alpha under 255 is composited over white by the check. | yes |
| Material determinism | `material_srgb` is integers only (hash, value noise, shifts) and its FNV hash is pinned (`the_material_bytes_are_pinned`). | yes for the sRGB bytes; see D8 for the atlas bytes |
| Atlas 1024, 512 KiB | `ui::tests::the_atlas_is_1024_wide_and_a_fresh_ui_takes_512_kib`. | yes; side effect in D9 |
| Draw calls 4 | `ui_screenshot::the_ui_draw_calls_of_a_game_frame_are_pinned` pins 4 on a synthetic frame. The "4 on the base" cannot be reproduced from the repo (the test is new); it is plausible because every new quad samples the same atlas. | pinned after, unproven before |
| Licences | One new row (`config/ui_theme.ron`), `ui.ron` row updated; no new asset, no font. | yes |
| Tier rows and `--check` | No new test target (theme tests are a lib module). `python -I scripts/pick_tests.py --check` on the exported branch tree: "ok, 279 test targets". | yes |
| Pins that moved | Seven causes in the PR table all follow from the retune or the new materials; no golden, no scenario `.expected`, no frozen copy in the diff. | yes |
| `ui.ron` old colour fields ignored | `UiConfig` is `#[serde(default)]` without `deny_unknown_fields`. | yes |

CI at the time of writing: lint, both headless jobs, checksum-equality, headless-rest, save-economy, save-game
pass; `test (ubuntu-latest, game)` and `test (ubuntu-latest, workspace)` still pending (no failing test names yet).
The builder must read those two before the fix round starts: they are the first run of the targets in D5.

## 3. Defects

**D1. The contrast check does not check what the menus draw (two sources of truth).** `menu_view.rs` draws the
title with `look.panel.title`, the notice, hint, heading and ring with `menu_look.ron` fields; the theme check
validates `theme.text.{label,warning,hint,heading}`. The values are equal today only because they were typed
twice. A mid-grey `menu_look.ron` `hint` passes every test. Same for `sidebar.ron` (`text` = theme label,
`tab_empty_text` = theme disabled, `power_back` = seam, `tab` = steel base). Nothing ties them.

**D2. Sidebar text pairs under the theme's numbers, checked by nothing** (WCAG, computed from the RON values):
shown tab, text (232,228,214) on `tab_active` (98,102,84): **4.65:1** (labels need 7); empty tab, which still
opens, (150,148,136) on `tab` (62,66,52): **3.39:1**, hovered **2.56:1**; dead tool text on `tool`: 3.38:1
(a dead control, exempt). The picture label, off-white on a bright picture colour (PWR on yellow in
`hud_after_t00119.png`): about **1.4:1**; that one is older than this PR and goes with the pictures of 11.17h.

**D3. Text that no longer fits is not clipped, not dropped and not tested.** `Ui::text_size` raises the size;
nothing clips. Button labels fall back (spaced, unspaced, as written) and then overflow the plate centred.
In the sidebar at UI scale 0.75 (a choice the settings offer): `small_px` 12 becomes 9 and is drawn 12 in a
strip made for 9 (`strip_pct` 150 gives about 14 px for text about 15 px high); `label_px` 17 becomes 13 in a
picture about 28 px high, and with the 12 px loop sign (15 px box) the label hangs out of the bottom of the
picture into the price strip (the `label_rect` fix moves the overlap from the sign to the strip). The existing
test `the_loop_sign_never_covers_the_label_of_its_picture` asserts "label inside the picture" only for scale
>= 1.0. The two new floor tests assert the size only. Not measured here (no cargo): which boxes really meet at
0.75; the step below measures it.

**D4. The loop sign grew at scale 1.0** (8 px to 12 px: `loop_sign_rect` measures with the floor), so the label
of a repeating item moved down at the default scale. Not a hit rectangle, and the existing test still holds it
inside the picture, but "restyled without moving anything" in the PR text and `ui_theme.md` needs that
exception written down.

**D5. Targets that draw the UI and were not run after the four fixes, or never.**
Never run locally (picker "SKIPPED"): `sf_game/gpu::repair_screenshot` (asserts `tool_active` pixel counts at
lines 470-476 and 586, a colour changed in the fix), `gpu::build_screenshot`, `gpu::harvest_screenshot`,
`gpu::placement_screenshot`, `gpu::silo_screenshot`, `gpu::storage_screenshot`, `sf_game/fog_screenshot`
(all build a sidebar or a `Ui`), `sf_cutscene/screenshot` (its text atlas width is `sf_ui::atlas::WIDTH`, now
1024). Run before the fixes only: `gpu::match_`, `money_`, `production_`, `power_`, `cursor_`,
`selection_screenshot`, `sf_game/harvest_minimap_cost`, `sf_game --test sidebar_cost`, the rest of
`sf_game --lib` (`sidebar::`, `sidebar_layout::`, `placement_view::`, `selection_view::` use the looks),
`sf_cutscene --lib`. The bevel changed every steel pixel and the colour fix changed tab, tool and ring colours;
risk is low for the second list (none reads those colours) and real for `repair_screenshot`.

**D6. Does not merge cleanly with the join.** `git merge-tree origin/join/look-v2 origin/wp/11.17a-ui-skin`:
one conflict, `docs/progress.md` (both append at the end). `assets/LICENSES.md` auto-merges. No code conflict;
the join's changes since b07b36fa do not touch `sf_ui`, the views or the UI configs.

**D7. Small.** (a) A selected choice under the cursor shows the hover look and loses its underline
(`button_ex`: hover wins over selected); the settings ring saves it, a later selected tab would not. (b) The
settings ring is a square frame round a plate with a clipped corner: an ochre triangle shows at the top-right
corner of every chosen plate (`settings_graphics_after_t00100.png`). (c) The disabled hatch takes about 46 px
of a 40 px high plate's right end; a label is centred without regard to it, so on a narrow disabled button the
hatch crosses the label (no test; the start menu's 300 px plate is fine). (d) `Region::Inner` assumes label ink
stays off the bevel; on the 22 px Dots button the text box reaches the lit bevel (5.2:1 there). Ink does not
reach it in the picture; no pin. (e) `worn_or_lip` has an unused `_x`.

**D8. "Same bytes on every machine" is true for the sRGB image only.** `skin::material` converts with
`powf(2.4)` (float); the atlas bytes can differ by one level between platforms. Harmless for pictures with a
tolerance, but the rule text overstates it, and the theme's own contrast decision uses those bytes.

**D9. Side effect not named in the PR.** `sf_cutscene` shares `atlas::WIDTH`: its text atlas is now 1024 wide
(twice the bytes per row of height). No cutscene test pins it; name it in `ui_theme.md`.

## 4. Where the result falls short of the plans' design (pictures)

1. **Sidebar tabs and mode buttons are flat fills** and the lit mode is a bright fill (`tool_active`), against
   the plan's "accent never the fill of a control" and "lit mode = pressed plate plus brackets". Largest gap.
2. **Plates and canvas read flat and streaky.** The nine-slice *stretches* the 40-texel middle over hundreds of
   pixels: the mottle becomes vertical streaks in the sidebar column and smears on wide buttons; the stitched
   line becomes long dashes that look like scratches (top bar). The mottle is +-5 sRGB levels, about +-2 linear
   8-bit steps. The plan's rivets and bare-metal edge are absent (the light wear failed 7:1).
3. **Developer numbers in the top bar** (fps, units, tick): `hud.rs:336-352`, unchanged by this PR.
4. **No display face**: Inter in upper case with spacing; the title is 28 px, the plan's is 56 px condensed bold.
5. Build tiles are colour fills with a three-letter word (11.17h).

## 5. Fix build plan (one Opus-medium round, same branch, about 4 h)

Order matters: step 0 first, step 6 last. Stop rule: if step 3 runs over 1.5 h, ship steps 0-2 and 4-6 and
write the plates down as a gap.

**Step 0. Merge the join and read CI (0.25 h).** `git merge origin/join/look-v2`; resolve `docs/progress.md`
by keeping both blocks, the 11.17a note last. Read the `game` and `workspace` jobs of run 50297763985; any red
test there joins this list. No pin moves.

**Step 1. One source of truth, cheaply (0.5 h).** No schema change (by-name references stay for 11.17i).
- New test in `crates/sf_game/src/menu_look.rs` tests: `the_menu_colours_are_the_theme_s`: `panel.title` ==
  `theme.text.label`, `panel.notice` == `text.warning`, `panel.hint` == `text.hint`, `settings.heading` ==
  `text.heading`, `selected.ring` == `accents.ochre`, `panel.border` == `materials.canvas.dark`.
- New test in `crates/sf_game/src/sidebar_view/tests.rs`: `the_sidebar_colours_are_the_theme_s_and_readable`:
  `colors.text` == theme body, `power_back` == canvas `dark`; and with `sf_ui::theme::{luminance_srgb,
  contrast_x100}` every pair the sidebar draws meets its number: text on `tile_back` and `badge_back` 4.5,
  `text_dim` on canvas base 4.5, `warn` on `tile_back` 4.5, `tile_back` on `tool_active` (the loop sign) 4.5,
  credits colour on `power_back` 4.5. After step 3 the tab and tool pairs are steel and covered by the theme.
- Mutation: `menu_look.ron` `hint` to (128,128,128): the first test fails. `sidebar.ron` `text_dim` to
  (110,110,100): the second fails. Pins moved: none.

**Step 2. Text that does not fit (0.75 h).**
- `crates/sf_ui/src/ui.rs`: record the box of every text drawn in a frame (`text_boxes: Vec<Rect>`, cleared in
  `begin_frame`, pushed in `text_spaced_at` with the measured size; `pub fn text_boxes(&self)`).
- New test `sidebar_view::tests::no_two_texts_meet_and_none_leaves_the_column_at_every_offered_scale` (scales
  from `MenuLook::embedded().ui_scales`, all four tabs, a repeating item with a count, an item that waits) and
  `menu_view::tests::every_text_stays_inside_the_panel_at_every_offered_scale` (all `screens()`).
- Fix what they find with the least change, in drawing only: in `draw_tile` (sidebar_view.rs:411-520) when the
  strip is lower than the text, drop the state words before the price; when the picture has no room for sign
  plus label, draw the sign and drop the label (the count badge and price still tell the item). In
  `Ui::button_look` (ui.rs, the label block) when even the as-written label is wider than the plate, shorten it
  with an ellipsis. Write the rule into `docs/rules/ui_theme.md` ("what gives way when text does not fit").
- Also extend the scale list of `no_sidebar_text_is_under_12_...` to read `ui_scales` instead of a literal.
- Mutation: remove the "drop the label" branch: the sidebar test fails at 0.75. Pins moved: none expected at
  scale 1.0; `the_loop_sign_never_covers...` unchanged.
- If more than two kinds of overlap show at 0.75, fix the two and list the rest in the PR as a gap for 11.17i
  (the deck replaces this column).

**Step 3. Steel plates for the sidebar tabs and mode buttons (1.5 h).** Fits without layout change: same
rectangles from `sidebar_layout`, 24 px high, steel `border_px` 10 clamps to 10 (half is 12).
- `crates/sf_game/src/sidebar_view.rs` `draw_tools` (277-331): replace `ui.fill(rect, back)` and `centered` by
  `ui.button_look(rect, label, state)` with: dead = Disabled, mode on = Pressed plus the four brackets,
  hovered = Hover, else Idle. That needs one addition in `crates/sf_ui/src/ui.rs`: `ButtonState::Lit` (pressed
  shade, brackets, no bar) or a `button_look_ex(rect, label, state, brackets: bool)`; choose the enum variant so
  the marks test covers it (`ButtonState::ALL` grows to 7). The label keeps the sidebar's `text_px`: give
  `button_look` an optional size or add `button_look_px`. `draw_tabs` (333-370): shown = Selected look at
  hover shade (underline already there), hovered = Hover, empty and not shown = Idle with the dim label but at
  >= 4.5:1 (new theme colour `text.dim` (176,174,160) checked on steel at 4.5 in `contrast_rules`), else Idle.
- `sidebar.ron` and `sf_data::sidebar_look`: remove `tab`, `tab_hover`, `tab_active`, `tool`, `tool_hover`,
  `tab_empty_text`; keep `tool_active` (the loop sign on a tile still uses it). `deny_unknown_fields` there
  makes an old file fail loudly, which is right for a compiled-in file.
- Upper case: tab and tool labels go through `fit_label` like every plate ("STRUCTURES" spaced at 14 px in a
  96 px plate: falls back to unspaced by the existing rule).
- Proving tests: rewrite the colour-quad asserts in `sidebar_view/tests.rs` (around 484-512, 662-689, 768-775)
  to a helper `plate_shade_at(ui, rect)` (the vertex colour of the nine quads tiling `rect`) and
  `brackets_at(ui, rect)`; GPU: `gpu/sidebar_screenshot.rs:367` (`tab_active` count) becomes "accent underline
  pixels under the shown tab > n and none under the others", lines 473-530 (`lit` in `layout.repeat`) become
  bracket pixels in the button's corners; `gpu/repair_screenshot.rs:470-476, 586` the same.
- Mutations: the lit mode without brackets (unit and GPU test fail); the shown tab without underline.
- Pins expected to move: `sf_data::sidebar_look` colour pin (fields removed), the asserts named above,
  `the_shipped_theme_..._holds_its_numbers` (new `text.dim`), `every_text_meets...` rule count 8 to 9,
  `sf_game --test sidebar_cost` if it pins a quad count (a plate is 9 quads where a fill was 1; draw calls do
  not change), `docs/rules/sidebar.md` and `ui_theme.md`.

**Step 4. Stop the streaks (0.5 h).** `crates/sf_ui/src/draw.rs` `nine_slice` (187-216): tile the middle and
the edges at the material's own texel-to-pixel ratio instead of stretching (repeat whole middle cells, the
last one cut in UV), behind a `tile: bool` on `NineSlice` set for steel and canvas. Proving test in `draw.rs`:
the quads still tile the destination exactly and no quad maps more than `middle` texels; GPU:
`ui_screenshot::nine_slice_panel...` tolerance can go back down. Mutation: stretch again, the texel-span assert
fails. Cost: more quads, same draw calls; check `sidebar_cost`. Pins moved: `nine_slice_tiles_the_destination_
exactly` quad count 9 for an untiled slice stays; the 10/12 tolerance in `ui_screenshot`. Optional in the same
step if time is left: darker-only detail in `skin::material_srgb` (two rivet dots on plates wider than tall,
scratches), which cannot lower contrast for light text; that moves `MATERIAL_HASHES` and the picture pins.

**Step 5. Small ones (0.25 h).** D7a: draw the underline also on Hover and Pressed when `selected`
(`button_ex` passes it down); test in `every_button_state_has...`. D7b: drop the settings ring where the
underline now marks the choice, or clip its corner; simplest is to remove the ring draw in `menu_view::control`
and keep `selected.ring` unused until 11.17c (then `the_shipped_look_is_pinned` keeps its value). D8: replace
the `powf` in `skin::material` by a 256-entry `const` table, with a test that the table equals the formula;
correct the sentence in `ui_theme.md`. D9 and D4: one sentence each in `ui_theme.md` and the PR text. D7e:
remove `_x`.

**Step 6. Proof run (0.5 h, mostly machine time).** Full picker with the UI-drawing targets forced:
`python -I scripts/pick_tests.py --base origin/join/look-v2 --run --slot a` plus `--also` for
`sf_game/gpu::{match,money,production,power,cursor,selection,repair,build,harvest,placement,silo,storage}_
screenshot`, `sf_game/fog_screenshot`, `sf_game/harvest_minimap_cost`, `sf_cutscene/screenshot`. New pictures
of the HUD and the settings screen (after) into `docs/screenshots/wp11.17a/`, README updated. Push without
waiting for CI (standing decision); the orchestrator reads CI in batch.

Hours: 0.25 + 0.5 + 0.75 + 1.5 + 0.5 + 0.25 + 0.5 = 4.25.

## 6. Display face: candidates for the owner to approve (nothing downloaded)

Licence lines read today from the `OFL.txt` of each family in `github.com/google/fonts` (and Barlow's own
repo); sizes are the unsubsetted TTF files there (GitHub API). A subset to Basic Latin + Latin-1, as done for
Inter, will be roughly 15 to 25 KB (estimate, not measured).

| Family | Author | Licence | Official source | File, size | Note |
|---|---|---|---|---|---|
| **Barlow Condensed** SemiBold (labels) and Bold (titles) | Jeremy Tribby | SIL OFL 1.1, "Copyright 2017 The Barlow Project Authors", **no reserved font name** | https://github.com/jpt/barlow (also `google/fonts` `ofl/barlowcondensed`) | `BarlowCondensed-SemiBold.ttf` 109,428 B; `-Bold.ttf` 109,912 B | First choice, as in the menu plan: static files, road-sign and plate lettering, a subset may keep the name. |
| **Oswald** (variable weight) | Vernon Adams, Kalapi Gajjar, Cyreal | SIL OFL 1.1, "Copyright 2016 The Oswald Project Authors", no reserved font name | https://github.com/googlefonts/OswaldFont (`google/fonts` `ofl/oswald`) | `Oswald[wght].ttf` 172,088 B | Heavier, more poster-like. A variable file: a fixed weight has to be cut out first (fontTools instancer); whether the game's rasteriser reads the variable file directly is not verified. |
| **Saira Condensed** SemiBold/Bold | Omnibus-Type | SIL OFL 1.1, "Copyright 2016 The Saira Project Authors", **reserved font name "Saira"** | https://github.com/Omnibus-Type/Saira (`google/fonts` `ofl/sairacondensed`) | `SairaCondensed-SemiBold.ttf` 96,028 B; `-Bold.ttf` 96,428 B | Squarer, more technical. A subset is a modified version, so the file must be renamed (not "Saira"); extra care in `LICENSES.md`. |

Recommendation: Barlow Condensed, two static weights, one `LICENSES.md` row and its own `OFL.txt` copy. Wiring
it (a second `Font` in `sf_ui::text`, a face per text role in the theme, the glyph cache keyed by face) is about
2 h and is not in this round; it fits the start of 11.17c or a small 11.17a2.

## 7. Left for later packages

- **11.17g (one draw):** the 4 draw calls; the minimap into the atlas; the atlas-growth pin.
- **11.17h (pictures):** build tiles as rendered pictures; the picture label's contrast (D2, about 1.4:1 on
  yellow); tile state recipes on steel wells; the recess material for wells and bars.
- **11.17i (deck):** the layout; fps, units and tick out of the top bar (behind a debug key or flag;
  `hud.rs:336-352`); `menu_look.ron`, `sidebar.ron` and the view looks referring to theme colours by name
  instead of the equality tests of step 1; the soft block shadow and scrim; selection and health colours to
  data; the CVD test over state colours; the accent-share pin; the player's faction choosing the accent;
  whatever step 2 lists as left at scale 0.75.
- **11.17b/c:** backdrop and scrim; keyboard focus (the Focus look is drawn and tested, not reachable); the
  display face if not done before; paper screens.

## 8. Not verified

- Nothing was compiled or run; the contrast numbers in D2 are computed from the RON values with the WCAG
  formula, not measured on a frame.
- Which sidebar boxes really meet at UI scale 0.75 (D3): reasoned from the sizes, not measured.
- The two pending CI jobs (`game`, `workspace`) had no result when this was written.
- The base's "4 draw calls" and whether `sidebar_cost` pins a quad count.
- Subset sizes of the fonts; whether the rasteriser handles a variable font.

## 9. Addendum (after the file was first written)

- CI update: `test (ubuntu-latest, game)` now **passes** (so the GPU targets of D5 that CI runs in that job are
  green on the head, on CI's adapter); only `test (ubuntu-latest, workspace)` was still pending. No failing test
  name exists so far. Step 0 then only has to read the `workspace` job. Which of the D5 targets the `game` job
  really runs was not checked against the workflow file.
- `PLAN.md` on the branch has no "11.17" entry at all (`git grep -c "11\.17" origin/wp/11.17a-ui-skin -- PLAN.md`
  gives nothing): the PR quotes its "PLAN wording" from the notes plans. Add the 11.17a row (and the g/h/i rows
  the PR text refers to) to PLAN.md in the fix round, step 5, or as a separate docs commit by the orchestrator.

## Orchestrator addition (owner, 18-12-2026: "choose the best yourself"): display face
Barlow Condensed SemiBold and Bold (OFL 1.1, no reserved name) are downloaded, with OFL.txt, from github.com/jpt/barlow (main) to `C:\Users\Tijmen!\staalfront-render\fonts\barlow\` (166,692 and 166,928 bytes; the plan's sizes were lower: record the real ones). The fix round adds a last step (about 2 h): copy the two files and the licence into the repo next to the existing font, licence row in `assets/LICENSES.md`, wire the face for titles and headings through `ui_theme.ron`, glyph coverage test for the UI's character set, contrast and 12 px floor tests rerun on it, atlas size pinned again. Drop the Bold file if only one weight is used.
