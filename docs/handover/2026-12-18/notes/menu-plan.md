# Menu plan: live backdrop, field-realism look with a command-tech flavour (onderzoeker, Fable low, 18-12-2026)

Read-only. Base read: `origin/join/look-v2` at b07b36fa. Nothing was built or run; every cost is an estimate.
Look references (the article's game, Company of Heroes, C&C) are references only: no code, data, art, layout or
text of any game is used (B5, B11). Concept images from Gemini stay outside the repo.

## 1. What the article shows (fetched 18-12-2026)

https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/

**It does not show a menu.** It takes one *gameplay* frame (a 1v1 map with sea, units and the in-game HUD) and
walks through how that frame is built, pass by pass. The only UI in it is the HUD. So "the menu as in the
article" can only mean: build the menu picture the way that frame is built (a real 3D scene in passes, UI last),
not copy a menu from it. I read it through a summarising fetch, so I quote no sentence from it.

Passes it describes, in order: CPU-tessellated heightmap terrain; texture strata blended by splat maps packed in
one RGBA image; decals that change albedo and normals; instanced props; frustum culling of the terrain; a normal
buffer built from strata + decals + a baked whole-map normal map; one 1024 sun shadow map with filtered edges on
units and a 5x5 blurred copy for soft ground shadows; lit terrain; decal albedo; a mirrored reflection pass for
water; meshes (one draw per unit, instanced vegetation, a per-model mask image whose channels steer reflection,
specular, glow and team colour); water as one quad (scrolling normals, refraction, reflection, sky); particles;
bloom from a glow value written in alpha (downscale, threshold, two blurs, add); **the whole UI in one draw call
from one 1024 atlas**; LOD and distance cut-offs; fog of war as a small texture.

What matters for a menu backdrop:
| Idea | Use in Staalfront's menu |
|---|---|
| The picture is the real engine, not a painting | The backdrop is a staged scene through the normal renderer; every look package (haze, bloom, AO, terrain, lights) improves the menu for free |
| UI is the last pass, one atlas, one draw | `sf_ui` already batches from one atlas (`draw.rs`, `gpu.rs::draw_calls`); the new panel materials go into that atlas, no second pipeline. Pin "menu = at most N UI draw calls" |
| Bloom from a glow mask | Lamps, a brazier, instrument lights give the dusk scene its warm points; needs 11.11l (bloom) and later 11.11r (lights) |
| Soft ground shadows, decals, strata | A close, low camera shows the ground: ruts, mud, track decals carry the "worn field" look; best after 11.11j1/j3 |
| Water reflection | A wet road or a river edge in one variant; optional, after 11.11n2 |
| The HUD frame hides edge artefacts of the scene | The menu's scrim and side fades hide the drift camera's map edge and fade ring |
| Distance cut-offs and LOD | The low mode: draw the scene once and hold it |
| A frame taken apart pass by pass | Deliver the same for our menu: a doc picture series "backdrop, grade, scrim, UI" from one frozen tick |

## 2. What Staalfront has today (join/look-v2)

- **Menus exist** (WP11.5a/b, 9.4c, 13.2c, 13.3a/b): `crates/sf_game/src/menu.rs` (1390 lines; model: `Screen`
  with Start, Pause, Saves and the settings, `Page {Keys, Graphics, Accessibility, Sound}`, `Item`, `Outcome`, a
  stack), `menu_view.rs` (604; `fit`, `layout`, `hit`, `frame`), `menu_look.rs` (1027; parser and checks),
  `assets/config/menu_look.ron` (every word, size and colour), rules in `docs/rules/menus.md`.
- **Start menu**: eight plain buttons in a 360 px centred column (Match, Match against the computer, Computer
  level, Sandbox, Load game, Watch last game, Settings, Quit). **Behind it stands the sandbox held at its first
  tick, under a flat dim `(0,0,0,170)`**. So a 3D scene behind the menu already exists; it is frozen, unstaged and
  nearly hidden.
- **Pause menu** (seven buttons), result buttons under the banner, settings with four tabs, load list.
- **Missing screens**: campaign (WP10.5b not built; `assets/campaigns/f1.ron` has every mission `None`), skirmish
  setup (map choice is the open WP15.1b; maps m1, m2 exist), credits, loading screen. `crates/sf_game/src/skirmish.rs`
  is the *benchmark fight*, not a setup screen.
- **sf_ui**: immediate mode; `button`, `panel`, `fill`, `text_in`, `area`; one atlas (512 wide, to 2048 high);
  `NineSlice` and `Skin::build` (procedural, border 6) so a material skin has a place; colours from `ui.ron`
  (blue buttons 60/96/150, hover, pressed, disabled). **No keyboard or gamepad focus, no animation, no hover
  sound, no icons on buttons.** Mouse plus Esc only.
- **Font**: one face, `assets/fonts/Inter-Medium-subset.otf` (OFL, 52 KB, Latin-1), default 14 px, title 28 px.
- **UI scale**: 0.75 to 2.0 in settings times the window DPI; the button column shrinks to fit down to 800x480
  (`the_start_menu_fits_a_low_window_at_every_scale`). **No 21:9 rule for menus**: panels are centred, nothing
  pins ultrawide.
- **Strings**: all in `menu_look.ron` `words` (English, B8 "texts in language files"); one file, no language switch.
- **Sound**: no menu sound exists (`menus.md` says so).
- **Scene tools**: `bench::pose_at(progress, map)` is a fixed camera path in 9 segments (the only camera path);
  `LightState::embedded(Some("dusk"))` and `GradeState` give light and grade presets per scene; `sf_cutscene` is
  the 2D motion-comic player (briefings), not a 3D scene; `tools/sf_look_preview` grades committed screenshots.
  `sf_game --menu start|pause|keys|graphics|accessibility|sound --shots DIR --shots-tick N` writes menu pictures
  over the game at a tick.
- **Tests**: `menu/tests.rs`, `menu_view/tests.rs` (model, layout, Esc table, fit); `tests/gpu/menu_screenshot.rs`
  (software adapter, pixel checks, **no golden image**); `scripts/menus_e2e.py` (Xvfb, real X events, 29 checks,
  places buttons from the layout rule `button_y`: any layout change must update it).
- Hot file: `runner.rs` is 6083 lines and every lane touches it.

## 3. Design

### 3.1 Principle
The menu is a **field command post at dusk**, seen through the game's own renderer, with orders-and-stencil
furniture on top. Field realism leads (about 70 %): mud, canvas, dull steel, low light, grain, nothing glossy,
nothing glowing by itself. The command-tech flavour (about 30 %) is in **structure**, not in gloss: heavy
rectangular buttons with a clipped corner, a faction bar and emblem, uppercase condensed labels, a thin status
line of "system" text (build number, profile, map), one accent colour per faction, sharp mechanical motion.
Concrete split: materials, colours, backdrop, sound texture = field realism; shapes, type case, layout rigidity,
accent use, transitions = command tech. No scanlines, no holograms, no neon, no bevel gloss.

### 3.2 Backdrop
- A staged scene per faction, built **only from the game's own models and props**: Meridian = a field workshop
  (a tank on blocks, tent, crates, a lamp, two vehicles parked, a road with ruts); Veyran = a column halted on a
  road at dusk (three vehicles nose to tail, a checkpoint hut, a searchlight off). Until Veyran structures
  (11.12m) and infantry (11.13) exist: one neutral scene with vehicles and props that are in the join today.
- Data: `assets/menu/backdrop_<name>.ron`: a match/mission file to load, the sim tick to hold at, the light
  preset (`dusk`), the grade preset, a camera drift (two poses, period, ease), scrim numbers. No Rust per scene (§5.6).
- **The sim is held** (as today: `set_paused(true)`), so nothing in the world moves and no checksum is involved.
  What lives is presentation: camera drift, smoke and exhaust columns, foliage sway, dust, grain. *Not verified:
  whether the effect emitters keep running while the sim is held; 11.17b must check and, if not, run them on the
  backdrop clock.*
- Camera: low and close (near the closest zoom, pitch about 35 degrees), a slow sideways drift of 6 m and
  1.5 degrees of yaw, period 40 s, sine ease (ping-pong, so there is no cut). Driven by a **backdrop clock** that
  the menu owns; `--shots` and tests set it to a fixed value.
- Grain and vignette on (owner decision), vignette 10 % stronger than in game.
- The backdrop shown is the faction of the last campaign or skirmish played (settings field); first start = Meridian.

### 3.3 Screens and flow
```
Main - Campaign - (faction) - map table: mission list - briefing (sf_cutscene) - loading - game
     - Skirmish - setup (map, faction, colour, computer level, start credits) - loading - game
     - Load game (the existing list, restyled; Watch from start stays here)
     - Options (Keys, Graphics, Accessibility, Sound: existing pages, restyled; "Menu backdrop: Live / Still")
     - Credits (scrolling list from a RON file; licences of fonts and sounds)
     - Quit (confirm strip in place of the button: "Quit? Yes / No", no modal)
In game: Esc - Pause (Resume, Quick save, Load, Restart, Options, Main menu, Quit): same skin, narrower.
```
Main shrinks from eight buttons to six: Campaign, Skirmish, Load game, Options, Credits, Quit. Sandbox and the
static Match move behind `--debug-ui` (a "Development" group at the bottom), "Watch last game" moves into Load game
(it is already a row there), "Computer level" moves into skirmish setup. Esc and Back go one screen up; Main has
nothing under it (existing rule).

### 3.4 Layout grid (logical pixels at UI scale 1.0)
- Base unit 8. Safe frame: a centred 16:9 area of the window; all menu content lives inside it. On 21:9 and wider
  the backdrop fills the whole window and two soft side fades (120 px, 35 % black) mark the frame; nothing is
  stretched. On 4:3 or low windows the existing shrink rule stays.
- 12 columns in the safe frame, outer margin 48 (32 below 900 logical height), gutter 16.
- **Main**: command column on the left, columns 1-4 (about 400 px at 1536 wide): emblem and title at the top
  (title baseline at y = 120), six buttons from y = 220, status line at the bottom left, version at the bottom
  right. Columns 5-12 stay empty: that is where the scene is seen.
- **Setup, Options, Load, Campaign**: a rail of the screen's own tabs or list in columns 1-3, the work panel in
  columns 4-12 (max width 960), a footer strip with Back on the left and the primary action on the right
  (no Apply: settings apply at once, as today).
- **Pause**: centred column 360 wide (as today) over the paused game.
- Owner's laptop 1536x864 logical (1920x1080 at 125 %): six buttons of 48 + five gaps of 8 = 328 px from y = 220
  ends at 548, well above the status line at 816. Minimum window stays 800x480 (buttons shrink, existing test).

### 3.5 Type
| Role | Face | Size / line | Case, tracking |
|---|---|---|---|
| Title "STAALFRONT" | display, condensed bold | 56 / 60 | upper, +40 |
| Screen title | display | 32 / 36 | upper, +40 |
| Button label | display, semibold | 20 / 24 | upper, +60 |
| Section heading, tab | display | 16 / 20 | upper, +80 |
| Body, list rows, settings | Inter Medium (existing) | 15 / 20 | sentence |
| Hint, status line, version | Inter Medium | 13 / 16 | sentence; status line upper |

Minimum text: **13 logical px, and never under 12 physical px** (at UI scale 0.75 the 13 would be 9.75: the
smallest text is clamped to 12 physical; pin it). At 1080p scale 1.0 body is 15 px and labels 20 px; on the
laptop (125 %) that is 18.75 and 25 physical. The display face is a second OFL font, subset to Basic Latin +
Latin-1. Candidates, **licence to be checked from the licence file before commit**: Barlow Condensed
SemiBold/Bold (OFL 1.1, Jeremy Tribby, github.com/jpt/barlow) first; Oswald (OFL) as fallback. Stencil letters
at 20 px read badly, so a stencil cut is used for nothing but the big title and the faction tag (decision 3).
Tracking needs a small letter-spacing extension of `sf_ui` text, absent today.

### 3.6 Colour and material
Three materials, all **generated in Rust into the UI atlas** (no downloaded textures, no licences): a noise +
scratch + edge-wear recipe per material, fixed seed, nine-slice with a 12 px border.
| Material | Where | Base sRGB | Notes |
|---|---|---|---|
| Painted steel plate | buttons, tabs, footer strip | field drab (74, 78, 62); wear shows primer (112, 96, 76) and bare metal (150, 152, 148) on edges | 2 px dark seam (22, 24, 20), one clipped corner (top right, 10 px), two rivet dots on wide plates |
| Canvas | panels behind lists and settings | (58, 60, 50) at alpha 235, weave noise +-4 | 1 px stitched inner line (96, 98, 84) at 6 px inset |
| Map-table paper | campaign screen, briefing header, loading card, credits | (196, 186, 160), fold lines, ink (40, 38, 34) | only on screens about planning; never for buttons |

Text: off-white (232, 228, 214) on steel and canvas; ink on paper; disabled (140, 138, 126).
Accent (one per faction, muted, same family as the team colours): Meridian ochre (198, 150, 62); Veyran crimson
(150, 52, 44); neutral = ochre. The accent appears **only** as: the 4 px bar at a button's left edge on hover or
focus, the selected tab underline, the primary action plate's stencil stripe, the emblem. Never as the fill of a
whole control. Warning amber (220, 170, 70) for notices, close to today's.

### 3.7 States (button)
| State | Plate | Label | Extra |
|---|---|---|---|
| Idle | base | off-white 92 % | none |
| Hover | base +8 % value | 100 % | accent bar 4 px slides in from the left; label shifts 4 px right |
| Pressed | base -10 %, 1 px down | 100 % | bar 6 px |
| Focus (keys) | as hover | 100 % | plus a 2 px off-white corner bracket at all four corners (not colour alone: colour-blind safe) |
| Disabled | base at 55 % saturation, alpha 160 | (140,138,126) | a diagonal hatch stripe 6 px; no hover |
| Selected (tab, choice) | base | 100 % | accent underline 3 px; the existing ring stays for settings choices |

Keyboard: arrows and Tab move focus, Enter/Space press, Esc back; moving the mouse clears key focus.
Gamepad: not built (decision 5); the focus code makes it cheap later.

### 3.8 Motion
All on the menu clock, none on a sim tick; a setting "Reduce motion" (Accessibility) sets every duration to 0
and stops the camera drift.
- Hover in 90 ms, out 140 ms, ease-out cubic. Press 60 ms. Focus bracket 90 ms.
- Screen change: outgoing content slides 24 px left and fades in 120 ms; incoming slides from 24 px right in
  180 ms, ease-out; buttons stagger 25 ms each (max 6). Total under 350 ms; input is live from frame one.
- First start: backdrop fades from black in 600 ms, the column follows at 300 ms. Pause opens in 120 ms (dim only).
- Nothing loops in the UI itself: only the backdrop moves when the player does nothing.

### 3.9 Sound hooks (events; files come in 11.17d)
`ui_hover` (soft canvas tick, at most one per 60 ms), `ui_press` (short steel latch), `ui_back` (lower latch),
`ui_tab`, `ui_error` (dull knock), `ui_start` (heavier clunk + radio squelch, the one command-tech sound),
`menu_ambience` (wind, a distant engine idling, a far radio murmur without words; loop, about -18 dB), menu music
on the existing music group. All through the `sf_audio` groups, so the volume sliders apply. Sources: generated
by our own tools if one exists for sound (*not verified*), else CC0 files with licence, URL and creator in
`assets/LICENSES.md` (§10). Nothing from any game.

### 3.10 Readability against a moving backdrop
- **Scrim, not a flat dim**: Main gets a left-to-right gradient, black at 62 % under the command column falling
  to 0 % at column 6, plus a bottom band 96 px at 45 % for the status line. Panels (canvas alpha 235) carry their
  own contrast. Pause keeps a flat dim, lowered from 170 to 140, plus the panel.
- Rule to pin: **contrast of text against the worst pixel behind it >= 7:1 for button labels and titles, >= 4.5:1
  for body and hints** (WCAG relative luminance), measured on the rendered frame at three backdrop times and both
  factions. Text never sits on bare backdrop: always on a plate, a panel, or inside the scrim's >= 50 % zone.
- Backdrop staging rule: no light source, fire or sky brighter than luminance 0.35 inside columns 1-5; the
  bright interest sits in columns 7-11. A bloom halo may not cross column 5 (checked on the frame).
- Minimum hit target 44x40 logical; button 384x48 on Main, 300x40 on Pause.

### 3.11 Performance and low mode
- The backdrop is an ordinary game frame of a small scene (target: under 60 objects, two smoke columns, no
  fight). Budget on a GTX 1650 at 1080p, MSAA 4: **GPU p99 <= 5 ms, frame p99 <= 8 ms, UI <= 0.3 ms and <= 6 draw
  calls** (the game's cap is GPU 8 / frame 12, look-v2 §13). The menu caps itself at 60 fps (30 when the window
  has no focus) whatever the game's cap is, to keep the laptop cool. VRAM: the scene's models only; the atlas
  grows by under 1 MB (three nine-slices, one hatch, two emblems, the second face's glyphs; the atlas is 512 wide,
  check the room).
- **Still mode** (`menu_backdrop: Still`; automatic on a software adapter, or when the measured menu GPU time is
  over 8 ms for 2 s, and under the big Options and Load panels): the scene is drawn with every clock stopped at
  backdrop time 0; only grain animates. *Whether the renderer can keep a finished scene frame as a texture today
  is not verified: 11.17b chooses between "keep the composite target and redraw only the UI" (cheapest) and
  "render every frame with the clocks stopped" (simplest; still a small scene).*

### 3.12 Deterministic and testable
- No `sf_sim` change, no checksum moved, the sim is held. The backdrop clock is a number the menu owns; tests and
  `--shots` set it (`--menu-time MS`, 0 by default with `--shots`). Camera pose = pure function of (clock, file).
- Layout, focus order, the state machine, motion curves (value at t) and the contrast maths are pure functions
  with unit tests. GPU tests on the software adapter check pixels as today. Frozen frames (backdrop tick, backdrop
  time 0, fixed grain seed) at 1920x1080, 1536x864 and 3440x1440 per screen go to `docs/screenshots/wp11.17*/`;
  golden or not is decision 10 (today's menu test has no golden).
- `scripts/menus_e2e.py` follows the new layout rule in the same PR that moves the buttons.

## 4. Gemini concept prompts (references only, outside the repo, never committed)

Append this tail to every prompt: "Original design, no logos, text or insignia from any existing game, film or
real army; no national symbols; UI labels in plain English. 16:9, 1920x1080, sharp UI edges."

1. **Main menu, wide shot.** "A real-time strategy game's main menu. Background: a 3D-rendered field workshop at
   dusk in the temperate countryside of an invented world with mid-twentieth-century technology: a drab-green
   tank on wooden blocks with an engine hatch open, a canvas tent, stacked crates, a hanging work lamp giving one
   warm pool of light, a muddy rutted road, thin smoke from a stove pipe, light haze, low overcast sky with a last
   orange band; muted, gritty, desaturated colours, film grain, soft vignette; camera low and close, slightly from
   above. Foreground UI: on the left third only, a darkened gradient; at the top a bold condensed uppercase title
   'STAALFRONT' in off-white with a small sun-disc-in-a-broken-ring emblem in dull ochre; below it six wide
   rectangular buttons like painted steel plates with chipped edges and one clipped corner, uppercase condensed
   labels: CAMPAIGN, SKIRMISH, LOAD GAME, OPTIONS, CREDITS, QUIT; the second button is hovered: a narrow ochre bar
   on its left edge and a slightly lighter plate. A thin line of small status text at the bottom left. The right
   two thirds show the scene untouched. Military but restrained: no glow, no holograms, no neon."
2. **Button and panel material sheet.** "A UI design sheet on a dark neutral background for a gritty military
   strategy game: one steel-plate button drawn in six states in a row, captioned idle, hover, pressed, keyboard
   focus, disabled, selected: field-drab painted steel with primer and bare metal showing at worn edges, a dark
   seam, one clipped top-right corner, two small rivets; hover adds a 4-pixel ochre bar at the left; focus adds
   off-white corner brackets; disabled is greyed with a diagonal hatch. Below: three panel materials as
   rectangles with nine-slice guides: painted steel, olive canvas with a stitched inner line, and folded
   map-table paper with ink lines. Then a type scale in a condensed bold uppercase sans and a plain sans for body
   text, and two colour strips: an ochre accent and a crimson accent, each with five muted neutrals. Flat,
   orthographic, no perspective, exact pixel edges."
3. **Skirmish setup screen.** "A skirmish setup screen of a gritty military strategy game over a darkened dusk
   scene of parked armoured vehicles. Left rail: a vertical list of maps as steel-plate tabs, one selected with an
   ochre underline. Centre: an olive canvas panel with a top-down map preview drawn like a printed survey map with
   two start positions marked, map name and size under it. Right: rows of settings with plain labels and chunky
   stepper controls: faction, colour swatch, computer level, starting credits. Footer strip: a BACK plate at the
   left, a wider START BATTLE plate at the right with a stencilled diagonal stripe in ochre. Uppercase condensed
   headings, off-white text, muted colours, film grain."
4. **Options screen.** "An options screen of a gritty military strategy game: four steel-plate tabs along the top
   (KEYS, GRAPHICS, ACCESSIBILITY, SOUND), GRAPHICS selected with an ochre underline; a large olive canvas panel
   with two columns of setting rows: label on the left, chunky toggle plates and stepper controls on the right,
   a slider drawn as a steel rail with a block handle; a hint line in small text at the bottom of the panel; a
   BACK plate bottom left. Behind the panel a still, strongly darkened dusk field scene. High text contrast,
   generous row height, nothing glossy."
5. **Campaign map-table screen.** "A campaign screen of a military strategy game set in an invented world: a
   wooden map table seen from above at an angle under one hanging lamp; on it a large folded paper map of an
   invented coastline and river country with ten numbered mission markers joined by a pencilled route, three
   markers stamped as done, one circled as next, the rest faint; paperweights, a pencil, a tin mug, a brass
   compass. On the right a paper dossier panel: mission title, three lines of summary, a list of new units as
   small ink silhouettes, and two steel-plate buttons BRIEFING and BACK. Warm lamp light, deep shadows around,
   grain, muted colours; UI text in dark ink on paper, headings in condensed uppercase."
6. **Pause menu over gameplay.** "An in-game pause menu of a top-down military strategy game: the battlefield
   (muddy fields, hedges, a few tanks and a small base, seen from a high three-quarter camera, muted realistic
   colours) is frozen and darkened by half; in the centre a narrow column: the word PAUSED in condensed uppercase
   off-white, then seven steel-plate buttons with chipped paint: RESUME, QUICK SAVE, LOAD GAME, RESTART, OPTIONS,
   MAIN MENU, QUIT; RESUME has keyboard focus (off-white corner brackets and an ochre bar at the left). The game's
   own side panel on the right edge is visible but dimmed with the rest."
7. **Faction variant A, warm.** "Main menu of a strategy game, variant for a defensive alliance of coastal
   states: a dusk field workshop, rounded sturdy vehicles in drab olive with small ochre markings, a
   sun-disc-inside-a-broken-ring emblem in warm off-white on a tent flap and at the top of the menu column; warm
   lamp light, soft haze, wet grass; on the left a column of painted-steel-plate buttons with an ochre accent bar
   on the hovered one; calm, dogged, lived-in mood; muted colours, film grain."
8. **Faction variant B, cold.** "Main menu of a strategy game, variant for a disciplined continental army: a
   column of angular grey-green armoured vehicles halted nose to tail on a straight road at blue hour, a
   checkpoint hut with a barrier, exhaust vapour, cold thin fog, one hooded lamp; an emblem of three stacked
   chevrons inside a hexagon in pale grey with a crimson edge on a vehicle side and at the top of the menu
   column; on the left a column of painted-steel-plate buttons with a muted crimson accent bar on the hovered
   one; stern, ordered, cold mood; muted colours, film grain."

The two emblems are the ones proposed for 11.12t in `look-v2-plan.md` §10.3 (our own design).

## 5. Build plan (builders on Opus medium; plans and sweeps Fable low; base `join/look-v2`)

Numbers: **WP11.17** is free in PLAN.md and in the remote branches (11.13 infantry, 11.14 props, 11.16 test
speed are taken; 11.15 is unused too, I stayed clear of it). The campaign screen belongs to WP10.5b.

**1. `wp/11.17a-menu-skin`** (10 h)
- Scope: the three materials generated into the atlas; nine-slice border 12; button states including the focus
  look and the disabled hatch; the display font with letter spacing; a theme block in `menu_look.ron` (§3.5-3.7);
  a gradient-scrim primitive. The existing screens are restyled **without moving a button** (e2e script untouched).
- Files: `crates/sf_ui/src/{skin,ui,color,text,draw}.rs`, `assets/fonts/*`, `assets/LICENSES.md`,
  `crates/sf_game/src/{menu_look,menu_view}.rs`, `assets/config/{menu_look,ui}.ron`, `docs/rules/menus.md`.
- Proof: each state picks its recipe; material bytes equal for the same seed; the contrast function against
  known pairs; "smallest text >= 12 physical px at every UI scale"; GPU: label against plate >= 7:1 measured on
  the frame, UI draw calls <= 6; pictures of the six existing screens.
- Mutations: no hatch on disabled; label colour mid grey (contrast test fails); another seed.

**2. `wp/11.17b-menu-backdrop`** (12 h)
- Scope: `assets/menu/backdrop_*.ron` with loader and checks; the backdrop clock, drift pose, Live/Still and
  auto-still; one neutral staged scene from assets in the join; the start menu uses it instead of the sandbox;
  the scrim; `--menu-time`; the menu frame cap. Finds out whether effects run under a held sim.
- Files: new `crates/sf_data/src/menu_backdrop.rs`, new `crates/sf_game/src/menu_backdrop.rs`, small hooks in
  `runner.rs` (start-menu scene, camera input, frame cap) and `args.rs`, one field in `settings.rs`, scene files
  under `assets/menu/`.
- Proof: pose is pure (same clock, same pose; pose(0) = pose(period)); held sim: checksum at tick N equal before
  and after 10 s of menu; the frozen frame at time 0 is identical twice; text contrast >= 7 / 4.5 at three clock
  values; Still mode advances no scene clock; `the_start_menu_is_for_the_plain_game...` stays green.
- Mutations: the drift reads a wall clock; the menu releases the sim; the scrim removed.

**3. `wp/11.17c-menu-flow`** (12 h; absorbs WP15.1b, map choice)
- Scope: Main with six entries; the skirmish setup screen (maps from `assets/matches`, computer level, start);
  Credits from RON; the Quit confirm; the debug group; keyboard focus in `sf_ui` and the menu model; the 16:9
  safe frame and 21:9 side fades; `menus_e2e.py` updated.
- Files: `crates/sf_game/src/{menu,menu_view,menu_look}.rs` and their tests, `crates/sf_ui/src/ui.rs`,
  `assets/config/menu_look.ron`, new `assets/config/credits.ron`, `scripts/menus_e2e.py`, `runner.rs` (a new
  outcome "start skirmish with map and level").
- Proof: every screen reachable and Esc returns one level (table test); focus order = visual order, wraps, skips
  disabled; layout fits 800x480 to 3440x1440 at every UI scale and stays inside the safe frame; the skirmish
  outcome equals `--match <map> --ai <level>` (checksum at tick 40); e2e green.
- Mutations: focus lands on a disabled button; content leaves the safe frame at 21:9.

**4. `wp/11.17d-menu-motion-sound`** (8 h)
- Scope: motion of §3.8 as pure curves on the menu clock; "Reduce motion"; the sound events of §3.9 with files;
  ambience loop; hover rate limit.
- Files: new `crates/sf_game/src/menu_motion.rs` and `menu_sound.rs`, `menu_view.rs`, `settings.rs`,
  `assets/audio/ui/*`, `assets/LICENSES.md`.
- Proof: curve values at start, half and end; input live in the first frame of a transition; reduce motion gives
  the final layout at t = 0; at most one hover sound per 60 ms; every event has a file (asset check).
- Mutations: linear instead of ease-out; the rate limit removed.

**5. `wp/11.17e-pause-loading`** (6 h)
- Scope: pause, result buttons and the load list in the final skin with dim 140; a loading card (paper: map
  name, faction, one tip from RON) between menu and game.
- Files: `menu_view.rs`, `match_view.rs`, `menu_look.ron`, `runner.rs` (scene start).
- Proof: pause pictures at a tick; the card is shown for at least one frame and gone at tick 1; the input-block
  tests unchanged. Mutation: the loading frame skipped.

**6. `wp/10.5b-1-campaign-screen`** (12 h; needs its own 10.5b plan first)
- Scope: faction choice, the map-table mission list from `assets/campaigns/*.ron`, a progress file, the briefing
  started through `sf_cutscene`, rows that are "not yet playable".
- Proof: rows equal the campaign file; a `None` mission cannot start; progress survives a restart; roster from
  `roster_for`. Mutation: a locked mission starts.

**7. `wp/11.17f-faction-backdrops`** (6 h)
- Scope: the Meridian workshop and the Veyran column, emblems in the column, accent per faction, backdrop follows
  the last played faction. Proof: both scenes load and pass the staging and contrast rules; accents differ.
  Mutation: accents swapped.

**Order**: 1, 2, 3, 4, 5; 6 after 3; 7 last. 1 and 2 share only `menu_look.ron` (1 owns the theme block, 2 adds a
`backdrop` block and rebases on 1), so they may overlap in time.

**Beside the two running lanes**: the engine lane owns `sf_render`, the shaders and the bench code; the
structures lane owns `tools/sf_model_gen` and the model assets. Packages 1, 3 and 4 touch neither. The shared risk
is **`runner.rs`** (2, 3 and 5 add hooks; the engine lane edits it for effects and lights): keep each hook small
and inside the menu's own functions, and merge the join into the menu branch before review. The standing limit
is two laptop builders, so a menu builder takes one of the two slots (decision 1).

**Waits**: nothing in 1-5 waits for an engine package. The lamp glow needs bloom (11.11l), real lamp light
11.11r1, the ground close-up 11.11j1 and j3; package 7 needs 11.12m (Veyran structures), 11.12t (emblems) and,
for figures, 11.13c; package 6 needs briefing playback in the game (10.5b).

**Per PR** (CLAUDE.md): a Fable-low sweep before the first review; reviewer Opus medium; a picture set in
`docs/screenshots/wp11.17x/` (§5.5); `docs/rules/menus.md` in the same PR (§5.7); words only in `menu_look.ron` (B8).

## 6. Owner decisions (with my recommendation)

1. **Slot**: start now on one of the two builder slots, or later? Recommend: 11.17a now on the content lane's
   slot between two structure packages (10 h, disjoint files); 11.17b after it; the rest once the join is in main.
2. **Main entries**: Campaign, Skirmish, Load game, Options, Credits, Quit, with Sandbox and the static Match
   behind the debug flag? Recommend yes; Campaign is greyed out until 10.5b.
3. **Display font**: a condensed bold sans for all headings, with a stencil cut only in the title? Recommend yes.
4. **Backdrop**: Live by default, automatic Still on weak hardware and under big panels, plus a setting?
   Recommend yes.
5. **Gamepad**: not built, keyboard focus only? Recommend yes.
6. **In-game HUD** (sidebar, top bar) in the same materials now, or menus and pause first? Recommend menus and
   pause first; the HUD as its own package behind a look gate, because it has readability pins of its own.
7. **Accents**: Meridian ochre, Veyran crimson, as muted as the team colours? Recommend yes; the colour-blind
   palette swaps the crimson for a blue-grey.
8. **Menu frame cap 60** (30 without focus) whatever the game's cap is? Recommend yes.
9. **Menu sounds and ambience**: CC0 files now, replaceable later? Recommend yes.
10. **Goldens or pixel checks** for menu pictures (today: pixel checks only)? Recommend pixel and contrast checks
    plus committed pictures; one golden, the frozen Main frame.

## 7. Not verified
- The article was read through a summarising fetch; I have no verbatim sentence. That game's own main menu is not
  in the article, and I did not check what it looks like.
- Whether effect emitters, foliage sway and grain advance while the sim is held; whether the renderer can hold a
  finished scene frame as a texture; whether `sf_audio` has a looped ambience channel; whether a sound generator
  exists; whether a match file can set the player's faction and colour (the skirmish setup depends on it).
- Which of haze, bloom and AO are inside `join/look-v2` at b07b36fa (`ao_look.ron` and `fog_look.ron` are there;
  I did not read the composite pass).
- Font licences and sizes of the display-face candidates; the atlas room for a second face.
- All millisecond and hour numbers are estimates; nothing was run on the GTX 1650.
- 1536x864 is taken as the laptop's logical size (1920x1080 at 125 %). If it is the physical size the layout
  still fits, but the type should be looked at on that panel at UI scale 1.0.
