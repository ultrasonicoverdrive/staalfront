# 11.13 infantry plan (Opus low, 17-12-2026, read-only)
Today: skin.rs bakes clips at 30 fps into texture (MAX_JOINTS 64, MAX_CLIPS 32, MAX_BAKED_ROWS 2048), one clip per
instance, no blending; anim.rs 4 states; rifleman_clips.rs procedural Rust + 2-bone IK on MakeHuman 53-joint rig;
v6/infantry.rs empty stub. Infantry budget 1500/250/60, pair 3000/500/120.
Plan: own 22-bone skeleton (drops MakeHuman), lofted body sf_human_gen, clothing shells, LOD2 keeps rifle; painter
roles cloth/skin/webbing + fold layer, model_paint_infantry.ron; team only armband + shoulder patch (~1-4 % texels);
medic own neutral emblem (not Red Cross); gear rigid kit pieces on weapon/head/spine2/prop bones.
Clips procedural Rust baked at build time, tuning in RON. Engine 11.13d: cross-fade 0.2 s + upper-body layer
with joint mask (beware matrix-lerp shear). 13 common clips + role clips; prone built, shown only with sim posture.
Sim hook: Posture {Stand,Crouch,Prone} + posture_changed_tick, in_cover, cover_facing; save + checksum.
Packages: a clip tool (Sonnet 8h, main) -> b sf_human_gen (HEAVY 12h) -> c soldier kit+painter, rifleman v6 (HEAVY
10h, look gate vs infantry_sheet) -> g gear, all roles (Sonnet 10h) -> e clip library (HEAVY 12h, measure rows);
d engine blend (HEAVY xhigh 12h, slot A, independent); f roles in game (HEAVY 10h, last). ~74 h.
11.7f-1 branch: do not rebase; 11.13f redoes wiring; close after 11.13a merges (Tijmen to confirm closing).
Risk: lofted bodies may look toy vs MakeHuman v3 -> look gate at 11.13c.
MODEL RULE (Tijmen 17-12-2026): all 11.13 packages first build Opus low, later rounds Fable low.
