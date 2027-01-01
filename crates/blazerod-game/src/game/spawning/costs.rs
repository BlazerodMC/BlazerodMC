//! What a biome makes of the creatures already around (`spawn_costs`, `PotentialCalculator`):
//! each weighs on the places near it, and one more appears only where that stays small.

use std::sync::LazyLock;

use blazerod_data::WORLDGEN;
use blazerod_data::synced::WORLDGEN_BIOME;
use serde_json::Value;

use super::{Game, Round};
use crate::mob::{Category, Mob, Species};

/// What one of a kind weighs, and the most weight it puts up with.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cost {
    charge: f64,
    budget: f64,
}

/// The costs of each biome, by its id.
static COSTS: LazyLock<Vec<Vec<(String, Cost)>>> = LazyLock::new(|| {
    let biomes = WORLDGEN
        .iter()
        .find(|(registry, _)| *registry == "worldgen/biome");
    let biomes = biomes.map_or(&[][..], |found| found.1);
    let short = |name: &str| name.strip_prefix("minecraft:").unwrap_or(name).to_owned();
    let names = WORLDGEN_BIOME.registry.entries.iter();
    names
        .map(|name| {
            let found = biomes.iter().find(|biome| short(biome.0) == short(name));
            found.map_or_else(Vec::new, |biome| read(biome.1))
        })
        .collect()
});

fn read(written: &str) -> Vec<(String, Cost)> {
    let Ok(biome) = serde_json::from_str::<Value>(written) else {
        return Vec::new();
    };
    let costs = biome
        .get("attributes")
        .and_then(|all| all.get("minecraft:gameplay/natural_mob_spawns"))
        .and_then(|spawns| spawns.get("argument")?.get("spawn_costs")?.as_object());
    let number = |cost: &Value, key| cost.get(key).and_then(Value::as_f64);
    costs
        .into_iter()
        .flatten()
        .filter_map(|(kind, cost)| {
            let charge = number(cost, "charge")?;
            let budget = number(cost, "energy_budget")?;
            Some((kind.clone(), Cost { charge, budget }))
        })
        .collect()
}

/// The square of the distance between two cells.
fn squared(a: [i32; 3], b: [i32; 3]) -> f64 {
    (0..3).map(|i| f64::from(a[i] - b[i]).powi(2)).sum()
}

impl Round {
    /// A creature of that weight appeared at `at`.
    pub(super) fn charged(&mut self, at: [i32; 3], charge: f64) {
        if let Some(charges) = self.charges.as_mut().filter(|_| charge != 0.0) {
            charges.push((at, charge));
        }
    }
}

impl Game {
    /// What one of `species` may cost at `at`: none where the weight around is too much
    /// already, and 0 where it weighs nothing.
    pub(super) fn afforded(
        &self,
        species: &Species,
        at: [i32; 3],
        round: &mut Round,
    ) -> Option<f64> {
        let Some(cost) = self.cost(species, at) else {
            return Some(0.0);
        };
        // Gathered once a tick, and only where a biome asks.
        let charges = round.charges.get_or_insert_with(|| self.charges());
        let near = charges
            .iter()
            .map(|&(there, charge)| match squared(there, at) {
                0.0 => f64::INFINITY,
                far => charge / far.sqrt(),
            });
        (near.sum::<f64>() * cost.charge <= cost.budget).then_some(cost.charge)
    }

    fn cost(&self, species: &Species, at: [i32; 3]) -> Option<Cost> {
        let costs = COSTS.get(usize::from(self.biome_at(at)?))?;
        if costs.is_empty() {
            return None;
        }
        let name = species.kind.name();
        costs.iter().find(|cost| cost.0 == name).map(|cost| cost.1)
    }

    /// Where those which count for a cap are, and what they weigh.
    fn charges(&self) -> Vec<([i32; 3], f64)> {
        let mobs = self.mobs();
        let counted = mobs
            .iter()
            .filter(|mob: &&Mob| !mob.persistent() && mob.species.category != Category::Misc);
        counted
            .filter_map(|mob| {
                let at = mob.position.map(|c| c.floor() as i32);
                Some((at, self.cost(mob.species, at)?.charge))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
