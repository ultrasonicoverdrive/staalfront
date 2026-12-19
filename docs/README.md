# Docs index

`PLAN.md` in the repo root is the source of truth; these docs support it.

| File | What it is |
|---|---|
| [`architecture.md`](architecture.md) | Crate map, dependency rules, sim/presentation split, entity storage, coordinates, engine versus game. |
| [`conventions.md`](conventions.md) | Rules for agents and humans: branch/PR flow, review gate, agents, quality rules, determinism, dependencies, assets, testing. |
| [`red-alert-analysis.md`](red-alert-analysis.md) | Functional analysis of the Red Alert source code. Source material only; clean-room (B5): ideas, never code. |
| [`mission-inspiration.md`](mission-inspiration.md) | Groundwork for phase 10 (missions and editor) and phase 15 (content). Clean-room. |
| [`cutscene-format.md`](cutscene-format.md) | The scene format for cartoon cutscenes (WP12.1), its player (WP12.2) and the live preview (WP12.6): layers, rigs, poses, timeline events, validation, the Fountain importer, the `play_scene` viewer and its keys, the live preview while writing (`--watch`, WP12.6), and how the demo briefing was directed, with the part and pose names an artist must keep (WP12.5). For writers, artists and the player implementer. |
| [`cutscene-inspiration.md`](cutscene-inspiration.md) | Groundwork for phase 12 (cartoon cutscenes): ideas from Red Alert's cutscenes. Clean-room. |
| [`art-style.md`](art-style.md) | Art style set v5 (WP11.6a): the rules every generated model and cutscene part follows. |
| [`pipeline/`](pipeline/) | How the asset pipelines work: Blender kit, MakeHuman, terrain, vehicles. |
| [`bench/`](bench/README.md) | Benchmark results (JSON/RON) of the engine and the game. |
| [`handover/`](handover/2026-12-18/HANDOVER.md) | Hand-over of the look-v2 programme (18-12-2026): state, open PRs, queue, and the build plans and checks in `notes/`. |
| [`rules/`](rules/README.md) | Game rules (PLAN.md §5 rule 7). |
| [`playtests/`](playtests/README.md) | How the owner judges pictures and play: the look-gate yes/no table, the fixed shot list, the match playtest table, help levels H1 to H3, and a template per session (WP0.105). |
| [`progress.md`](progress.md) | Report after each phase. |

Read first: `PLAN.md` §1 (architecture) and §5 (quality rules), then
`conventions.md`.
