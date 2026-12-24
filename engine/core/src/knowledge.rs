//! The rubric and reference tables, compiled in from `knowledge/*.json`.

use crate::model::{Archetype, Capability, Check, Pattern, Pillar};
use std::sync::LazyLock;

macro_rules! table {
    ($name:ident, $type:ty, $file:literal) => {
        pub fn $name() -> &'static [$type] {
            static DATA: LazyLock<Vec<$type>> = LazyLock::new(|| {
                serde_json::from_str(include_str!(concat!("../knowledge/", $file))).expect($file)
            });
            &DATA
        }
    };
}

table!(pillars, Pillar, "pillars.json");
table!(archetypes, Archetype, "archetypes.json");
table!(checks, Check, "checks.json");
table!(matrix, Capability, "matrix.json");
table!(patterns, Pattern, "patterns.json");

pub fn archetype(id: &str) -> Option<&'static Archetype> {
    archetypes().iter().find(|a| a.id == id)
}
