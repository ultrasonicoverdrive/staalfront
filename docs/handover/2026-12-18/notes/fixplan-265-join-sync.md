# Outcome check and fix plan: PR #265 `wp/0.13-join-sync` (WP0.13, package I2)

Read-only check, 18-12-2026. Head b07b36fa, base `join/look-v2` d3058bb9, main 75f69598.
Method: `git merge-tree`, `git show`/`git diff`, `gh`; the picker and its tests run on a `git archive` copy of
the head in a scratch folder (the picker itself calls `cargo metadata --no-deps` there; nothing else of cargo ran).

## Verdict

**#265 may be fast-forwarded into `join/look-v2` now**: all 9 CI jobs of the PR run are green (the last one, workspace,
passed in 16m36s). Nothing breaks the build, no doc sentence checked is wrong. The two
picker parsing risks below (F1, F2) do not fire on any file of the head, of l6 or of the haze stack; fix them in
a small follow-up (plan below, about 1.5 h), not in this PR.

## 1. The merge (80534240)

- `git merge-tree --write-tree d3058bb9 75f69598` against the committed tree: the only differences are the
  resolved `assets/LICENSES.md` conflict (both rows kept, nothing else of the file changed) and the added row
  `sf_data campaign fast - -` in `scripts/test-tiers.tsv`. Nothing dropped, nothing else changed. OK.
- #249 against the join: every quoted name in `assets/campaigns/f1.ron` (except the id `f1`) occurs in the
  join's `assets/config/unit_defs.ron`; CI ran the test on the merged tree. Crate map and pins: no contradiction.
- The 21 `cargo test -p .. --test ..` commands in live `.md` files (screenshot READMEs and progress.md left out)
  all name a row or program of the head's tier table. The one old form left, `docs/conventions.md:237`, is the
  deliberate "old form is now ..." example.

## 2. Doc corrections against the code (all true unless marked)

| Item | Checked against | Result |
|---|---|---|
| A3 economy.md + harvest.ron comment | `harvest.rs:536-543` (`body_at(k).ceil_int()`, max, at least 1), `:836-841` (step and non-zero gap floored), `unit_defs.ron:242` (size 1.5, body 2.2) | true: step 3, rows 1, 4, 7 |
| B6 economy.md floor without bodies | same; `units.rs:365` `body_at` | true (size 1.5 gives 2; gap 3 / step 2 not moved). "bodies default to size" read from the doc of `body_digest`, not traced line by line |
| B6 weapons.md scan gap | `targeting.rs:524` (`farthest + arsenal.widest()`), `weapons.rs:780-785` | true. The worked numbers (0.5 + 2.0 against 1.35) not re-derived |
| B5 save.md | `save.rs:1868-1869` (written only when not 0), `checksum.rs:476` (`units.digest()` only) | true. "since round 2" and "module doc of checksum.rs" not checked |
| B7 damage.md | `fx.rs:323, 369, 436, 846`; only reader outside is `tests/gpu/damage_screenshot.rs` | true: no clear or remove anywhere |
| B3 terrain.md | `sf_render/tests/terrain_readability.rs:177` (`[[f64; 2]; 9]`), `:193` | true |
| B17 progress.md | `git show b832bf94:crates/sf_sim/src/weapons.rs`: line 1415 calls `in_reach` with 3 arguments, line 1428 takes 4; 7da8660f is its child and touches weapons.rs | true |
| A4 progress.md status | #244 open (base #239) | true |
| A5 ai.md + `ai_march.rs` comment | `EXIT_SPREAD` rows; `tournament.rs:263` `sites_swapped = index % 8 >= 4`; so game 0 and 3: seat 0 on SW, game 4: seat 0 on NE | **builder was right, the note was wrong**: on = SW 1 (g0), NE 9 (g4), NE 3 (g3); off = NE 1 (g0), NE 1 (g4), SW 2 and NE 0 (g3). Comment and ai.md agree with the table |
| B21 props_view.md | `fx/props.rs:44, 95` (`self.pool.spawn`), `fx.rs:376, 529-531` (one pool, `emit_soft` when soft is set) | **builder was right**: prop smoke shares the pool, so it is soft with the soft smoke on. Not checked: that `emit_soft` takes smoke-class particles only, the "fallback place" clause, the `decal_feed.rs` clause |

## 3. Picker changes (d3df13cd)

On the real tree of the head: `--check` ok (279), 64 unit tests pass, and the set of `mod` lines found is the
same with and without the block-comment stripping for every file under any `tests/`. No program root holds a
`#[test]`. No `#[cfg(any...)]` on a `mod` line anywhere; `#[cfg(test)]`, `#[cfg(feature = ..)]`,
`#[cfg(debug_assertions)]` and `#[cfg(any(unix, windows))]` all stay live (probed). Nested block comments work.

- **F1 - risk.** `strip_block_comments` runs on the raw text, before line comments are removed and without
  reading strings. A `/*` inside a `//` or `//!` line or inside a string opens a "comment" that never closes.
  This repo writes glob paths in exactly those places (`assets/x/*.ron`: 15 lines in the head, e.g.
  `crates/sf_cutscene/src/lib.rs:16`, `tools/sf_model_gen/src/v6/mod.rs:8`, where every `mod` line after it is
  lost; under `tests/`: `tools/sf_model_gen/tests/fast/paint_detail.rs:4`, `crates/sf_data/tests/mission_files.rs:40`,
  both without `mod` lines after it, so nothing moves today).
  Effect when a test root or helper gets such a line above its `mod` lines: (a) `child_mods` loses the modules;
  `--check` fails with "no test target reaches it" / "is not a test target", a misleading message (fails closed);
  (b) the new root rule goes blind: a `#[test]` after the line is not reported (fails open, the rule this PR adds).
  Probe: `//! reads \`assets/x/*.ron\`\nmod a;\nmod b;\n` gives no modules; with `#[test] fn r(){}` after it the root
  check finds nothing.
- **F2 - risk.** The walk upward for attributes takes every line that starts with `#[`, also a complete item
  with its attribute on the same line. `#[cfg(any())] mod a;\nmod b;` drops `b` too; `#[path = "c.rs"] mod a;\nmod b;`
  gives `b` the file `c.rs` (new: `PATH_ATTR_RE` lost its `\s*$` anchor). Both end in a loud `--check` failure
  on the wrong name. No such lines in the tree.
- **F3 - cosmetic (limits to write down, no code).** Not seen as compiled out: `#[cfg(all(any()))]`,
  `#[cfg(not(all()))]`, an attribute spread over several lines, an attribute with a comment line between it and
  the `mod`, `#[cfg_attr(any(), path = ..)]` (all treated as live: safe side). A `#[test]` inside a string literal
  of a root is reported (false alarm, loud). `#[tokio::test]` and the like are not seen (none in the workspace).
- **F4 - risk (tests).** The 5 new tests pin: root test fails, a commented `#[test]` is fine, helper-with-test
  case, compiled-out `mod` (block comment, cfg on own line, same line, with `#[path]`), live attributes. The
  builder's three mutations cover them. Nothing pins F1 or F2.

## 4. Main's docs that the look-v2 lanes make false or incomplete (for the final join -> main PR body)

1. `PLAN.md:84` crate map: "sf_model_gen generates the vertex-colour GLB models of assets/set_v5": on the join it
   also writes the painted set v6. The map lacks the join's tools `sf_fx_gen` and `sf_look_preview`.
2. `docs/README.md:14`: pipeline list "Blender kit, MakeHuman, terrain, vehicles" lacks `fx_gen.md`, `likeness.md`,
   `rust_painter.md`. `:13`: art-style "set v5" (the join's look is set v6; check art-style.md says so).
3. `docs/rules/README.md`: no row for the join's `ao_look.md`, `decal_look.md`, `gear_data.md`, `light_look.md`,
   `msaa.md`, `smoke_look.md` (the join's own omission; #262 brought the index "up to date" for main only).
4. `README.md` status paragraph: still true (phase 11 "under way"). No change needed.
5. `docs/rules/ai.md` A5 note: "a follow-up package staging spacing by body comes after the final review": keep
   it in the PR body as an open regression.

## 5. CI (run 50267582640, pull_request; the PR run has Linux tests plus the Windows headless job only)

No failing test. Against the last join push run 50218197054 (same job names):

| Job | #265 | join push |
|---|---|---|
| lint (ubuntu) | 2m42s | 2m03s |
| headless (ubuntu) | 1m56s | 1m58s |
| headless (windows) | 3m25s | 3m08s |
| checksums equal | 24s | 22s |
| test game (ubuntu) | 8m11s | 8m43s |
| test headless-rest (ubuntu) | 5m55s | 4m29s |
| test headless-save-economy (ubuntu) | 4m45s | 4m23s |
| test headless-save-game (ubuntu) | 2m58s | 4m11s |
| test workspace (ubuntu) | 16m36s | 17m15s |

The Windows test jobs (game 36 min, workspace 51 min on the push run) only run after the fast-forward: read that
push run before the next lane merges on top.

## 6. Fix plan (follow-up `wp/0.13b-picker-lexer` from the join after the fast-forward; Opus medium, 1.5 h)

Only `scripts/pick_tests.py`, `scripts/tests/test_pick_tests.py`, one sentence in `docs/conventions.md` §10.

1. **F1.** Replace `strip_block_comments` (pick_tests.py:674) by one pass `strip_rust_comments(text)` that walks
   the text with states: code, line comment (`//` to end of line, blanked), block comment (nested, blanked,
   newlines kept), string (`"` with `\` escapes, kept as is), raw string (`r#*"` to `"#*` with the same count of
   `#`, kept), char literal (`'x'`, `'\''`, `'"'`; a lifetime `'a` is not one: treat `'` as a char literal only
   when the closing `'` follows within the escape or one character). Use it in `child_mods` (line 193) and in the
   root rule (line 406, instead of `strip_comments(strip_block_comments(..))`). Leave `strip_comments` as it is
   for its other callers (`packages_naming`, `names_changed_file`).
   For `child_mods` also blank the contents of strings, so a `mod x;` line inside a raw string is not a module
   (today it is: probe "mod in raw string" gives `a`); for the root rule blank them too (`"#[test]"` in a string).
   Tests (class `Check`, same style as `test_wp013_*`):
   - `test_wp013b_a_glob_in_a_doc_comment_or_string_hides_no_mod_line`: main.rs
     `"//! reads \`assets/x/*.ron\`\nconst G: &str = \"assets/*.ron\";\nmod helper;\nmod ai_screenshot;\nmod cursor_screenshot;\n"` -> `check() == []`.
   - `test_wp013b_a_root_test_after_a_glob_comment_is_still_reported`: the same with `#[test] fn r() {}` appended -> one offence.
   - `test_wp013b_a_mod_line_or_test_attribute_in_a_string_is_not_code`: a raw string holding `mod cursor_screenshot;` and
     `#[test]`, no real line -> the file is unreachable and the root rule is quiet.
   Mutation: put the old `strip_block_comments` back at both call sites -> the first two fail.
2. **F2.** In the walk upward (line 201) accept a line as an attribute line only when the whole stripped line is
   attributes: `re.fullmatch(r"(?:#\[[^\]]*\]\s*)+", line.strip())`. Test
   `test_wp013b_an_attribute_on_the_line_above_belongs_to_its_own_item`:
   `"mod helper;\n#[cfg(any())] mod nothing;\nmod ai_screenshot;\n#[path = \"ai_screenshot.rs\"] mod twin;\nmod cursor_screenshot;\n"`
   -> `check() == []` (both live modules reached at their own files). Mutation: back to `startswith("#[")` -> fails.
3. **F3.** One sentence in conventions.md §10 after the WP0.13 clause: only the literal `#[cfg(any())]` on the
   `mod` line or on attribute lines directly above counts as compiled out; `#[test]` is the only test attribute
   the root rule sees.
4. Proof: `python -I -m unittest discover -s scripts/tests` (64 + 4), `python -I scripts/pick_tests.py --check`
   still "ok, 279" (280 with nothing else merged is wrong: the count must not move), and the units list equal
   before and after on the real tree (print `ws.units()` to a file with both versions, `diff`).

Not to do: a real Rust parser, cfg evaluation, macro-made tests.

## 7. What the open stacks do when they next take the join

- **Structures (l6, bda33390; level with d3058bb9).** `git merge-tree` of the #265 head and l6: **no conflict**.
  The new picker on l6's tree with l6's table: ok (285). After the merge: `--check` must say ok with 286 (285 plus
  `sf_data campaign`); run `--test campaign` of sf_data once (it reads `unit_defs.ron`, which l6 touches? if a
  structure kind was renamed or added, `tests/campaign.rs` and `UNLOCKED_AFTER` pin it); new test commands in its
  docs in the form `--test <program> -- <file>::`; no `#[test]` in a `main.rs`.
- **Engine (haze k -> bloom l -> haze mask k-2 da51a7be -> 11.11p, no remote branch for 11.11p yet).** The stack
  is 9 commits behind the join (it predates WP0.10-0.12: `tools/sf_model_gen/tests/paint_detail.rs` is still a
  target of its own there). Merging the #265 head into k-2 conflicts in `docs/progress.md` and
  `scripts/test-tiers.tsv`; those come from WP0.10-0.12, not from #265. Take the join at the bottom of the stack
  (11.11k) and merge upward; move each test file the stack added into its program folder with a `mod` line and a
  `<program>::<file>` row; run `--check`; the docs this PR rewrote (`props_view.md` soft smoke, `damage.md`
  `anchor_puffs`, `terrain.md`) are the join's version: 11.11p (dust) must re-read `props_view.md` "Soft smoke"
  and `smoke_look.md` before adding its own lines, and must not put a glob path (`*.ron`) in a comment above the
  `mod` lines of a test `main.rs` until F1 is fixed.
