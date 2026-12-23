# WP11.13c: what phase two must fix (sweep of 427f72a3, 23-12-2026)

Branch `wp/11.13c-infantry-rig`. The owner approved the text for `docs/conventions.md`; it is in the branch, with the list "Which roles move".
Maths equal to rig.py, writer and box bound sound, nothing found that will not compile.

1. gpu/rifleman_screenshot.rs:361-363: 4.32 m diameter and the level expectations no longer hold (box instead of sphere). Measure, update number, levels, doc comment.
2. Level choice uses the union box of all clips (2.98 m, lying man), so the lower ~43 % of a 720p screen and all of 1080p draws level 0, and a man once at level 0 stays there. DECISION (orchestrator): the level choice uses the rest-pose box, not the union box; picking, culling and shadow keep what they need. Test at the bottom edge distance and at 1080p. The contact shadow and click box of a standing man should follow the rest box too if that is cheap; else judge on pictures.
3. Regenerate the GLBs, re-pin (infantry.rs:20-23).
4. Cost: anim_bench Rifleman scene and --bench --crowd --fight before/after; stop above 0.5 ms at 200 soldiers; numbers in progress.md.
5. Test the weights in the written file against rig::corners per vertex.
6. Muzzle at the barrel through the whole 0.08 s flash: test at pos 2.4 through skin_point or hold the second fire key longer.
7. influences(): error that names the part instead of of[&v] panic; two rings sharing a corner position must be refused.
8. write_glb: assert all node origins are zero when a skin is present.
9. Stale comment skin.rs:427.
10. Finite numbers and largest turn between frames tested for every clip (arc is NaN for opposite directions).
11. Tests that cannot fail: infantry_rig.rs:134, 137, 147, 181, 430. Replace or drop.
12. Screenshot goldens that contain riflemen: idle phase now moves them; check which are pinned. args.rs:179 text.
13. Fire clip length against reload time; does --sandbox draw riflemen with a faction look.
