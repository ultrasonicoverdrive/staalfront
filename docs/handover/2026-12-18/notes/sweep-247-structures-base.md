# Pre-review sweep #247 (11.12l-0, head 0a915318, Fable low, 17-12-2026)
A1 PR conflicts with join/look-v2 31d29f4b (docs/progress.md) -> no CI has run. Merge join in, then read CI.
A2 Stale "soot is vertex colour" text: structures_v6.ron (above soot_permille), states.rs header, paint.rs header,
   tests/structures_v6.rs header.
A3 Cap side uses hardcoded centre [0,0,0] (states.rs clip_capped calls; geom.rs cap_strip `away <= 0`): a part off
   the origin (barracks huts, wings) gets its cap from the inner face; away == 0 gets none. cap_mm 260 < wall thick
   400 leaves a 140 mm open strip. Fix: centre from the part's hull (or from the recipe), cap >= wall thickness;
   test a wall whose inner face looks away from the centre.
A4 Scaffolding LOD2 drops the poles (1100 mm lower, pinned lod-size warning): keep four corner poles or accept in doc.
Untested rules: Foundation::Slab never runs; roof_level not pinned by a literal; fit near aim; burn/near_any; anchor
   positions; records.tris and paint.side read by nothing; team mask position; warnings measured at 256 not 2048.
Unmeasured: chart sharing ratio and texel density at 2048; VRAM for five states; mip fringe on thin team stripes;
   AO of shared wall triangles stays dark in open broken states.
Advice: l2 add a Slab test first, measure roof_level on the real recipe (let the recipe supply it if the median lands
   low), wire tris/side into a test. l3 needs A3 fixed first; put team near roof scars. l4: the camo net dominates
   roof_level and top-down team share. All: debris ring needs 700 mm; each state <= finished triangle count.
