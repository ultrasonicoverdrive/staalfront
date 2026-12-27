//! Smoke test of the economy probe (WP15.2b): a short window on `m1_duel` gives sensible, non-zero numbers
//! through the same function the example prints (`sf_headless::probe::probe`).

use std::path::Path;

use sf_headless::probe::{probe, render};

#[test]
fn a_short_window_on_m1_counts_an_economy() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let p = probe(&assets, &assets.join("matches/m1_duel.ron"), 4000).unwrap();
    println!("{}", render(std::slice::from_ref(&p)));
    assert_eq!(p.ticks, 4000);
    // Every ore cell holds `start` (120, ore.ron) at tick 0; `tournament::prepare` runs tick 0
    // (`build_world_at_speed`), so `ore.regrow(0)` adds `regrow_amount` (1) to cells 0, 200, ...
    assert!(p.ore_cells > 0);
    assert_eq!(p.ore_total, p.ore_cells * 120 + p.ore_cells.div_ceil(200));
    assert!(p.refinery_storage > 0 && p.silo_storage > 0);
    assert_eq!(p.seats.len(), 2);
    for seat in &p.seats {
        assert_eq!(seat.start_credits, 4000, "{seat:?}");
        assert!(seat.max_credits >= seat.start_credits, "{seat:?}");
        assert!(seat.min_credits < seat.start_credits, "{seat:?}");
        assert!(seat.near_ore > 0 && seat.near_ore < p.ore_total, "{seat:?}");
        assert!(seat.first_refinery.is_some(), "{seat:?}");
        assert!(seat.delivered > 0 && seat.spent > 0, "{seat:?}");
        assert!(seat.peak_made > 0 && seat.peak_used > 0, "{seat:?}");
    }
}
