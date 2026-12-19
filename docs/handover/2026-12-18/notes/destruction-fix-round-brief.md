# Destruction-lane fix round brief (Opus low prep, 17-12-2026; heads 11.14a aac80cba .. 11.14k 3f7baf57, main 56aaa972)
Merges only, never force-push; fetch + merge remote before each push. Do NOT push to #234/#242 (content agent).
Tests per crate: -j 2 --config 'profile.dev.opt-level=1' --config 'profile.dev.package."*".opt-level=2'; never --workspace.
Step 0 11.14a (#218): merge wp/10.3a tip 1c045ff7 (clean), then main (1 conflict docs/progress.md: keep WP15.1a,
 WP0.9, WP11.14a in date order). Then `git checkout 93d834b3 -- .gitattributes` + commit. gh pr edit 218 --base main.
 Tests: sf_data; sf_sim --lib triggers.
Steps 1-3 11.14b/c/d: merge parent (clean).
 11.14b fixes: B1 production.rs free_spot (~1086) add `|| class.is_some_and(|c| self.prop_keeps_out(c, cell))`;
 test: prop on factory exit cell -> tank appears on next free cell (mutation). B2 placement.rs:275-290 prop cell ->
 CellVerdict::Structure (document in enum doc + docs/rules/props.md), exit usable (:340-352) also excludes prop cells;
 test preview Structure + Place gives same reason. Tests: sf_sim --lib, props tests, sf_ai.
 11.14c/d tests: sf_sim --lib, sf_headless --test save_props.
Step 4 11.14i (#231): merge; conflicts LICENSES.md ~104 keep both rows; mission_files.rs count 6 (m1, m1_ai,
 m1_duel, props_demo, m2_ai, m2_duel) + list ~81. Optional \r\n normalise in prop_looks.rs:317-329.
 Tests: sf_data --test mission_files; sf_game --lib prop_looks.
Step 5 11.14j: merge; prop_fx.rs ~311 normalise \r\n. Test sf_game --lib prop_fx.
Step 6 11.14k: merge; K1 world.rs:836-850 end_fallen_prop_orders also drop queued AttackProp on fallen props +
 refuse on promote; test queue A then B, A felled -> no shot at A, goes on to B (mutation). K2 prop_view.rs:263-279
 prop_at use self.seen[i] when not Visible; test fall under fog still returned until seen. K3 docs/rules/save.md:
 order tags 9/10, restore check (save.rs ~2406-2430), relaxed point-target check (projectiles.rs ~489-493),
 FORMAT_VERSION stays 8 + why; replace deleted corruption case in save/combat_tests.rs (AttackProp index out of range
 or aim != aim_of refused). K4 #233 body: base 11.14j, PropBook::prop_at, what was re-run; drop CRLF gap line.
 Tests: sf_sim --lib; sf_game --lib prop_view; sf_game --test force_fire; sf_headless --test props --test save_props
 --test pinned. props_force_fire checksum must stay unless K1 explains it.
Then fmt + clippy -D warnings per touched crate; push; report without waiting for CI.
Hand to content agent: #234 on new 11.14j will conflict LICENSES.md, mission_files.rs (count incl. its own), progress.md.
Reviewer-brief items from sweep-destruction-lane.md pass on unchanged. Prop->Structure verdict is a design choice: say so.
#229: superseded; close (orchestrator).  Estimate 4.5-6 h.
