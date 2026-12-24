# The UI theme: one look for menus and HUD

Work packages **WP11.17a** (`wp/11.17a-ui-skin`) and **WP11.17n** (the dark steel; it replaced the painted steel and the
canvas of the first). Presentation only: **no `sf_sim` code changed**, no checksum, no layout and no hit rectangle moved
but for two things: the shares of the columns in the list of maps, and the padding of a row (`row.pad_px`), which moves the text in
the campaign, the list of maps and the result of a mission, and moves and narrows the buttons of the first two. Rules in our own words
(clean-room, B5): no art, layout, icon or text from any game; the plates are painted by our own shader; the display
face is an OFL font (below).

Code: `crates/sf_ui/src/{theme.rs, theme/tests.rs, skin.rs, ui.rs, atlas.rs, color.rs, minimap.rs}`; small hooks in
`crates/sf_game/src/{menu_view.rs, sidebar_view.rs, hud.rs}`. Data: `assets/config/ui_theme.ron`, with the same colours in `menu_look.ron` and `sidebar.ron`; `ui.ron` keeps the scale, the text size and the field-of-view colour.

## The look

The same dark blue-grey steel as the HUD (`hud.md`, "Material"): a dark line, a thin bevel that is lit from above, slightly
rounded corners, a very soft vertical shade. Calm on purpose: no wear, no rivets, no stitches. **Gold is for what is chosen and
nothing else** (`theme::tests::only_the_chosen_plate_is_warm`); everything else is cool grey and off-white.

## The plates (`ui_theme.ron` `plates`)

Each is one box that the UI shader paints from a distance field (`sf_ui::BoxLook`, one quad, sharp at any scale), as the
parts of the HUD are. Until WP11.17n they were four generated images in the atlas, drawn by nine-slice in 9 to over 30 quads.

| Plate | Used for |
|---|---|
| `panel` | every panel (`Ui::panel_rect`: the menus, the notes) |
| `row` | the band behind a row of a list (the maps, the saved games); it stands out `row_out_px` round the row, so the name at the left and the button at the right are one line (`Ui::row_band`) |
| `button`, `hover`, `pressed`, `off` | a button by its state |
| `chosen` | the current choice: the open tab, the chosen map: a gold line round a warm plate |
| `primary`, `primary_hover`, `primary_pressed` | the one button of a screen that goes on (Start): light steel with a dark label, 4.5 : 1 at least against a plain button (`the_primary_button_stands_out_from_a_plain_one`) |

A plate under text has no `glow`, no `light` and an opaque paint, so the lightest thing behind the text is a stop of its paint and
the contrast check can read it; a theme that breaks this does not load. While the grain tile is not set (`Ui::set_grain`; the game
sets it) the grain is off.

The atlas is **1024 texels wide**; a fresh UI is 1024 x 128 = 512 KiB of VRAM. The game reserves 1024 x 1024 (4 MiB) and the
minimap image lives in it (section "One atlas, one draw"). The texels are RGBA8 (4 bytes), so after many changes of the window or the scale the atlas may grow once, to 2048 rows: 1024 x 2048 x 4 = **8 MiB** instead of 4 MiB (a sweep over many windows and scales up to 4K uses 1630 rows at its peak).

## Text

* **Colours** (`text`): off-white labels and body text; `ink`, the dark label of a primary button; a cool heading
  colour; a hint colour; `chosen`, the gold of the chosen row's name; a disabled grey; the warning amber.
* **Labels** of buttons are upper case with letter spacing of 6 % of the em (`type_.label_tracking_pct`); a spaced label
  that does not fit its plate (less 8 px each side) is drawn unspaced, and if it still does not fit, as written; and
  when even that is wider than the plate, as written but cut short with "..." (`Ui::fit_label`, `Ui::shorten`). On a
  disabled plate too narrow for the label and the hatch side by side, the hatch strokes stop short of the label's box,
  so only their ends past the label show (`ui::tests::the_hatch_never_crosses_the_label`); a label that fills the plate
  as written can leave no stroke. Menu titles are upper case with 8 % spacing when they fit the panel, headings upper case when they fit their column. A heading row of a menu is drawn at `type_.heading_text_pct` (125 %) of the body size, since the condensed face looks small at the body's size (`the_heading_rows_are_drawn_larger_than_the_body`; the number is pinned in `theme::tests`, 100 to 150 is checked on load).
* **The floor**: no text is drawn under **12 physical pixels**, whatever the UI scale (`type_.min_text_px`,
  `Ui::text_size`); measuring uses the same floor, so a box made for the text still holds it. At UI scale 1.0 every
  text of the menus and the HUD was 12 px or more already, except the sidebar's loop sign (8 px), which now is 12.
  Below UI scale 1.0 the floor makes small texts larger than their boxes were made for; the one place where that made
  two boxes meet (the label of a picture under the loop sign at effective scale 0.5) now hangs the label down from
  under the sign instead of centring it up into it (`sidebar_view::label_rect`).
* **What gives way when text does not fit** (the floor makes text larger than the boxes made for it below UI scale
  1.0; fix round). Nothing is clipped; a text that would not fit is dropped or shortened, the least telling first:
  1. a plate's label is cut short with "..." (above);
  2. on a sidebar item, the state words ("no credits", "low power", the percentage) give way to the price when the two
     do not fit side by side; the bar's colour still tells that the item waits;
  3. on a sidebar item, the picture's label gives way when it does not fit inside the picture (under the loop sign at
     UI scale 0.75); the picture's colour, the count badge and the price still tell the item;
  4. the hint of an empty sidebar tab is cut short with "..." when wider than the column, and gives way when the item
     area is lower than it (UI scale 2 in a 720 p window cuts the column short).
  `sidebar_view::tests::no_two_texts_meet_and_none_leaves_the_column_at_every_offered_scale` and
  `menu_view::tests::every_text_stays_inside_the_panel_at_every_offered_scale` check every text box (`Ui::text_boxes`)
  at every UI scale the settings offer.
* **The display face** (fix round): menu titles and the settings' headings are drawn in **Barlow Condensed SemiBold**
  (SIL OFL 1.1, no reserved font name; `assets/fonts/BarlowCondensed-SemiBold.ttf`, unchanged, 166,692 bytes; licence
  row in `assets/LICENSES.md`). The theme names the face per role (`type_.title_face`, `type_.heading_face`:
  `Display` or `Body`), and the labels of small plates as well (`type_.compact_label_face`: the sidebar's tabs and
  mode buttons, where the body face fell back to "Structures" and "Repair" as written beside "INFANTRY";
  `sidebar_view::tests::the_tab_and_rail_labels_fit` at every offered scale); everything
  else stays Inter Medium. Only the SemiBold weight ships (the Bold file was not
  needed). The glyph cache is keyed by face, so both faces share the one atlas. The face covers printable Basic Latin,
  the Latin-1 Supplement, the euro sign and the typographic apostrophe (`text::tests::the_display_face_covers_the_ui_s_characters`)
  and every character of `menu_look.ron` (`menu_view::tests::the_display_face_covers_every_menu_title_and_heading`).
  The title keeps its 28 px (`menu_look.ron`); a larger title would move the layout.

## Contrast (checked when the theme loads)

`Theme::from_ron_str` refuses a theme in which a text colour does not reach its contrast (WCAG relative luminance)
against the worst paint of the plate it is drawn on (an idle label at its 92 %):

| Text | Plate | At least | Shipped |
|---|---|---|---|
| label | button, hover, pressed, chosen | 7:1 | 7.7, 7.3, 11.1, 7.4 |
| ink | primary, primary_hover | 7:1 | 8.0, 10.9 |
| ink | primary_pressed (held for a moment) | 4.5:1 | 6.6 |
| label (titles) | panel | 7:1 | 10.9 |
| body, heading, hint, warning | panel | 4.5:1 | 9.6, 7.0, 6.6, 7.1 |
| body, chosen | row | 4.5:1 | 9.2, 8.6 |

(`every_text_meets_its_contrast_on_its_plate`, which also asks that every plate but the disabled one has a text that is
checked.) The same is measured on the rendered frame
(`ui_screenshot::rendered_text_meets_its_contrast_on_a_button_and_a_panel`). Disabled text is exempt (as WCAG exempts disabled
controls; it has 4.4:1). Panels are opaque: a translucent one would let a bright field behind it lower the contrast.

## Button states (`states`)

Every state has a **mark besides its colour**, so no state is told by colour alone:

| State | Plate | Mark |
|---|---|---|
| idle | `button` | none |
| hover | `hover`, lighter | a light bar, 4 px, at the left edge |
| pressed | `pressed`, darker and sunk | a 6 px bar; the label one pixel down |
| focus | `hover` | four corner brackets and the bar (no keyboard focus yet) |
| disabled | `off`: dark, flat, without a bevel | three diagonal hatch strokes at the right end; disabled text colour |
| selected | `chosen` | an underline, 3 px, in the accent |
| lit (the chosen map) | `chosen` | the underline and four corner brackets, no bar |

A current choice keeps its underline when it is hovered or pressed (`button_ex` passes `selected` down; fix round), so
hover never hides it; a disabled one has none. `selected.ring` of `menu_look.ron` is not drawn.

**The primary button** has the same marks on its own plates (its bar is dark). In a menu a control that is `lit` and is no
choice gets it (`menu_view::control`), so a screen says which button goes on and no screen has a style of its own
(`menu_view::tests::start_stands_out_from_back_and_every_row_has_its_band`).

`Ui::button_look` draws a state (`Ui::button_look_ex` with a label size, a label colour or the underline of a current
choice); `Ui::button` and `Ui::button_ex` (with `selected`) pick it from the pointer. Marks stay
inside the button's rectangle. The accent, the line under what is chosen, is **gold** (`accents.ochre`); a crimson one exists (`accents`,
`Ui::set_accent`); the game does not set it.

## The HUD

Since WP11.17m-1 the in-game HUD has a material of its own, painted by the shader (`hud.md`, "Material"; `hud_material.ron`), and takes nothing from this
theme but the faces and the 12 px floor. Since WP11.17n the two are of the same steel, with the same numbers for a panel and a block.

## Draw calls

The restyle added quads, not textures: everything new samples the one atlas. The UI of a game-like frame (world layer,
top bar, buttons in each state, a panel column, the minimap with dots and its view frame, a menu panel with buttons over
it) was 4 draw calls before and after WP11.17a; since WP11.17g it is **1** (next section).

## One atlas, one draw (WP11.17g)

* **One atlas.** Everything the UI shows lives in the one RGBA8 atlas, 1024 texels wide: glyphs of both faces, the white
  texel, the signs, the grain of the HUD's steel, the cursors and the minimap image. (The build pictures are layers of a texture array beside it since WP11.17m-1.) The game gives it
  1024 rows up front (`Hud::new`, `ATLAS_ROWS`; 4 MiB of VRAM) and takes the minimap's slot first, so the atlas does not
  grow while the window and the scale stay as they are, and its texture is made once (`hud::tests::the_game_ui_reserves_1024_square`;
  `gpu::hud_draw_calls` runs 200 more frames with fog updates and checks 1024 x 1024 and no dropped glyph). A fresh `Ui`
  (cutscenes, unit tests) still starts at 1024 x 128 and grows by doubling up to 2048. A change of the UI scale packs
  every glyph again at the new size and the packer never frees single pictures. So since WP11.17m-3 the letters and signs **start over** when the window or the scale changes and more than three quarters of the rows are
  taken; what was packed at the start (white, cursors, rings, grain, the slots of the map and of its marks) stays in its place (`Ui::keep_atlas`). Eleven windows at four scales, twice, and a window dragged from 720 to 2160 pixels high
  leave no letter or sign undrawn and make the atlas grow once at most, to 2048 rows, with 1630 in use at the peak (`hud::tests::the_atlas_has_room_after_many_windows_and_scales`); before, the atlas grew, and a sign that found no room at its largest was silently not drawn.
* **The mode per vertex.** A vertex carries `mode` (`Texture::mode`: 0 coverage for glyphs and solid fills, 1 colour for the
  cursors, 2 a box the shader paints from its record in a storage buffer (`sf_ui::plate`), 3 a layer of the picture array (`sf_ui::picture`), 4 the radar map: its picture with the beam over it, from one record in the same buffer (`draw::Beam`); pinned by `draw::tests::coverage_and_colour_quads_share_one_batch`).
  The atlas is bound once with two views: binding 0 plain, binding 2 the sRGB view on an sRGB target (the plain view on
  any other). The fragment shader samples both and keeps one by the mode, so the hardware decodes a colour picture
  before filtering exactly as the second bind group did before; no quad starts a batch.
* **One range.** `UiRenderer::render` writes the world layer's vertices, then the panels', and moves the panels'
  indices past the world layer's vertices while copying: one `draw_indexed`, the world layer still under the panels
  (`ui_screenshot::the_world_layer_is_drawn_under_the_panels`).
* **The minimap in a slot.** `Ui::reserve_minimap(side)` takes `(side + 2)` square once; `Ui::write_minimap` writes
  what was painted of the picture into it with its edge texels repeated one texel outwards, which gives at the image's border what
  clamp-to-edge gave on a texture of its own (`minimap::tests::the_slot_repeats_the_image_edge`). Another image that
  fits reuses the slot; the game takes the largest at the start (`sf_ui::MOST_SIDE`, 418 x 418 with its edge). `Ui::minimap_in` draws it as one radar quad with the slot's origin added to `Minimap::uv`; nothing
  while the image written last has another size. There is no minimap texture any more (`UiRenderer::set_minimap` and
  `minimap_textures_created` are gone).
* **Partial upload.** `Atlas::write` overwrites a rectangle and logs it; the atlas keeps the last 32 changes
  (`atlas::CHANGE_LOG`). A renderer uploads only the rectangles after the revision it holds, or the whole image when
  the log does not reach back that far or the atlas grew; any number of renderers on one `Ui` stay right
  (`ui_screenshot::a_small_change_uploads_only_its_rectangle`). A fog or ore update of the map uploads the texels round the cells that changed
  (`minimap_textures::many_fog_updates_allocate_nothing_and_upload_only_what_changed`; the whole slot, 258 x 258 texels, before WP11.17m-3).
* **Pins.** Exactly 1 draw call for the game's own frame with the pause menu over it, built through `Hud::frame_from`
  (the body of `Hud::frame`) and drawn by `Hud::draw_to_image` (`gpu::hud_draw_calls`); 1 for the synthetic game frame
  (`ui_screenshot::the_ui_draw_calls_of_a_game_frame_are_pinned`, 4 before), the minimap scene and the world-layer
  scene. The egui debug panels (F1) are their own pass and not counted.

## Tests and mutations

| Rule | Test | Mutation that makes it fail |
|---|---|---|
| every state has a mark besides colour | `sf_ui` `ui::tests::every_button_state_has_a_mark_besides_its_colour`; on pixels `ui_screenshot::button_states_show_their_marks_in_the_pixels` | no hatch strokes on a disabled button (the loop draws none) |
| no text under 12 physical px | `ui::tests::no_text_is_drawn_under_the_floor_at_any_scale`, `menu_view::tests::no_menu_text_is_under_12_physical_pixels_at_1536_by_864`, `sidebar_view::tests::no_sidebar_text_is_under_12_physical_pixels_at_1536_by_864` | `Ui::text_size` without the floor |
| contrast | `theme::tests::every_text_meets_its_contrast_on_its_plate`, `a_theme_that_is_hard_to_read_is_refused`, `ui_screenshot::rendered_text_meets_its_contrast_on_a_button_and_a_panel` | a mid-grey label (128, 128, 128), a light button (120, 126, 132) or a dark primary one (96, 105, 112): the theme does not load |
| gold only for what is chosen | `theme::tests::only_the_chosen_plate_is_warm` | the line of `button` in gold |
| every theme number | `theme::tests::the_shipped_theme_parses_passes_its_checks_and_holds_its_numbers`, `bad_numbers_are_refused` | any value changed |
| atlas width and VRAM | `ui::tests::the_atlas_is_1024_wide_and_a_fresh_ui_takes_512_kib`, `ui_screenshot::the_ui_draw_calls_of_a_game_frame_are_pinned` | `atlas::WIDTH` back to 512 |
| draw calls | `gpu::hud_draw_calls` (the game's frame, 1), `ui_screenshot::the_ui_draw_calls_of_a_game_frame_are_pinned` (1; 4 before WP11.17g) | the world layer and the panels drawn as two ranges: both `ui_screenshot` pins and `gpu::hud_draw_calls` fail; the panels' indices not moved past the world layer: `the_world_layer_is_drawn_under_the_panels` fails (the panels' last quad is missing) |
| partial upload | `ui_screenshot::a_small_change_uploads_only_its_rectangle`, `minimap_textures::many_fog_updates_allocate_nothing_and_upload_only_what_changed`, `atlas::tests::the_log_lists_changes_since_a_revision_and_gives_up_when_it_is_too_old` | every change uploads the whole atlas: `a_small_change_uploads_only_its_rectangle` and `minimap_textures` fail |
| minimap slot edge | `minimap::tests::the_slot_repeats_the_image_edge` | the left edge of the slot left transparent |
| Start is not one of two equal buttons | `theme::tests::the_primary_button_stands_out_from_a_plain_one`, `menu_view::tests::start_stands_out_from_back_and_every_row_has_its_band` | the setup screen without `lit` on Start |
| label and figures of a tile | `sidebar_view::tests::no_two_texts_meet_and_none_leaves_the_column_at_every_offered_scale` | the label of a tile without a picture as high as the price |
| what gives way (fix round) | `sidebar_view::tests::no_two_texts_meet_and_none_leaves_the_column_at_every_offered_scale`, `menu_view::tests::every_text_stays_inside_the_panel_at_every_offered_scale`, `ui::tests::a_label_is_spaced_upper_case_while_it_fits` | the label drawn even when it does not fit its picture: fails at UI scale 0.75 |
| one source of truth (fix round) | `menu_look::tests::the_menu_colours_are_the_theme_s` (the HUD has inks of its own since WP11.17m-1, `hud_material::tests::the_inks_read_on_the_lightest_paint`) | `menu_look.ron` `hint` (128, 128, 128) |
| lit mode and shown tab (fix round) | `sidebar_view::tests::the_button_of_the_mode_that_is_on_is_lit_and_the_others_are_not`, `the_repeat_button_is_lit_while_the_factory_repeats`, `the_shown_tab_has_the_light_and_the_gold_foot`; on pixels `gpu::sidebar_screenshot`, `gpu::repair_screenshot` | `Lit` without brackets; the shown tab without its underline |
| underline kept under the cursor (fix round) | `ui::tests::a_current_choice_keeps_its_underline_when_hovered_or_pressed` | `button_ex` without passing `selected` |
| a panel keeps its edge at every size | `ui_screenshot::a_panel_has_the_same_edge_at_every_size` | `radius_px: 0` |
| display face (fix round) | `text::tests::the_display_face_covers_the_ui_s_characters`, `the_faces_are_cached_apart`, `menu_view::tests::the_display_face_covers_every_menu_title_and_heading` | the title drawn in the body face |
| hatch stops at the label (fix round) | `ui::tests::the_hatch_never_crosses_the_label` | the strokes drawn whole |

## Not in this package

A larger, bolder title (it would move the layout) and the display face for button labels, the menu backdrop and scrim
(11.17b), keyboard focus and the new screens (11.17c), motion and sounds (11.17d), the HUD deck layout and the selection
and health colours in data (11.17g and later), the build pictures and their label contrast (11.17h), the looks referring
to theme colours by name (11.17i), the faction of the player choosing the accent.
