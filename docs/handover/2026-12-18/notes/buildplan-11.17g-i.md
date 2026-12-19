# Build plans: WP11.17g `ui-one-draw` (7 h) and WP11.17i `hud-deck` (14 h)

Onderzoeker, Fable low, 18-12-2026. Read-only: nothing built, nothing run with cargo. Line numbers are those of the
commit named. Extends `hud-plan.md` (design, budgets) and `fixplan-267-ui-skin.md`.

## 0. What was read

| Ref | Commit | Note |
|---|---|---|
| `origin/wp/11.17a-ui-skin` | fa05b6cd | PR #267 head, before its fix round. Base b07b36fa. All `sf_ui`, `hud.rs`, `sidebar_*` line numbers below are from here. |
| `origin/join/look-v2` | da9b4450 | The join. Has the WP0.12 test programs (`gpu::`, `logic::`). No `11.17` row in `PLAN.md`. |
| `wp/11.17h-hud-pictures` | 530ecf2b | **Local only, not on origin** (worktree `agent-aa6bbc30a912d3f58`, locked, 1 commit ahead of da9b4450). Based on the join **without** 11.17a. In progress; may change. |

Hard rules for both packages: `sf_sim` untouched and deterministic; clean-room (no EA, OpenRA or Relic code, data,
layout or art); never `cargo test --workspace` locally (use `scripts/pick_tests.py`); no text under 12 physical px;
UI sounds only from `tools/sf_sound_gen` (neither package adds a sound); words in RON; PR pictures without
`SF_TEST_GPU=hardware`.

## 1. Order and shared files

Sequence, one after another, never two at once: **#267 fix round -> 11.17h -> 11.17g -> 11.17i**.

| File | #267 fix | 11.17h (530ecf2b) | 11.17g | 11.17i | Note |
|---|---|---|---|---|---|
| `crates/sf_ui/src/ui.rs` | `text_boxes`, `ButtonState::Lit`, ellipsis | `Ui::sprite` (after line 399) | minimap slot, atlas reserve | none or small | `sprite` uses `Texture::Sprites`; g keeps that name so h compiles |
| `crates/sf_ui/src/draw.rs` | `nine_slice` tiling (187-216) | - | vertex mode, one batch | - | g after the fix |
| `crates/sf_ui/tests/ui_screenshot.rs` | tolerances | - | draw-call pins 482, 678, 762 | - | g after the fix |
| `crates/sf_game/src/hud.rs` | - | fields, `set_sidebar_pictures`, `draw_panels` arg | minimap calls 251-306 | `frame` 311-474, constants 28-70, tests | every package; strictly serial |
| `crates/sf_game/src/sidebar_view.rs` | `draw_tools`, `draw_tabs`, `draw_tile` | `draw_items` in 3 passes, `draw_tile_under` | - | whole file | h must rebase on the fix round |
| `crates/sf_game/src/runner.rs` | - | 7 lines at 3920 | - | hooks at 786, 1895, 3921 | small; merge the join before review |
| `scripts/test-tiers.tsv` | - | 3 rows | 1 row | 1 row | trivial |
| `docs/progress.md`, `assets/LICENSES.md` | append | append | append | append | keep both blocks |

- h is not pushed. Before g starts: h pushed, rebased on the join that holds the #267 fix round, and merged. If h is
  late, g can start without it (g needs none of h's files) but then h rebases over g's `ui.rs`. i cannot start
  without h (tiles draw pictures) or without g (its draw-count pin and golden assume one draw).
- g touches only `sf_ui`, its shader, `hud.rs` (minimap calls) and tests. i touches `sf_game`, `sf_data`, RON,
  scripts, docs. They share only `hud.rs`.

---

# Part A. WP11.17g `wp/11.17g-ui-one-draw` (7 h)

Goal: every UI frame is **one draw call** from **one atlas** (skin materials, glyphs, cursors, build pictures, the
minimap image). Hard pin 1 for a full match frame; nothing may look different.

## A1. What exists today (fa05b6cd)

| Fact | Where |
|---|---|
| Three texture kinds: `Atlas` (coverage), `Sprites` (same atlas through an sRGB view), `Minimap` (own texture). A batch breaks at every change. | `sf_ui/src/draw.rs:19-31, 75-86` |
| Vertex = pos f32x2, uv f32x2 (texels), colour u8x4: 20 bytes. | `draw.rs:33-40`, `gpu.rs:19-20` |
| Two draw lists: `under` (world layer) and `list` (panels). Drawn as two ranges with a base vertex. | `ui.rs:147-149, 238-255`, `gpu.rs:386-429` |
| Atlas bind group: plain view; a second bind group with an `Rgba8UnormSrgb` view for `Sprites` when the target is sRGB. | `gpu.rs:31-39, 214-262` |
| Minimap: own texture (`Rgba8UnormSrgb` on an sRGB target), kept while the size stays, whole image written on every fog or ore change; `minimap_textures_created` counts. | `gpu.rs:264-309`; pinned by `sf_ui/tests/minimap_textures.rs:26-59` |
| Minimap callers: `Hud::attach`, `rebake_minimap`, `paint_minimap`, `set_minimap_fog`. | `sf_game/src/hud.rs:251-306` |
| `Ui::minimap` draws the recess plate, the image (`Texture::Minimap`, UV from `Minimap::uv()`), dots, view polygon. | `sf_ui/src/minimap.rs:601-647` |
| Atlas: 1024 wide, height 128 doubling to 2048, shelf packer, 1 px transparent margin, **no free**; whole image uploaded when `revision` moved; texture recreated when the height grew. | `atlas.rs:14-22, 66-113`, `gpu.rs:325-356` |
| Sampler: linear, clamp to edge. Shader: `in.color * textureSample`. | `gpu.rs:172-179`, `assets/shaders/ui.wgsl:55-58` |
| Cursor: a `Texture::Sprites` quad, drawn last. | `sf_ui/src/cursor.rs:211-225` |
| Draw-call pins: synthetic game frame = 4 (`ui_screenshot.rs:752-764`), world layer + panel = 2 (`:678`), minimap scene <= 3 (`:482`), cursors = 1 (`sf_game/tests/gpu/cursor_screenshot.rs:179, 282`), rings and bars = 1 (`selection_screenshot.rs:369, 477, 561`). **No pin on a real HUD frame.** | as named |
| Atlas size pin: a fresh `Ui` = 1024 x 128. | `ui.rs:1119`, `ui_screenshot.rs:757` |
| `sf_cutscene` uses `sf_ui::atlas::{Atlas, WIDTH}` only, not `draw` or `gpu`. | `sf_cutscene/src/render/mod.rs:36, 467-485`, `render/text.rs:24` |
| 11.17h (530ecf2b): `Ui::sprite(rect, AtlasRect, colour)` draws `Texture::Sprites`; per faction about 24 roles x 2 quads (picture + mask) of 60 x 44, packed with `Atlas::add` on first use. | `sidebar_pictures.rs`, `hud.rs` `set_sidebar_pictures` |

Atlas room (arithmetic, not measured): glyphs about 150k texels, cursors 24 x 34 x 34 = 28k, pictures of one faction
about 137k, minimap slot 260 x 260 = 68k, materials small. About 0.4 of the 1.05 Mpx of a 1024 x 1024 atlas.

## A2. Design decisions (so the builder does not have to choose)

1. **Mode per vertex, one bind group.** Add `mode: [u8; 4]` to `Vertex` (24 bytes; attribute 3 `Uint8x4`). `mode[0]`:
   0 = coverage (today's `Atlas`), 1 = colour (today's `Sprites` and `Minimap`). The bind group gets the atlas twice:
   binding 0 the plain view, binding 2 the sRGB view (the plain view again when the target is not sRGB). The fragment
   shader samples both and takes one with `select(plain, srgb, mode == 1u)` (`@interpolate(flat)`). Why: the hardware
   decodes sRGB **before** filtering exactly as today, so cursors and the minimap keep their bytes. Decoding in the
   shader after filtering would change edge pixels. Cost: one extra texture sample per UI fragment.
2. **`Texture` stays as a name** with two variants (`Atlas`, `Sprites`); `Minimap` is removed. `DrawList::batch` no
   longer splits: one batch per list.
3. **One range.** `UiRenderer::render` writes `under` then `list` into the buffers, adds `under.vertices.len()` to the
   panel indices while copying (a scratch `Vec<u32>` kept in the renderer), and issues one `draw_indexed`. Painter's
   order is unchanged (world layer first).
4. **The minimap lives in one atlas slot, allocated once.** `Ui::reserve_minimap(side)` allocates
   `(side + 2) x (side + 2)` once (side = `MINIMAP_BAKE_SIDE` 256). Every map image is at most `side` on its longer
   side, so a new map reuses the slot (the packer cannot free). `Ui::set_minimap_image(&MinimapImage)` copies the
   image into the slot **with its edge texels repeated one texel outwards** (the edges of the image, not of the
   slot), which gives what clamp-to-edge gave. `Ui::minimap` draws it as `Sprites` with the slot's origin added to
   `Minimap::uv()`. `UiRenderer::set_minimap` and `minimap_textures_created` go.
5. **Sub-rectangle upload.** `Atlas::write(rect, rgba)` overwrites an allocated rectangle and records it. The atlas
   keeps a short log `(revision, AtlasRect)` (cap 32; `add` logs its rectangle too). The renderer uploads only the
   rectangles newer than the revision it holds; if the log no longer reaches back that far, or the height changed, it
   uploads the whole image. Two renderers on one `Ui` stay correct (today's promise, `atlas.rs:115-119`).
   `UiRenderer::uploaded_texels()` returns the texels written by the last `render`.
6. **1024 x 1024 in the game.** `Hud::new` calls `Ui::reserve_atlas_height(1024)`; `Atlas::default()` stays 128 high
   (cutscenes and unit tests keep their pins). Max stays 2048 as overflow; a test pins that a match frame never
   needs it. VRAM 4 MiB (was 0.5 to 1 MiB plus 0.26 MiB minimap).

## A3. Build steps

| # | h | What | Files | Test that pins it |
|---|---|---|---|---|
| G0 | 0.25 | Branch from the join with the #267 fix and h in. Save the "before" pictures of the tests in A5's list (each test's `save()` output, software adapter) to a scratch folder. | - | - |
| G1 | 1.0 | Vertex mode, bind group with both views, shader `select`, one batch per list. Cursor and `Ui::sprite` unchanged at the call site. | `sf_ui/src/draw.rs`, `gpu.rs`, `cursor.rs` (its test at 356-357), `assets/shaders/ui.wgsl` | new `draw::tests::coverage_and_colour_quads_share_one_batch`; the `cursor.rs` test rewritten to "one batch, the cursor quad has mode 1"; `gpu::cursor_screenshot` unchanged (1) |
| G2 | 0.75 | One range for world layer and panels. | `gpu.rs` | `ui_screenshot::the_world_layer_is_drawn_under_the_panels`: count 2 becomes 1, the two pixel asserts stay |
| G3 | 1.0 | `Atlas::write`, the change log, `reserve_height`; partial upload and `uploaded_texels` in the renderer. | `atlas.rs`, `gpu.rs`, `ui.rs` | new `atlas::tests::write_changes_only_its_rectangle`, `the_log_lists_changes_since_a_revision_and_gives_up_when_it_is_too_old`; new `ui_screenshot::a_small_change_uploads_only_its_rectangle` (also: a second renderer sees a change the first already uploaded) |
| G4 | 1.75 | Minimap into its slot (A2.4): `reserve_minimap`, `set_minimap_image`, `Ui::minimap` draws from the slot; remove the minimap texture. Call sites `hud.rs` 251-306 and the tests that call `set_minimap`. | `sf_ui/src/minimap.rs`, `ui.rs`, `gpu.rs`, `lib.rs`; `sf_game/src/hud.rs`; `sf_ui/tests/{minimap_textures,ui_screenshot}.rs`; `sf_game/tests/fog_screenshot.rs:587-590`, `harvest_minimap_cost.rs:154-162` | `minimap_textures` rewritten: "200 fog updates and a second map allocate nothing in the atlas after the slot, and each uploads at most 258 x 258 texels"; `ui_screenshot::{minimap_draws_every_cell_where_it_is, minimap_shows_the_baked_terrain, minimap_draws_unit_dots_and_the_field_of_view_frame}` with unchanged asserts; new unit test `the_slot_repeats_the_image_edge` |
| G5 | 0.75 | The full-frame pin. New module `crates/sf_game/tests/gpu/hud_draw_calls.rs` (`mod` line in `tests/gpu/main.rs`, row `sf_game gpu::hud_draw_calls gpu - -`): a frame built like `Hud::frame` (sidebar with pictures, top bar, strips, minimap with dots and polygon, rings and bars in the world layer, a cursor, then the pause menu over it) = **1 draw**; 200 more frames with fog updates: atlas stays 1024 x 1024, `dropped_glyphs() == 0`. Update `ui_screenshot::the_ui_draw_calls_of_a_game_frame_are_pinned` 4 to 1 and `:482` to `== 1`. | as named, `scripts/test-tiers.tsv` | the new test |
| G6 | 0.5 | `Hud::new` reserves 1024; stale comments (`draw.rs` and `atlas.rs` headers, h's "two batches" note in `draw_items`); `harvest_minimap_cost` prints the new upload size. | `hud.rs`, comments | `ui.rs` test `the_atlas_is_1024_wide_and_a_fresh_ui_takes_512_kib` unchanged; new `hud` test `the_game_ui_reserves_1024_square` |
| G7 | 0.5 | Equality proof: compare G0's pictures with the same tests now (max channel difference per picture; target 0). Run and record the two mutations: (a) the cursor quad through a second bind group or batch: G5 fails; (b) `set_minimap_image` marks the whole atlas: `a_small_change_uploads_only_its_rectangle` and `minimap_textures` fail. | - | PR table |
| G8 | 0.5 | Docs (`docs/rules/ui_theme.md`: section "One atlas, one draw"; `sidebar.md` Performance; `docs/progress.md`), pictures, proof run (A5). | docs | - |

Total 7.0 h.

## A4. Rules g changes

| Rule | Was | Becomes | Used by | Pinned today |
|---|---|---|---|---|
| UI draw calls per frame | one per texture batch, per list | 1 | `UiRenderer::render` | parts only (A1); g adds the whole-frame pin |
| Minimap texture | own texture, 1 creation per size | one atlas slot, 0 textures | `hud.rs:251-306`, 4 test files | `minimap_textures.rs` (rewritten) |
| Atlas upload | whole image on any change | changed rectangles | `gpu.rs:340-356`; `sf_cutscene` has its own upload (untouched) | none; g adds one |
| Colour pictures | separate bind group | vertex mode | `cursor.rs:225`, h's `Ui::sprite` | `cursor.rs:356-357` (rewritten), `cursor_screenshot` |
| Game atlas height | 128, growing | 1024 reserved | `Hud::new` | `ui.rs:1119` stays for a fresh `Ui` |
| Public API | `Texture::Minimap`, `UiRenderer::{set_minimap, minimap_textures_created}` | removed; new `Ui::{reserve_minimap, set_minimap_image, reserve_atlas_height}`, `Atlas::{write, reserve_height}`, `UiRenderer::uploaded_texels` | `sf_game` only | compile |

No click target, hotkey, minimap input, placement, fog or cursor **rule** changes. `Ui::minimap`'s input path
(`area`, `MinimapGeometry`, `minimap_input.rs`) is not touched. The fog image content (`Minimap::set_fog`,
`minimap_fog.rs`, `minimap_paint.rs`) is not touched; only where its bytes are uploaded.

## A5. Pictures, pins and the picker

- Golden PNGs changed: **none** (`sf_ui` and `sf_game` have no goldens; `sf_render/tests/golden` is not reached).
- Pictures expected **byte-equal** (software adapter): everything drawn by the targets below. If a picture differs
  by one level at a minimap edge on lavapipe or WARP, report it as a gap; do not loosen an assert.
- Pins that move: `ui_screenshot.rs` 482, 678, 762; `cursor.rs` 356-357; `minimap_textures.rs` (whole test).

Proof run (slot letter as given by the orchestrator):

```
python -I scripts/pick_tests.py --base origin/join/look-v2 --run --slot a \
  --also sf_ui/ui_screenshot --also sf_ui/minimap_textures \
  --also sf_game/gpu::hud_draw_calls --also sf_game/gpu::cursor_screenshot \
  --also sf_game/gpu::selection_screenshot --also sf_game/gpu::sidebar_screenshot \
  --also sf_game/gpu::menu_screenshot --also sf_game/gpu::match_screenshot \
  --also sf_game/gpu::money_screenshot --also sf_game/gpu::production_screenshot \
  --also sf_game/gpu::power_screenshot --also sf_game/gpu::repair_screenshot \
  --also sf_game/gpu::build_screenshot --also sf_game/gpu::harvest_screenshot \
  --also sf_game/gpu::placement_screenshot --also sf_game/gpu::silo_screenshot \
  --also sf_game/gpu::storage_screenshot --also sf_game/gpu::ore_screenshot \
  --also sf_game/fog_screenshot --also sf_game/harvest_minimap_cost \
  --also sf_cutscene/screenshot
```
plus `python -I scripts/pick_tests.py --check`.

## A6. Screenshots to deliver (`docs/screenshots/wp11.17g/`)

| Picture | Scene | Resolution, flags |
|---|---|---|
| `hud_before_t00100.png`, `hud_after_t00100.png` | real game, `sf_game --match m1_ai --shots DIR --shots-tick 100 --focus 60,275` | `--windowed --resolution 1600x900`, settings file with only `ui_scale: 1.0` (as `wp11.17a/README.md`); before = the join's binary |
| `hud_diff.png` | absolute difference of the pair x 16 | expected black; state the max difference in the README |
| `draw_calls_game_frame.png` | the test's own picture | software adapter |
| `atlas_1024.png` | the atlas dumped by the G5 test after warm-up (alpha as grey) | shows the packing and the free room |

README: the printed draw-call count and `uploaded_texels` of a fog update, before and after.

## A7. Risks

1. **Byte equality rests on two details**: the sRGB view inside the same bind group, and the repeated edge of the
   minimap slot. Two views of one texture are used today in two bind groups; inside one group it was not verified.
   If a backend refuses it, decode in the shader for mode 1 and document the edge differences of the cursors.
2. Vertex grows 20 to 24 bytes: +20 % vertex upload. Negligible at a few thousand quads; `sidebar_cost` (timing) may
   print slightly more.
3. The log-based upload has a quiet failure mode (a stale list shows old glyphs). G3's two-renderer case covers it.
4. A UI scale change in the settings packs every glyph again at the new size and the packer never frees: the 1024
   reserve can be passed after several changes. Not new; g's "no growth" pin is for one scale. Say so in the doc.
5. h is in progress: if its `Ui::sprite` changes shape, G1 follows it.

## A8. Open questions (g)

| # | Question | Recommendation |
|---|---|---|
| G-Q1 | Atlas fixed at 1024 x 1024 in the game (4 MiB) or left growing from 128? | Reserve 1024 in `Hud::new`; keep 2048 as overflow that a test proves unused. The hud-plan says "1024 from the start". |
| G-Q2 | "At most 2" or exactly 1 as the hard pin? | Pin `== 1`. Nothing in the design needs a second call; a looser pin hides a regression. |
| G-Q3 | Egui debug panels counted? | No (own pass, developer only), as the hud-plan says. |
| G-Q4 | Ore repaint (`paint_cells`): upload the whole slot or only the changed rows? | Whole slot (68k texels, same as today). Rows only if `harvest_minimap_cost` shows a need. |
| G-Q5 | Remove `UiRenderer::set_minimap` or keep a wrapper? | Remove; all call sites are in this PR. |

---

# Part B. WP11.17i `wp/11.17i-hud-deck` (14 h, mark **[xhigh]** in PLAN.md)

Goal: the layout of `hud-plan.md` §3.1. Minimap block bottom left with the selection slot beside it, build deck
600 x 184 bottom right with 8 x 2 tiles, clusters at the top corners, the bottom middle and both flanks open,
developer numbers behind `--debug-ui`, the HUD inside a centred 16:9 frame on wider windows with a setting, coverage
at most 14 % at 1920 x 1080 and 16.5 % at 1536 x 864 (scale 1.0).

## B1. What exists today (fa05b6cd; h's changes from 530ecf2b where named)

| Element | Where | Rule or constant |
|---|---|---|
| Top bar 520 x 32 centred, narrowed beside the column; fps, units, "N selected"/"inspecting", tick; Dots button | `hud.rs:28-35, 61-69, 334-352, 426-435` | `top_bar_width`; test `the_top_bar_does_not_reach_over_the_sidebar` (`hud.rs:650-677`) |
| Strips under it: replay line, verdict, build line, save notice | `hud.rs:356-399`; `verdict_fit` `:40-55` | `menu_look.ron` `replay.*`; test `the_verdict_strip_fits_its_text` |
| Minimap 200 x 200 bottom right, margin 6 logical (**not** clamped to the edge band) | `hud.rs:31-32, 437-469` | click or drag sets the camera focus (`:467`) |
| Sidebar column 200 wide on the right edge: credits, power, Repair/Sell/Loop, 4 tabs (2 x 2), grid 2 wide, wheel scroll | `sidebar_layout.rs:62-153` (`layout`), `:156-198` (`slot`, `hit`), `:200-218` (scroll); `sidebar_view.rs:149-229` (`frame`) and the draw functions after it; `assets/config/sidebar.ron`; `sf_data::sidebar_look` | margin = max(`margin_px` x scale, edge band); `bottom_reserve_px` 210 over the minimap |
| With h: `frame_with_pictures`, `draw_items` in three passes, `draw_tile_under`, `Hud::set_sidebar_pictures` | `sidebar_view.rs`, `sidebar_pictures.rs`, `hud.rs` at 530ecf2b | pictures 60 x 44 (also 120 x 88, 192 x 144 on disk) |
| Credits readout without sidebar: panel top right | `money_view.rs:49-70` | `money_look.ron` |
| Production readout: panels at the left edge | `production_view.rs:282-300` (`draw_panel`, `Anchor::TopLeft`) | `production_look.ron` |
| Mission messages: top centre, `top_px` 230, width 560 | `mission_notes.rs:149-175` | `mission_look.ron` |
| Result banner and its buttons | `match_view.rs:88-140`, `hud.rs:412-425` | `match_look.ron` |
| Pointer rules: every panel blocks; the runner asks `pointer_over_ui`, `wheel_consumed`, `middle_captured` | `sf_ui/src/ui.rs:285-345`; `runner.rs:1755, 1786, 1823, 1996, 2067, 2093, 3976, 4163` | tests `ui.rs:748-970` |
| Camera centring calls | `runner.rs:786` (match opens on the base, or saved camera, or `--focus`), `:1895` (group double tap), `:3921` (mission camera), `hud.rs:467` (minimap) | all centre on the window centre |
| `--debug-ui` | `args.rs:402` sets `o.panels` (the F1 egui panels) | the panel already shows fps (`debug_ui.rs:252`) and "ticks run" (`:431`) |
| Settings | `settings.rs:51-70` (`ui_scale`, `palette`, ...); `menu_look.ron` `ui_scales: [0.75, 1.0, 1.25, 1.5, 2.0]` | no HUD setting, no 21:9 rule |
| No flag hides the HUD | `args.rs` (flags at 330-615) | - |
| e2e | `scripts/menus_e2e.py:255-257, 272-275`: the first tile at (1125, 163) and (1125, 168) in a 1280 x 720 window | fixed coordinates |
| Tests that build the column through `sidebar_layout::layout` | `tests/gpu/sidebar_screenshot.rs:265-465`, `power_screenshot.rs:269-315`, `repair_screenshot.rs:327-343`; `tests/sidebar_cost.rs:131-146` (100 < quads < 500) | - |
| Golden HUD picture | none; `sf_game` has no `tests/golden/` | - |

## B2. Layout numbers (logical px at scale 1.0; from the hud-plan, inner sizes worked out here)

HUD frame F: the window when its aspect is at most 16:9 or the setting "HUD at screen edges" is on; else the centred
16:9 rectangle of the window's height. Margin 8 from the frame, and never less than the edge band (4 physical px)
from the window.

| Block | Full (frame height >= 900 logical) | Compact (below 900) |
|---|---|---|
| Minimap block, bottom left | 248 x 256: strip 24 on top (Dots toggle 60 x 20 at its right), bed 248 x 232, map 232 centred | 216 x 224: strip 24, map 200 |
| Selection slot, right of it, gutter 8, bottom aligned | 520 x 160 | 440 x 136 |
| Group-tab row above the slot (reserved; drawn by j) | 360 x 20, 8 above the slot | 324 x 18 |
| Build deck, bottom right | 600 x 184: pad 6, rail 72 (3 plates 72 x 52, gap 8), gap 8, tab row 28 (4 tabs of 124, gap 4), gap 4, grid 8 x 2 tiles of 60 x 68, gap 4. Check: 6+72+8+508+6 = 600; 6+28+4+68+4+68+6 = 184 | 532 x 160: pad 5, rail 70 (plates 70 x 46, gap 6), gap 8, tab row 22 (tabs 108), tiles 52 x 60. Check: 5+70+8+444+5 = 532; 5+22+4+60+4+60+5 = 160 |
| Tile | well 60 x 44, strip 24 (price left, percent or word right), bar 5 on the well's lower edge, badge top right, loop sign top left, key slot bottom right (empty until 11.17k) | well 52 x 38, strip 22 |
| Resources plate, top right | 288 x 36: credits (figure role) left, power bar with "made / used" right | 264 x 32 |
| Mission cluster, top left | 260 x 28 clock line + 20 per message line | 240 x 26 + 18 |
| Notice strip, top centre | 480 x 26 per line, max 3 lines | 420 x 24 |

Rectangles at the three pinned sizes (x, y, w, h):

| Block | 1920 x 1080 | 1536 x 864 (compact) | 3440 x 1440 (frame x 440..3000, full) |
|---|---|---|---|
| Minimap block | 8, 816, 248, 256 | 8, 632, 216, 224 | 448, 1176, 248, 256 |
| Selection slot | 264, 912, 520, 160 | 232, 720, 440, 136 | 704, 1272, 520, 160 |
| Deck | 1312, 888, 600, 184 | 996, 696, 532, 160 | 2392, 1248, 600, 184 |
| Resources | 1624, 8, 288, 36 | 1264, 8, 264, 32 | 2704, 8, 288, 36 |
| Mission cluster | 8, 8, 260, 28 | 8, 8, 240, 26 | 448, 8, 260, 28 |
| Open middle (slot to deck) | 528 | 324 | 1168 |

The hud-plan's table gives the compact selection slot y as 728; with height 136 and margin 8 it is 720. Use 720.

Coverage (standing blocks, scale 1.0). 1920 x 1080 with the slot filled: 63,488 + 83,200 + 110,400 + 10,368 + 7,280
= 274,736 = 13.2 % (13.6 % with j's group tabs). 1536 x 864: 48,384 + 59,840 + 85,120 + 8,448 + 6,240 = 208,032 =
15.7 % (16.1 % with tabs). Under the budget. The notice strip and message lines are transient and not counted; say
so in `hud.md`.

**Sizes the hud-plan did not cover (decide before building; I-Q1 and I-Q2):**

| Window, scale | Problem | Proposed rule |
|---|---|---|
| 1280 x 720, scale 1 (the e2e size) | compact; minimap 8..224, deck 740..1272; a 440 slot would leave 68 px open | slot width = min(440, deck.x - 300 - slot.x) = 208; under 160 no slot is offered |
| 800 x 600, scale 1 | minimap 8..224, deck 260..792: fits, no slot | as above |
| 800 x 600 at scale 1.25 to 2; 1536 x 864 at scale 2 | logical window under 780 x 440: the blocks overlap | **fit rule**: the HUD is laid out at `min(scale, window_w / 780, window_h / 440)`; it stops growing instead of overlapping. Text keeps the 12 px floor (`Ui::text_size`) and the #267 rule "what gives way when text does not fit" |

e2e numbers at 1280 x 720, scale 1, compact: deck 740, 552, 532, 160; first tile 823, 583, 52, 60 (centre
**849, 613**); tab i at x = 823 + 112 i, y 557, 108 x 22 (Infantry centre **989, 568**); rail plates at x 745,
y 557 + 52 i, 70 x 46. Hand arithmetic; the layout test prints them and the script uses the same constants.

## B3. Design decisions

1. New pure module `crates/sf_game/src/hud_layout.rs`: `layout(window: Rect, scale, look: &HudLook, edge_band_px,
   frame_mode) -> HudLayout` with `frame`, `metrics` (Full or Compact), `minimap {block, strip, map, dots}`,
   `selection_slot: Option<Rect>`, `group_tabs: Option<Rect>`, `deck`, `resources`, `mission`, `notice`, and
   `play: Rect` (the window minus the deck's height at the bottom). No `Ui`, no drawing. Numbers in a new
   `assets/config/hud.ron` (`sf_data::hud_look`, `deny_unknown_fields`, embedded, pinned).
2. `sidebar_layout::layout` becomes the **deck's inner layout**: `layout(deck: Rect, resources: Rect, scale, look,
   metrics) -> Layout`. `Layout` keeps its fields (`column` = the deck block; `money` and `power` now inside the
   resources plate; `tools` and `repeat` = the three rail plates; `tabs`, `area`, `tile`, `gap`, `columns` 8,
   `rows_visible` 2). `Hit` and `Layout::hit` keep their meaning; `hit` answers `None` outside the deck. `slot`,
   `clamp_scroll`, `scrolled` unchanged. `sidebar.ron` loses `width_px`, `margin_px`, `bottom_reserve_px`,
   `tab_columns`, `tile_columns` and the heights (they move to `hud.ron`); colours and words stay.
3. Every drawn block is a blocking panel (as `Ui::panel` today): deck, minimap block, resources plate, mission
   cluster and notice strip while they show. The selection slot blocks only when something is drawn in it.
4. Interim content of the selection slot (until 11.17j): the production readout's lines (today's left-edge panels)
   under a header "N selected" / "inspecting". Nothing selected and no factory: the slot is not drawn.
5. Developer numbers: fps, units and tick leave the HUD. The F1 / `--debug-ui` egui panel already shows fps and
   ticks; add the unit count there (`debug_ui.rs` `PanelData`). No new flag.
6. Camera centring on the play rectangle: helper `hud_layout::focus_for(camera, target, play) -> DVec2` = target
   minus (ground point under the play centre minus ground point under the window centre), with
   `Camera::ground_point` (`sf_render/src/camera.rs:350`). Used for: group double tap (`runner.rs:1895`), mission
   camera (`:3921`), minimap click and drag (`hud.rs:467`), the match opening on the base (`:786`, only the `focus`
   branch). **Not** for `--focus` and not for a loaded game's saved camera (`save_tests.rs:337, 426` pin those).
   The minimap's view polygon stays the true window.
7. `--no-hud` (`args.rs`): `Hud::frame` builds nothing but the menu; for look shots and the Gemini bases.
8. Setting `hud_edges: bool` (default false) in `settings.rs`; one row "HUD position: Centred / Screen edges"
   appended **last** on its settings tab so no existing row moves (`menus_e2e.py:351-370` clicks fixed rows); words
   in `menu_look.ron`. Only has an effect above 16:9.
9. Tabs: steel plates with a word (no pictogram: there is no pictogram art and none may be borrowed). Hit size
   124 x 28 (108 x 22 compact) is under the 44 x 40 minimum in height: list it in `hud.md` as an exception next to
   the group tabs. Rail plates and tiles meet the minimum.
10. Golden: `crates/sf_game/tests/golden/hud_m1_1920.png`, made on the software adapter (`SF_UPDATE_GOLDEN=1`,
    never with `SF_TEST_GPU=hardware`). Compared **only inside the HUD blocks** (the layout's rectangles), with the
    tolerance the `sf_render` goldens use; the 3D scene outside is not compared, so a look change on the field does
    not move this golden.

## B4. Build steps

| # | h | What | Files | Test that pins it |
|---|---|---|---|---|
| I0 | 0.5 | Branch from the join with the #267 fix, h and g in. `hud.ron` and `sf_data::hud_look` (B2 numbers, both metric sets, fit minimum 780 x 440, open middle 300, the two budgets). Licence row for the new config. | `assets/config/hud.ron`, `crates/sf_data/src/hud_look.rs`, `sf_data/src/lib.rs`, `assets/LICENSES.md` | `hud_look::tests::the_shipped_look_is_pinned`, `an_unknown_field_is_refused` |
| I1 | 2.0 | `hud_layout.rs` (B3.1, the fit rule, the slot rule, frame modes, `play`, `focus_for`). | `crates/sf_game/src/hud_layout.rs`, `hud_layout/tests.rs`, `lib.rs` | `the_blocks_stand_where_the_table_says` (B2's three sizes, exact); `no_two_blocks_overlap_and_all_lie_in_the_frame` and `no_block_reaches_the_edge_band_on_any_side` (1920x1080, 1536x864, 3440x1440, 1280x720, 800x600 at scales 0.75, 1, 1.25, 1.5, 2); `coverage_stays_under_the_budget`; `the_open_middle_is_at_least_300` (where a slot is offered); `compact_metrics_switch_on_below_900`; `a_wide_window_keeps_the_hud_in_16_9_unless_the_setting_says_edges`; `a_window_too_small_shrinks_the_hud_instead_of_overlapping`; `focus_for_puts_the_target_at_the_play_centre` |
| I2 | 1.5 | Deck inner layout (B3.2). Re-point the 11 tests of `sidebar_layout/tests.rs` at the deck (names kept where the meaning holds; `the_column_lies_on_the_right_edge_above_the_minimap` becomes `the_deck_lies_bottom_right`). | `sidebar_layout.rs`, `sidebar_layout/tests.rs`, `sf_data/src/sidebar_look.rs`, `sidebar.ron` | those 11, plus **the hit-test table**: at the 5 sizes x 5 scales, the centre and four corners of every tab, rail plate and visible tile give the expected `Hit`; 1 px outside the deck gives `None`; a point in the open middle and in the 4 px band on each edge is never the UI's |
| I3 | 2.5 | Deck drawing: tiles (well with h's picture or the coloured fallback, strip, bar, badge, loop sign, empty key slot, chosen ring with brackets, hover), tabs, rail plates (the fix round's `ButtonState::Lit`), resources plate (credits figure, power bar with made / used, low state), wheel scroll over the deck, empty-tab hint over the grid. Drop h's three-pass split if g made it pointless. | `sidebar_view.rs`, `sidebar_view/tests.rs`, `money_view.rs` (the crowd scene's credits into the same plate) | the 23 tests of `sidebar_view/tests.rs` kept by name and re-pointed; new `every_field_of_the_model_reaches_the_screen` (credits, power, tools, tabs, each item's price, progress, count, waiting word, loop sign, chosen ring, empty hint); the fix round's `no_two_texts_meet...` and `no_sidebar_text_is_under_12_...` at both metric sets and every offered scale |
| I4 | 1.5 | `hud.rs`: remove the top bar, `top_bar_width`, `EDGE`, `MINIMAP_SIZE`; notice strip (replay line, verdict with `verdict_fit`, build line, save notice); mission cluster (clock, then `mission_lines`); minimap block with the Dots toggle in its strip (same widget id `toggle-dots`); slot content (B3.4); `--no-hud`; frame mode from the settings. `mission_notes::draw` and `production_view::draw_panel` take a rectangle instead of anchoring themselves. | `hud.rs`, `mission_notes.rs`, `mission_look.ron`, `production_view.rs`, `production_look.ron`, `match_view.rs` (banner clear of the notice strip), `debug_ui.rs` (unit count) | `hud.rs` tests: `the_verdict_strip_fits_its_text` kept; `the_top_bar_does_not_reach_over_the_sidebar` replaced by `the_notice_strip_stays_between_the_top_clusters`; `the_production_readout_is_drawn_once_per_frame` kept; new `the_player_hud_shows_no_developer_numbers`, `no_hud_draws_nothing_but_the_menu` |
| I5 | 1.0 | Runner hooks (B3.6), `--no-hud` and the setting passed to the HUD. Keep the `runner.rs` diff to the four call sites and the option. | `runner.rs`, `args.rs` | `args` parse test for `--no-hud`; runner test `a_group_double_tap_centres_in_the_play_rectangle`; `save_tests` 337 and 426 unchanged |
| I6 | 0.75 | Setting `hud_edges` and its menu row (B3.8). | `settings.rs`, `menu.rs`, `menu_view.rs`, `menu_look.ron`, `docs/rules/menus.md` | settings round trip; an old settings file without the field loads (default); a `menu_view` test that no earlier row of the tab moved |
| I7 | 1.25 | GPU tests. Re-point the rectangles of `gpu::{sidebar,power,repair}_screenshot`; `match_screenshot:191` and `money_screenshot:252` (credits plate); `production_screenshot:270, 469`. New module `tests/gpu/hud_screenshot.rs` (`mod` line, row `sf_game gpu::hud_screenshot gpu - -`): the golden (B3.10); measured coverage in pixels at 1920x1080 and 1536x864 under the budget; accent share of HUD pixels at most 3 %; pictures at the sizes of B7 saved for the PR. `sidebar_cost`: measure the quads of 16 tiles with plates, then pin with about 25 % room. | as named, `tests/gpu/main.rs`, `tests/golden/hud_m1_1920.png`, `scripts/test-tiers.tsv`, `tests/sidebar_cost.rs` | the tests themselves |
| I8 | 1.0 | e2e: tile and tab points from named constants (B2) instead of (1125, 163); new scenario "hud": click a tab, queue a unit from a tile, right-click cancels it, click the minimap (camera moves), press in the open middle (a selection starts), press on the deck (none starts); each also with the pause menu open (nothing happens). | `scripts/menus_e2e.py` | the script |
| I9 | 1.0 | `docs/rules/hud.md` (new: layout, frame, metrics, fit and slot rules, play rectangle, edge band on four sides, exceptions to 44 x 40, what blocks, what the budget counts); `sidebar.md` cut down to the deck's content, pointing to it; `cursor.md`, `camera.md`, `docs/rules/README.md`; PLAN.md rows 11.17a, g, h, i; `docs/progress.md`. Mutations run and recorded: a block reaching into the band; compact metrics never switching on; centring ignoring the play rectangle; the tile grid off by one column. | docs | PR table |
| I10 | 1.0 | Proof run (B6), pictures (B7). | - | - |

Total 14.0 h. Stop rule: if I3 passes 3.5 h, ship tabs and rail as plain plates and list the polish as a gap for
the look gate; do not cut I1, I2 or the hit-test table.

## B5. Rules i changes

| # | Rule | Was | Becomes | Used by | Pinned today |
|---|---|---|---|---|---|
| 1 | Click targets of tabs, items, Repair/Sell, Loop | column on the right, grid 2 wide | deck bottom right, grid 8 x 2, rail at its left | `Layout::hit` in `sidebar_view::frame` (`sidebar_view.rs:205-226`) | `sidebar_layout/tests.rs` (`a_click_hits_the_tab_the_item_or_the_column` and 10 more), `sidebar_view/tests.rs` (the press tests, tool and repeat tests), `gpu::{sidebar,power,repair}_screenshot`, `menus_e2e.py:255-275` |
| 2 | What a click does (commands) | `Item::click`, `Action` | **unchanged** | `runner.rs:2217` | `sidebar/tests.rs`; must stay green untouched |
| 3 | Areas that take the pointer | top bar, strips, column, minimap, readouts | deck, minimap block, resources plate, mission cluster, notice strip, slot when drawn | `runner.rs:1823` (selection, drag box), `1996` (orders), `2067` (repair/sell mode), `2093` (placement), `3976` (cursor), `4163` (click sound) | generic in `sf_ui/src/ui.rs:850-950`; per place in `sidebar_view/tests.rs` (`a_press_on_the_column_between_the_parts_...`); the field side only by e2e |
| 4 | Edge band | column: margin >= band (right, top). Minimap and top bar: 6 logical px, **not clamped** (under the band below scale 0.67) | every block >= max(8 x scale, band) on all four edges | `hud_layout`; `cursor.md` row 1 (the band wins) | `the_sidebar_never_covers_the_edge_scroll_band`, `the_edge_band_and_the_sidebar_do_not_fight` (right edge only); bottom and left: not pinned |
| 5 | Minimap input | 200 x 200 bottom right; click or drag = focus | 232 (200 compact) bottom left; focus through `focus_for` | `hud.rs:437-469` only; `Ui::minimap` itself unchanged | geometry and input in `sf_ui/tests/minimap_input.rs` (own frame, unaffected); the HUD's position and the camera move: **not pinned** (i adds a unit test and e2e) |
| 6 | Dots toggle | button in the top bar | in the minimap strip, same id | `hud.rs:426-435` | none found (not searched exhaustively) |
| 7 | Wheel | over the column scrolls items; over any panel it is not a zoom | over the deck scrolls items | `sidebar_view.rs:168-183`; `runner.rs:1755` | `the_wheel_scrolls_the_items_over_the_column_only`, `a_scroll_past_the_end_...` |
| 8 | Hotkeys | - | **none changes**. B, U, I, O, G, group keys, F1 stay. The key slot on a tile is empty until 11.17k | `input.ron` | untouched |
| 9 | Placement mode | ghost hidden and no placing while the pointer is over the UI; build line under the top bar | same rule, new areas (the right flank is now field, the bottom corners are UI); build line in the notice strip | `runner.rs:2093-2098`, `build_mode.rs`, `placement_view.rs` | `placement_view/tests.rs`, `the_sidebar_chooses_a_structure_by_kind_and_the_click_places_that_kind`, `gpu::placement_screenshot`, `gpu::build_screenshot` |
| 10 | Fog | minimap image; dots and ghosts by `fog_view::minimap_dots` | **unchanged**; only the block's place | `hud.rs:445-457` | `minimap_fog.rs`, `fog_screenshot` (own frame) |
| 11 | Tab follows the selection (WP6.9) | `Hud::show_sidebar_tab` | unchanged | `runner.rs:2045` | `rally/tests.rs` |
| 12 | Camera centring | window centre | play rectangle, for the four actions of B3.6 | `runner.rs:786, 1895, 3921`, `hud.rs:467` | `selection/tests.rs::a_double_tap_centres_on_the_group_...` pins the point returned, not where it lands on screen; the saved camera is pinned by `save_tests.rs:337, 426` (kept exact) |
| 13 | Top bar width | `top_bar_width` | removed | `hud.rs:334` | `the_top_bar_does_not_reach_over_the_sidebar` (replaced) |
| 14 | Developer numbers | in the top bar | F1 panel only | `hud.rs:339-351`, `runner.rs:3924` | none |
| 15 | Mission messages | top centre at y 230, own back | lines in the top-left cluster | `mission_notes.rs:149`, `mission_look.ron` | its unit tests were not read |
| 16 | Credits readout without sidebar; production readout | top right panel; left-edge panels | resources plate; selection slot | `hud.rs:575-600` (`draw_panels`) | `gpu::money_screenshot`, `gpu::match_screenshot`, `gpu::production_screenshot`, `hud.rs` test 3 |
| 17 | Sidebar quad bound | 100 < quads < 500 | restated after measuring | `tests/sidebar_cost.rs:131-146` | yes |
| 18 | Double click "same kind in view" | the whole window (`runner.rs:1868`) | unchanged (units under the deck count as in view); note it in `hud.md` | - | `selection/tests.rs` |
| 19 | Simulation, commands, checksums | - | **untouched** | - | headless scenarios stay green with no new `.expected` |

## B6. Pictures, pins and the picker

- New golden: `crates/sf_game/tests/golden/hud_m1_1920.png`. No existing golden changes.
- GPU targets whose pictures and rectangle asserts change: `gpu::sidebar_screenshot`, `gpu::power_screenshot`,
  `gpu::repair_screenshot`, `gpu::build_screenshot`, `gpu::harvest_screenshot`, `gpu::placement_screenshot`,
  `gpu::silo_screenshot`, `gpu::storage_screenshot`, `gpu::match_screenshot`, `gpu::money_screenshot`,
  `gpu::production_screenshot`.
- Expected unchanged, to be run: `gpu::menu_screenshot`, `gpu::cursor_screenshot`, `gpu::selection_screenshot`,
  `gpu::hud_draw_calls` (g's pin must still be 1), `fog_screenshot`, `harvest_minimap_cost`, `sf_ui/ui_screenshot`.

```
python -I scripts/pick_tests.py --base origin/join/look-v2 --run --slot a \
  --also sf_game/gpu::hud_screenshot --also sf_game/gpu::hud_draw_calls \
  --also sf_game/gpu::sidebar_screenshot --also sf_game/gpu::power_screenshot \
  --also sf_game/gpu::repair_screenshot --also sf_game/gpu::build_screenshot \
  --also sf_game/gpu::harvest_screenshot --also sf_game/gpu::placement_screenshot \
  --also sf_game/gpu::silo_screenshot --also sf_game/gpu::storage_screenshot \
  --also sf_game/gpu::match_screenshot --also sf_game/gpu::money_screenshot \
  --also sf_game/gpu::production_screenshot --also sf_game/gpu::menu_screenshot \
  --also sf_game/gpu::cursor_screenshot --also sf_game/gpu::selection_screenshot \
  --also sf_game/fog_screenshot --also sf_game/harvest_minimap_cost \
  --also sf_ui/ui_screenshot
```
plus `python -I scripts/pick_tests.py --check`, and `scripts/menus_e2e.py` where a display is available (else say
so in the PR). `sidebar_cost` and the lib tests are picked by themselves (fast tier, touched crate).

## B7. Screenshots to deliver (`docs/screenshots/wp11.17i/`)

Real game unless noted; settings file with only `ui_scale` (and `hud_edges` where named); no `SF_TEST_GPU`.

| Picture | Scene | Resolution, flags |
|---|---|---|
| `hud_1920_before.png`, `hud_1920_after.png` | `sf_game --match m1_ai --shots DIR --shots-tick 100 --focus 60,275` | 1920 x 1080 physical, scale 1.0 (`--windowed --resolution 1600x900` on the 120 % desktop, as 11.17a); before = the join's binary |
| `hud_1536.png` | same scene, from the GPU test (`hud_screenshot`, software adapter, `SF_SAVE_SHOTS`) | 1536 x 864, compact metrics |
| `hud_3440_centred.png`, `hud_3440_edges.png` | same, from the GPU test | 3440 x 1440, setting off and on |
| `hud_1280.png` | same, from the GPU test | 1280 x 720 (the e2e size; shows the narrow slot rule) |
| `hud_scale_075.png`, `hud_scale_200.png` | same | 1920 x 1080 at UI scale 0.75 and 2.0 (floor and fit rule) |
| `hud_selected_factory.png` | a vehicle factory selected and building, one unit queued, Loop lit | 1920 x 1080 |
| `hud_placement.png` | `--build <structure> --build-at <cell>`: ghost on the field, build line in the notice strip | 1920 x 1080 |
| `hud_pause.png` | `--menu pause` over the deck | 1920 x 1080 |
| `hud_none.png` | `--no-hud` | 1920 x 1080 |
| `hud_light_dusk.png`, `hud_fight.png` | `--light dusk`; `--fight` | 1920 x 1080; for the look gate. Snow needs a snow map: name it or say none exists |

README: the measured coverage at both budget sizes, the accent share, the draw-call count, every gap.

## B8. Risks

1. **The hud-plan's numbers do not fit small logical windows** (B2): 1280 x 720 leaves 68 px beside a full slot;
   800 x 600 above scale 1 and 1536 x 864 at scale 2 overlap. The fit and slot rules here are new decisions (I-Q1,
   I-Q2); the hud-plan's hit-test table cannot pass without them.
2. **`hud.rs`, `sidebar_view.rs` and `ui.rs` are edited by four packages in a row**, and h is unpushed and based on a
   join without 11.17a. A late h, or a fix round that reshapes `draw_tile`, costs i a rebase of its largest file.
3. **The first `sf_game` golden**, 1920 x 1080 on two software adapters (lavapipe, WARP): slow to render and
   sensitive to glyph and filter differences. Mitigation: compare only inside the HUD blocks. If the adapters still
   disagree beyond the tolerance, fall back to pixel-count asserts per block, keep the PNG as a picture, and say so.
4. About twenty tests are re-pointed at new rectangles in one PR; a wrong "fix" can hide a regression. Keep test
   names, change only rectangles, and list every moved pin with its cause in the PR table.
5. `runner.rs` is hot (other lanes). Keep to four call sites and one option; merge the join before review.
6. The settings row shifts e2e clicks (`menus_e2e.py:351-370`) if it is not appended last on its tab.
7. Centring on the play rectangle changes what a `--match` shot without `--focus` frames; later pictures of other
   packages made that way differ from older ones. Shots with `--focus` are unaffected.

## B9. Open questions (i)

| # | Question | Recommendation |
|---|---|---|
| I-Q1 | Windows too small for the compact layout (logical under 780 x 440): shrink, overlap or drop blocks? | Fit rule: the HUD lays out at `min(scale, w/780, h/440)`. HUD only (pass the HUD's scale into the views); if that costs more than 1 h, clamp the whole `Ui` while a match is shown and write that down. |
| I-Q2 | Selection slot when the window is narrower than 1536 logical? | Slot width = what leaves 300 open, at least 160, else no slot. j lays its forms out in the width it gets. |
| I-Q3 | What fills the slot until 11.17j? | The production readout's lines and "N selected" / "inspecting": nothing sits on the left edge and the slot is exercised. |
| I-Q4 | "Developer numbers behind `--debug-ui`": a HUD line under that flag, or the F1 panel? | The F1 panel (it has fps and ticks; add units). No developer text in the player's HUD at all. |
| I-Q5 | Tab pictograms? | No: words on steel plates. Pictograms need original art and a generator step in `sf_icon_gen`; a small later package. |
| I-Q6 | Tabs are 28 (22 compact) px high, under the 44 x 40 minimum. | Accept as a listed exception (the hud-plan's own number; keys come in 11.17k). A 40 px tab row costs 12 px of deck height and about 0.4 % coverage. |
| I-Q7 | Does the match-opening focus on the base use the play rectangle? | Yes; `--focus` and loaded games stay exact. |
| I-Q8 | The golden compares the whole frame or only the HUD blocks? | Only the blocks (B3.10). |
| I-Q9 | Wheel scroll kept with 16 visible tiles? | Keep the code and its tests; whether any tab has more than 16 items was not counted. |
| I-Q10 | Objectives list and clock in the mission cluster? | Clock and the timed messages. No objectives list: the mission data has no source for it (hud-plan §6). |
| I-Q11 | Does the coverage budget count the notice strip and message lines? | No (transient). The budget is for the standing blocks, as the hud-plan summed them. |
| I-Q12 | 1536 x 864: logical at 125 % or physical? | Unknown (hud-plan §6). Pin both: 1536 x 864 at scale 1 and 1920 x 1080 at 1.25. |

---

## 2. Totals

| Package | Hours | Builder |
|---|---|---|
| 11.17g `ui-one-draw` | 7.0 | Opus medium |
| 11.17i `hud-deck` | 14.0 | Opus medium, [xhigh] row in PLAN.md |
| Together | 21.0 | after the #267 fix round (about 4.25 h + 2 h display face) and 11.17h |

## 3. Not verified

- Nothing was compiled or run. Hours are estimates.
- 11.17h was read at a local, unpushed commit (530ecf2b); it can still change.
- Whether one bind group may hold two views of one texture with different formats on every backend in use (A7.1).
- Whether pictures are byte-equal after g on lavapipe and WARP; the plan measures it.
- Atlas occupancy (about 40 %) is arithmetic; the cursor size was taken as 32 px from `cursors.ron`.
- Item counts per tab; whether `mission_notes` and `money_view` have unit tests that pin their anchors.
- Which CI job runs `menus_e2e.py`, and its window size (taken as 1280 x 720 from the click coordinates).
- The e2e coordinates in B2 are hand arithmetic from this plan's inner sizes.
- Whether the match clock is available to the HUD outside the result banner. If it is not, it must come from the
  snapshot the runner already has, never from a new sim field.
- Which settings tab takes the "HUD position" row, and whether a snow map exists for the look-gate frames.

## Decisions by the orchestrator (18-12-2026)

All open questions are settled as recommended in this file. Two notes:

- Developer numbers go in the F1 panel only. This replaces the earlier `--debug-ui` flag decision in `hud-plan.md`.
- 1536x864 is the laptop's physical screen at desktop scale 1.2; pin both readings as recommended.

Order stays: #267 fix round, then h rebased onto it, then g, then i.
