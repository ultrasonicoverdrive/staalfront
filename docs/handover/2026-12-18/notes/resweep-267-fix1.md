# Re-sweep PR #267 (WP11.17a UI skin) after fix round 1

Head d59e4e4e, base `join/look-v2` (843350a0), GitHub state OPEN and MERGEABLE. Read-only: nothing built, nothing run with cargo. Evidence is the diff `fa05b6cd..origin/wp/11.17a-ui-skin`, the branch files, the four `r2_*` pictures, `gh`, and my own parse of the font file.

## Verdict

**Yes, #267 may merge into `join/look-v2`, on two conditions.**

1. The three CI jobs still pending on run 50373290657 finish green: `test (game)`, `test (workspace)`, `test (headless-rest)` (`headless-save-economy` was also pending at the last read).
2. The reviewer accepts the open points in section 9 as follow-ups. None is a defect in a rule this PR claims. Cheapest to close before merge are 2a and 5a (about 30 minutes together), but neither blocks.

No concrete defect needs to go back to the builder before the review.

## 1. Fix-plan steps against the diff

| Step | State | Note |
|---|---|---|
| 0 Merge join, read CI | done | Two merge commits (22e86ebf, d59e4e4e). `docs/progress.md` keeps both blocks. |
| 1 One source of truth | done, one name changed | `the_menu_colours_are_the_theme_s` uses `row.heading` (plan said `settings.heading`). The sidebar test checks more pairs than planned (badge over the brightest picture, credits in three colours). |
| 2 Text that does not fit | done, one sub-step skipped | `text_boxes`, both tests, `shorten`, the label, state-word and hint rules, rule text in `ui_theme.md:62-69`. **Skipped:** `no_sidebar_text_is_under_12_...` still has the literal list `[0.75, 1.0, 1.25, 1.5, 2.0]` (`sidebar_view/tests.rs:961`). It equals `ui_scales` today (`menu_look.ron:78`), so it is drift risk only. |
| 3 Steel sidebar plates | done, changed | `ButtonState::Lit`, `PlateLabel`, `button_look_ex`. `text.dim` is (182,180,166), not the plan's (176,174,160), which fails 4.5. Six fields removed from `sidebar.ron`; `deny_unknown_fields` is on. |
| 4 Tiling | done, partly | `NineSlice::tile` for steel and canvas. The `ui_screenshot` tolerance was not lowered. Rivets and scratches (optional) skipped. |
| 5 Small ones | done | D7a, D7b, D7e, D8, the D4 and D9 sentences. D7c (hatch) done although the plan did not ask for it. |
| 6 Proof run | claimed | 214 of 286 targets, then 1255 tests on 301b09b5. Not reproducible by me. |
| Display face | done, changed | SemiBold only; not subset; also used as `compact_label_face` for sidebar tabs and mode buttons (not in the plan, a sound addition). Title stays 28 px. |
| Addendum: PLAN.md rows 11.17 | not done | `git grep "11\.17" -- PLAN.md` on the branch still gives nothing. Left to the orchestrator, as the PR says. |

| Defect | State | Evidence |
|---|---|---|
| D1 two sources of truth | closed by equality tests | `menu_look.rs` tests, `sidebar_view/tests.rs`. By-name references wait for 11.17i. |
| D2 sidebar pairs under the numbers | closed for tabs and tools | They are theme steel now. Open by declaration: picture label on bright pictures, power figure over the bar's fill. |
| D3 text that does not fit | closed | Test at every offered scale, two window sizes. |
| D4 loop sign grew | closed (documented) | `ui_theme.md:5`. |
| D5 targets not run | closed by claim | Local run listed in the PR; CI still running. |
| D6 merge conflict | closed | MERGEABLE. |
| D7a underline lost on hover | closed | `a_current_choice_keeps_its_underline_when_hovered_or_pressed`. |
| D7b ring triangle | closed | Ring draw removed from `menu_view::control`. |
| D7c hatch crosses label | closed | `the_hatch_never_crosses_the_label`. Side effect in section 6. |
| D7d `Region::Inner` and the bevel | **open** | No pin. By my arithmetic the ink stays clear at scale 1.0 and 0.75 (bevel band 3.3 px and 2.5 px, cap top at about 7 px and 4.8 px). |
| D7e unused `_x` | closed | |
| D8 float in atlas bytes | closed | `SRGB_TO_LINEAR_8` and `the_linear_table_is_the_formula`. |
| D9 cutscene atlas width | closed (documented) | `ui_theme.md:43-44`. |

## 2. Tests that would pass with the feature broken

| # | Gap | Would a break pass? | Smallest test |
|---|---|---|---|
| 2a | Sidebar draws with `compact_label_face` | Yes. Dropping `face:` in `draw_tabs` or `draw_tools` fails nothing: the test calls `fit_label_in` itself, not the draw. | After `frame`, one `text_boxes()` entry has the width of `measure_face(Display, "STRUCTURES", px, tracking)`, as the title test does. |
| 2b | Settings headings drawn in `heading_face` | Yes. The test pins the theme value and the title box only; a heading in the body face passes. | Same box-width check on the settings screen. |
| 2c | Power figure over the green or red fill | Yes. Only "text on power_back" is checked. | Add text on `power_ok`, `power_low` and so on at 4.5 to the sidebar pair list. |
| 2d | Picture label on a bright picture | Yes. About 1.4:1 on yellow, visible in both pictures. | Goes with 11.17h (the label moves to the strip there, fix plan #269 step 5). |
| 2e | The hard 0.75 case, loop sign plus count | Unit test only; `r2_sidebar_scale075_after` shows one plain PWR tile. | A picture or a GPU case in 11.17i. |
| 2f | Disabled plate whose label fills it | Yes. The hatch test proves strokes remain at 60 px with "Repair", not on the real sidebar plates. | Assert at least one hatch quad on each dead sidebar plate at every offered scale. |
| 2g | `ui_screenshot` tolerance 10/12 | Not a hole, a loose pin. Not measured. | Measure once, lower in 11.17g. |
| 2h | `plate_shade_at` | Weak: it takes the first quad whose top-left corner matches, of any kind. Fine today. | None needed now. |

## 3. The font

| Point | Finding |
|---|---|
| File | `assets/fonts/BarlowCondensed-SemiBold.ttf`, 166,692 B, sha256 `31f11ff3...4c534f`. **Byte-identical** to `raw.githubusercontent.com/jpt/barlow/main/fonts/ttf/BarlowCondensed-SemiBold.ttf`, fetched today. |
| Licence text | `assets/fonts/BarlowCondensed-OFL.txt`, 4,377 B, **byte-identical** to upstream `OFL.txt`. First line: "Copyright 2017 The Barlow Project Authors (https://github.com/jpt/barlow)". |
| Reserved font name | None declared: the copyright line has no "with Reserved Font Name", and the only hit in the file is the definition clause. The file is unmodified anyway, so the name rule does not come into play. |
| Font metadata | Name table: copyright (id 0), licence description (13), licence URL (14), version 1.422 with ttfautohint, fsType 0 (no embedding limit). The embedded copy carries its own notice. |
| LICENSES rows | Two rows (lines 143-144), correct creator, source, licence, size. **Stale wording:** the row and the `Face::Display` doc comment in `text.rs` say "menu titles and headings"; the face also draws the sidebar tabs and mode buttons. |
| Release notice | Not verified: whether a release build ships both OFL texts. The Inter subset lost its licence name fields (only ids 0-5 remain), so for Inter the text file is the only notice. Older than this PR. |
| Coverage | Barlow covers all of 0x20-0x7E, all of 0xA1-0xFF, the ellipsis, curly quotes, both dashes, euro, bullet, multiply. Non-ASCII in `assets/config/*.ron` is § ± · and the em dash only (`harvest.ron`, `effects.ron`, `menu_look.ron`, `unit_defs.ron`): all four covered by both faces. "..." is three full stops: covered. |
| Coverage holes | Barlow has **no arrows** (U+2190-2193; Inter has them) and lacks 9 Latin Extended-A code points (0x114, 0x115, 0x12C, 0x132, 0x138, 0x13F, 0x149, 0x14E, 0x17F). No display-face string uses them: titles and headings come from `menu_look.ron` (`menu.rs:900, 1051, 1246`), tab and tool words from `sidebar.ron`. There is **no per-character fallback** to the body face; a later title with an arrow would show the missing-glyph box. |
| 12 px floor | Barlow Condensed: x-height 511/1000, cap height 700/1000. At 12 px: x-height 6.1 px, caps 8.4 px. Inter: 6.6 px and 8.7 px. Display-face text is upper case only, so 8.4 px caps count. In `r2_sidebar_scale075_after` the tabs (12 px by the floor) read clearly; the letters are narrow, which is the risk for lower case, not used. Do not use this face for lower-case body text at 12 px. |
| Repo bytes | +166,692 (font) +4,377 (licence) = 171,069 B. The binary grows by the font. ab_glyph does not run TrueType hints, so the autohint data is dead weight. A subset to the Inter set would be roughly 20-25 KB (estimate, not measured); that makes it a modified version, still without a name problem. |

## 4. `text.dim` and the text pairs

My numbers use the WCAG formula on the RON values. The test's numbers come from walking the generated texels; I did not run it.

| Pair | Mine | Test claims | Need |
|---|---|---|---|
| `text.dim` (182,180,166) on steel base (62,66,52) | 4.95 | | 4.5 |
| dim on steel base plus 5 noise | 4.58 | 4.60 worst texel, `Inner` | 4.5 |
| dim on wear colour (78,64,48) | 4.79 | | 4.5 |
| the plan's (176,174,160) on base plus 5 | 4.28 | 4.30, refused | 4.5 |
| label (232,228,214) on base plus 5 | 7.50 | 7.54 | 7 |
| dim on canvas base | 5.38 | | 4.5 |
| dim on the lit bevel (base plus 24) | 3.40 | outside `Inner` | see D7d |

- The dim margin is thin: 0.10 over the rule. Any steel retune (rivets, lighter wear) breaks the theme load; that is the intended behaviour.
- Dim is drawn at full alpha on the idle plate (shade 236), which is darker than the checked shade 255. So the drawn case is better than the checked one.
- Unchecked pairs: 2c and 2d above.

## 5. Nine-slice tiling

| Point | Finding |
|---|---|
| Seams, geometry | None. Neighbouring cells share the same float edge (`x1` of one is `x` of the next), no anti-aliasing, so each pixel belongs to exactly one quad. Cell edges fall on fractions (steel at scale 1: 39 texels x 10/12 = 32.5 px), which is safe under the fill rule. |
| Seams, texture | Each cell runs from the first to the last middle texel centre, so no border texel bleeds in. The middle is hash noise, **not periodic**: a step of up to 2 x noise (10 sRGB levels steel, 8 canvas) every 32.5 or 39 px is possible. I cannot see it in the JPEGs. Check at 1:1 on a PNG at scales 1.25 and 2. |
| Scales | Ratio 0.625 at scale 0.75 (minified, no mips: slight shimmer of the mottle at most); 1.67 at scale 2 (magnified, soft). |
| **5a. Quad blow-up on thin rects** | `b = min(border, w/2, h/2)` and `ratio = b / tb`, so the cell size shrinks with the **shorter** side. A 300 x 1 px plate gives about 555 quads; 300 x 0.01 px gives about 18,000 columns x 3. No shipped rect is that thin, and the hint path clamps to `lay.area.h`, but 11.17d (motion, panels opening) will hit it. Fix: stretch when `b < 1.0`, or cap the cell count. No test. |
| Quad growth | My arithmetic at 1080p, scale 1: a start-menu button 370 x 46 is 13 x 3 = 39 quads (was 9); the menu panel about 13 x 16 = 208; the sidebar column about 8 x 23 = 184; each small plate 15. A menu-over-HUD frame goes from about 100 to roughly 800 plate quads. `sidebar_cost` only bounds the sidebar at under 500 quads and passed by claim. |
| Allocation | `spans` returns a `Vec` twice per plate per frame. Small; fold into 11.17g when the draw list is reworked. |
| Draw calls | Unchanged: same atlas. `the_ui_draw_calls_of_a_game_frame_are_pinned` holds 4. |
| Proof | `a_tiled_nine_slice_repeats_the_middle_at_the_corner_ratio` checks area, ratio and count (33) on one rect at one ratio. No pixel test of a tiled plate at a non-integer scale. |

## 6. The pictures

Direction (`hud-plan.md`: painted steel, canvas, paper; CoH feel with a C&C touch): **it moves the right way.** The streaks are gone, the sidebar tabs and mode buttons are plates with an underline and brackets, the tabs are uniform condensed capitals, the title has a face. It is not there yet. The whole reads as flat olive boxes rather than steel on canvas.

Three weakest things on `r2_hud_after_t00119.jpg` and `r2_start_menu_after_t00001.jpg`:

1. **Steel does not read as steel, and steel and canvas are the same thing to the eye.** Base (62,66,52) against (58,60,50): 4 to 6 levels apart, same hue. The clipped corner is 8 texels and hard to find; no rivets, no worn edge, the bevel is a thin line. The buttons look like darker rectangles inside a rectangle. This is the largest gap to the concept.
2. **The disabled mark is a scrap.** On LOOP in the HUD, and on REPAIR, SELL and LOOP in the menu picture, the hatch is cut down to a stub of about 8 px in the top-right corner. It looks like dirt, not a state. On WATCH LAST GAME the full hatch works. The D7c fix made the small plates worse as marks; a small plate needs its own recipe (for example the hatch across the whole plate under the label at low alpha, or a corner cut).
3. **Two label faces side by side, and a small title.** Sidebar plates are condensed Barlow; menu buttons are wide tracked Inter; the title is 28 px Barlow, smaller in weight than the buttons under it (the plan asks 56 px bold). The menu looks like two type systems. Putting the display face on all plate labels is one theme field away once the layout may move (11.17c).

Also seen, already known: PWR at about 1.4:1 on yellow (worse while the menu dims the tiles); fps, units and tick in the top bar; the tall empty canvas column; flat colour tiles (11.17h).

## 7. CI

Run 50373290657 on d59e4e4e, last read:

| Job | State |
|---|---|
| lint | pass |
| headless (ubuntu), headless (windows) | pass |
| headless checksums equal on Linux and Windows | pass |
| test (headless-save-game) | pass |
| test (game), test (workspace), test (headless-rest), test (headless-save-economy) | **pending** |

No failing test exists so far. The earlier head fa05b6cd was green on all jobs (run 50297763985). `test (game)` is the first CI run of the rewritten GPU asserts on CI's adapter.

## 8. Merge order: #269, 11.17g, 11.17i

| Package | Effect of this branch | Hurts? |
|---|---|---|
| #269 (11.17h) | `sidebar_view.rs`: this branch wraps the label block of `draw_tile` in `label_fits` and gates the state words on `price_right`; h moved that block to `draw_tile_under`. Expected conflict, already in fix plan #269 section 3. h's quad-count test assumes one quad per label character; tab and tool labels are upper case now and may be shortened. h must also run `no_two_texts_meet...` through `frame_with_pictures`. | Known cost, no surprise. |
| 11.17g (one draw, one atlas) | Tiling uses the same atlas and the same `Texture::Atlas`: no new batch break. The second face shares the atlas and the glyph cache. `draw.rs` `nine_slice` is now `spans`; g's plan line "g after the fix" holds. Atlas room: Barlow glyphs add to g's estimate of about 150k glyph texels; small, not measured. The 4-to-1 pin is untouched. | No. |
| 11.17g, upload | More quads per frame mean a larger vertex upload; g's partial upload concerns the atlas, not the vertices. | No. |
| 11.17i (deck) | `PlateLabel`, `ButtonState::Lit` and `text_boxes` are what i's plan (I3) builds on. The plates are layout-free. Tabs become 124 x 28 (108 x 22 compact): the compact face is what makes "STRUCTURES" fit at 108. The equality tests of step 1 are meant to be replaced by by-name references in i. | No, it helps. |
| 11.17i, risk | Compact tabs 22 px high with a 10 px steel border: the plate is all border (b = 10, middle 2 px), and at scale 0.75 b is clamped to half the height. It works, but the plate is then only corners and edge band; look at it in i's pictures. Point 5a applies if i animates the deck. | Watch. |

Nothing in this branch blocks g or i.

## 9. Left for a later round

| Item | Where |
|---|---|
| 2a, 2b: pin the drawn face of sidebar labels and settings headings | 11.17i (it rewrites those draws) or a 20-minute follow-up |
| 5a: floor or cap for tiling on thin rects, with a test | before 11.17d; cheapest in 11.17g, which opens `draw.rs` |
| 2c: power figure over the bar's fill | 11.17i (resources plate) |
| 2d: picture label contrast | 11.17h |
| 2f and picture point 2: a disabled mark that works on small plates | 11.17i |
| D7d: pin that label ink stays off the bevel | 11.17i |
| Step 2 leftover: floor test reads `ui_scales` | any |
| Lower the `ui_screenshot` tolerance after measuring | 11.17g |
| Subset the font (about 140 KB less), or drop the hint tables | any; needs `fontTools` on some machine |
| Per-character fallback from display to body face, or a load-time coverage check of all display strings | 11.17c (new screens, perhaps translated titles) |
| Steel against canvas separation, rivets, worn edge, larger bold title, one label face | 11.17c with the look gate |
| LICENSES row and `Face::Display` comment name the sidebar use | any docs commit |
| PLAN.md rows 11.17a, g, h, i | orchestrator |

## 10. Points for the final review

1. Read the three pending CI jobs first; `test (game)` holds the rewritten `sidebar_screenshot` and `repair_screenshot` asserts.
2. Look at a tiled steel button and the canvas column at 1:1 on a PNG, at UI scales 1.25 and 2, for a visible step every 32 to 39 px (section 5).
3. Decide whether 5a (quad blow-up on thin rects) must be fixed before merge. My view: not before merge, before 11.17d.
4. The hatch stub on small dead plates: does "every state has a mark besides colour" still hold in the reviewer's eyes for REPAIR, SELL and LOOP? The unit test says a stroke exists; the picture says it is barely a mark.
5. `text.dim` passes by 0.10; confirm the 4.60 in the test output of `every_text_meets_its_contrast_on_its_material`.
6. `shorten` trims and adds three full stops, never the ellipsis character: fine for both faces.
7. `deny_unknown_fields` on `sidebar.ron` with six fields removed: confirm no second copy of that file exists (tests, tools, frozen copies).
8. The PR's done-checklist item 5 says performance was not measured. The quad growth in section 5 is arithmetic; ask for the `sidebar_cost` print (quads and microseconds) from the builder's run.

## Not verified

- Any test result: nothing was compiled or run. All pass claims are the builder's.
- The test's own contrast numbers (4.60, 7.54); mine are from RON values.
- Whether texture seams between tiled cells are visible (JPEG pictures only).
- Subset size of the font; whether a release build ships the OFL texts.
- Atlas height after a real game frame with both faces.
- The outcome of the pending CI jobs.

Files: fix plan `C:\Users\Tijmen!\AppData\Local\Claude-Data\claude_pzs8sxrjxfjjc\side-session-notes\local_1582f71c-8e68-4dbe-a70d-461593c0c636\fixplan-267-ui-skin.md`; pictures `C:\Users\Tijmen!\staalfront\.claude\worktrees\wp-11.17a-ui-skin\docs\screenshots\wp11.17a\r2_hud_after_t00119.jpg`, `r2_start_menu_after_t00001.jpg`, `r2_sidebar_scale075_after_t00120.jpg`. On the branch: `crates/sf_ui/src/draw.rs` (`spans`), `crates/sf_ui/src/ui.rs` (`button_look_ex`, `outside_x`), `crates/sf_ui/src/text.rs` (`Face`), `crates/sf_game/src/sidebar_view.rs` (`draw_tabs`, `draw_tools`, `draw_tile`), `crates/sf_game/src/sidebar_view/tests.rs:956`, `assets/config/ui_theme.ron`, `assets/LICENSES.md:143-144`, `assets/fonts/BarlowCondensed-SemiBold.ttf`, `assets/fonts/BarlowCondensed-OFL.txt`. Scratch copies of the fonts and two throwaway scripts are in `C:\Users\Tijmen!\AppData\Local\Temp\claude\s\217019419651\scratchpad` (outside the repo).

Sources: https://github.com/jpt/barlow (font and `OFL.txt` on `main`, compared by sha256)
