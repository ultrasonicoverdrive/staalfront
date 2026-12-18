# Sweep #211 #215 #217 #213 #216 + join plan (Fable low, 17-12-2026 14:06, read-only)

Defects:
1 #211 no licence row docs/screenshots/wp11.11a-0/ (20 png + stats.txt, 30 MB).
2 #211/#217 committed grade sheets + stats.txt stale after #217 retune; no fresh-run test. Re-run in #217 or drop singles.
3 #215 grain seed from wall clock (runner.rs:3656 set_grade_seed(seed(now)); grade_state.rs:76,113 Instant) ->
  --shots differ per pixel. Fixed seed under --shots/--bench or seed from tick.
4 #215 wreck icon now over death flash at strategic zoom (reversed rule) without test. Test + rules line.
5 #217 mission `light` name never checked vs light_look.ron (mission.rs:688 only check_name; runner.rs:510 fallback
  eprintln). Assert in mission_files.rs or matchplay::check.
6 #217 start_look only in Runner::new (:763): light may stay that of first mission on in-process restart/load (verify).
7 #217 skinned path of mute_team/hemisphere likely unpinned (mutation only rigid).
8 #213 PR body table is round-1 numbers (code pins 489,696 / 222,604, mud 800 mm, 103,251 texels).
9 #213 "Windows CI byte check" unproven (PR CI Linux only); low risk.
10 #216 real fx files never met readers (engine tests use shortened manifests; silent fallback runner.rs:3693/3697).
   Add no-fallback test at join.
11 #216 dust_puff.png, explosion_smoke.png unused.
CRLF: #211 carries .gitattributes eol=lf now. docs/pipeline/rust_painter.md committed CRLF from #220 -> renormalize at join.
CI: PR CI Linux only; fail-fast hides tests.

Join plan: one branch join/look-v2 from #242 tip (dad9aedd), merge commits, freeze lanes after start.
Order: 1 wp/10.3a tip 1c045ff7; 2 #233 tip; 3 main (A1 set); 4 #244; 5 #241 (paint/out.rs); 6 #216; 7 #245 (after
taking new 11.11o head): instancing.rs (unit = posed_matrix(..., drawn_size, m.fall_at(alpha)); keep drawn_size+slot;
with_gear on posed matrix; test), lib.rs export FallPose+GearPhase, check.rs take engine side + #234 material count,
renormalize. Unions for LICENSES/progress/rules README; ci.yml scenario union.
Semantic: terrain_readability exceptions vs v6 paint (biggest unknown; real miss = owner decision), anim_tests lists
scope, mission_files = 7, source_assets list re-measure, decals/smoke with #216 files + no-fallback test + remove
false doc lines decal_look.md:67 smoke_look.md:87, un-ignore #240 loader test, #244 sizes vs prop tests, Globals grep,
prop smoke port follow-up.
Don't untangle #234 embedded merges; review #234/#242 by own commits 6fb64724 5e42938e c135a6cc 7d78c557 0aab68ab dad9aedd.
Packages: J0 CI change PR to main + close #236 (Sonnet, 0.5 h); J1 steps 1-6 (Opus low 2-3 h); J2 step 7 (Opus low
2-3 h); J3 re-pins from first full CI (Opus low 3-6 h). Total 8-12 h, 4-6 CI runs.
CI change: ci.yml:91,:94,:117 add --no-fail-fast; workspace steps after tests if: !cancelled() && group==workspace
(:127-128, ~:158, release steps); :5 branches [main, 'join/**'] for Windows runs. Don't open join PR until the end.
- J1 note: also merge wp/11.16b-ci-no-fail-fast (#246) into join/look-v2 so the join's CI runs no-fail-fast and on Windows.
- Flake (engine round 17-12): runner::replay_tests::a_replay_of_other_rules_or_another_match_is_refused and runner::save_tests::a_refused_load_or_save_leaves_the_running_game_untouched share scratch("refused") -> race. Fix in join J3 (unique scratch names). sf_game tests need SF_ASSETS when target dir is outside repo.
