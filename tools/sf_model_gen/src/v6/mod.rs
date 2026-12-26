//! Set v6 (WP11.12g): the skeleton the likeness packages 11.12h-o fill. Set v6 is the set of painted
//! models rebuilt after concept art in a Command & Conquer flavoured Company of Heroes look
//! (`docs/pipeline/likeness.md`). A *category* is one family of models with its own recipes; the
//! command line picks one (`cargo run -p sf_model_gen -- --set v6 --only vehicles`) or all.
//!
//! * [`vehicles`]: the 16 painted vehicles and vessels of WP11.12b (unchanged until 11.12h).
//! * [`structures`], [`props`]: the painted structures and map props.
//! * [`bridge`]: the wooden pontoon bridge kit (WP11.19b).
//! * [`outcrop`]: the rock outcrop kit (WP11.20d-1).
//! * [`infantry`]: the painted rifleman of both factions (WP11.13a).
//! * [`wreck`]: the burnt-out tanks, siege artillery and harvesters (WP11.12n-2, n-5, n-5b).
//! * [`structures::ruin`]: the rubble of destroyed buildings (WP11.14l-1).
//! * [`sheet`]: the design sheets (`assets/design/sheets/*.ron`) and the likeness measure.

pub mod bridge;
pub mod heavy_tank;
pub mod infantry;
pub mod kit;
pub mod load;
pub mod outcrop;
pub mod props;
pub mod sheet;
pub mod structures;
pub mod tracked;
pub mod vehicles;
pub mod vessels;
pub mod wheeled;
pub mod wreck;
mod wreck_plan;

/// Where set v6 is written by default.
pub const DIR: &str = "assets/set_v6";

/// One family of models of set v6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Vehicles,
    Structures,
    Infantry,
    Props,
    Bridge,
    Outcrop,
    Wrecks,
    Rubble,
}

impl Category {
    /// Every category, in the order a plain `--set v6` runs them.
    pub const ALL: [Category; 8] = [
        Category::Vehicles,
        Category::Structures,
        Category::Infantry,
        Category::Props,
        Category::Bridge,
        Category::Outcrop,
        Category::Wrecks,
        Category::Rubble,
    ];

    /// The name on the command line.
    pub fn name(self) -> &'static str {
        match self {
            Category::Vehicles => "vehicles",
            Category::Structures => "structures",
            Category::Infantry => "infantry",
            Category::Props => "props",
            Category::Bridge => "bridge",
            Category::Outcrop => "outcrop",
            Category::Wrecks => "wrecks",
            Category::Rubble => "rubble",
        }
    }

    /// The category of a command-line name.
    ///
    /// # Errors
    /// The list of valid names, when `s` is none of them.
    pub fn parse(s: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|c| c.name() == s)
            .ok_or_else(|| {
                let names: Vec<&str> = Self::ALL.iter().map(|c| c.name()).collect();
                format!(
                    "unknown category `{s}`, expected one of {}",
                    names.join(", ")
                )
            })
    }

    /// The files of this category: `(file name, bytes)`, in a fixed order, relative to [`DIR`].
    pub fn files(self) -> Vec<(String, Vec<u8>)> {
        match self {
            Category::Vehicles => vehicles::files(),
            Category::Structures => structures::files(),
            Category::Infantry => infantry::files(),
            Category::Props => props::files(),
            Category::Bridge => bridge::files(),
            Category::Outcrop => outcrop::files(),
            Category::Wrecks => wreck::files(),
            Category::Rubble => structures::ruin::files(),
        }
    }
}

/// The files of the given categories (all of them for `None`), in category order.
pub fn files(only: Option<Category>) -> Vec<(String, Vec<u8>)> {
    let cats: Vec<Category> = only.map_or_else(|| Category::ALL.to_vec(), |c| vec![c]);
    cats.into_iter().flat_map(Category::files).collect()
}
