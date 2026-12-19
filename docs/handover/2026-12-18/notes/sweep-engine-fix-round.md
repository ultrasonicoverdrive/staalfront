# Verification sweep, engine lane after fix round (Fable low, 17-12-2026)
Verdict: all 22 defects fixed, all reach #245 head 9925e5a0; CI green on all 11 PRs (Linux; Windows tests only on main).
Small defects left (do in join J2/J3):
D1 docs/rules/grade_look.md:92-93 still says grain seed from window clock -> name frame_seed + its test.
D2 instancing.rs:850-857 GearDrawn matched on slot only: reused slot inherits dead unit's drawn phase. Carry
   generation in GearPhase or reset base; add test.
D3 grade_gpu.rs the_icon_lies_over_the_death_flash can pass vacuously: add third frame (flash, no icon) and assert
   icon positions brighter there.
D4 flake: replay_tests.rs:158 scratch("refused") -> scratch("replay_refused") (same lines on main); sturdier:
   AtomicU32 counter in scratch (save_tests.rs:45-50).
Unpinned: runner lines for grain tick + wind call; replace_scene follow_light call + sun-shadow hand-over
 (runner.rs:1272-1288; test: runner("--sandbox") replace_scene with "--sandbox --light overcast", assert light, grade,
 renderer.sun_shadow()); #240 zero/NaN guard scene.wgsl:170 (plate with uv along one axis, texel tilted on dead axis);
 detail image over budget branch in check.rs; gear+skin in one part (glb.rs:1386); stats.txt vs code.
Stale bodies: #245 (base sha, CI), #243 line 5 old formula + line 11 Windows failure, #211 saturation table,
 #217 line 71 CI head, "CI not waited for" in #224/#238/#240/#243; #215/#238 "reproducible" overstated (alpha from
 wall clock; check whether --shots freezes sim).
Reviewer notes: wind runs at game speed; gear phase depends on zoom history; team fragments matte in detail parts;
 MissionDef::from_ron validates light against embedded light_look.ron; 30 MB PNG rewrite in 20a82e58.
