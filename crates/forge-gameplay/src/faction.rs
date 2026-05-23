//! Team / faction identity and stance relations.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// Opaque team id. 0 is conventionally the "neutral / unowned" faction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Faction(pub u16);

impl Component for Faction {}

impl Faction {
    pub const NEUTRAL: Faction = Faction(0);
}

/// Diplomatic stance between two factions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stance {
    Ally,
    Neutral,
    Hostile,
}

/// Table of diplomatic stances, stored as a world resource.
///
/// The matrix is `NxN` where `N = factions`. `stance(a, b)` must equal `stance(b, a)`
/// — helpers `set` and `new` enforce symmetry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactionTable {
    relations: Vec<Vec<Stance>>,
    /// Which faction the local player controls (if any).
    pub local_player: Option<Faction>,
}

impl FactionTable {
    /// Create a symmetric table of `factions` entries, defaulting to `Neutral`
    /// between different factions and `Ally` with self.
    pub fn new(factions: u16) -> Self {
        let n = factions as usize;
        let mut relations = vec![vec![Stance::Neutral; n]; n];
        for (i, row) in relations.iter_mut().enumerate() {
            row[i] = Stance::Ally;
        }
        Self {
            relations,
            local_player: None,
        }
    }

    pub fn count(&self) -> u16 {
        self.relations.len() as u16
    }

    pub fn stance(&self, a: Faction, b: Faction) -> Stance {
        let (ai, bi) = (a.0 as usize, b.0 as usize);
        self.relations
            .get(ai)
            .and_then(|row| row.get(bi))
            .copied()
            .or_else(|| {
                self.relations
                    .get(bi)
                    .and_then(|row| row.get(ai))
                    .copied()
            })
            .unwrap_or(Stance::Neutral)
    }

    /// Set the stance between `a` and `b` (mirrored).
    pub fn set(&mut self, a: Faction, b: Faction, stance: Stance) {
        let (ai, bi) = (a.0 as usize, b.0 as usize);
        if let Some(row) = self.relations.get_mut(ai) {
            if bi < row.len() {
                row[bi] = stance;
            }
        }
        if let Some(row) = self.relations.get_mut(bi) {
            if ai < row.len() {
                row[ai] = stance;
            }
        }
    }

    pub fn is_hostile(&self, a: Faction, b: Faction) -> bool {
        self.stance(a, b) == Stance::Hostile
    }

    pub fn is_ally(&self, a: Faction, b: Faction) -> bool {
        self.stance(a, b) == Stance::Ally
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_stance_is_ally() {
        let t = FactionTable::new(3);
        assert_eq!(t.stance(Faction(0), Faction(0)), Stance::Ally);
        assert_eq!(t.stance(Faction(2), Faction(2)), Stance::Ally);
    }

    #[test]
    fn default_cross_stance_is_neutral() {
        let t = FactionTable::new(3);
        assert_eq!(t.stance(Faction(0), Faction(1)), Stance::Neutral);
    }

    #[test]
    fn set_is_mirrored() {
        let mut t = FactionTable::new(3);
        t.set(Faction(0), Faction(1), Stance::Hostile);
        assert!(t.is_hostile(Faction(0), Faction(1)));
        assert!(t.is_hostile(Faction(1), Faction(0)));
    }

    #[test]
    fn out_of_range_returns_neutral() {
        let t = FactionTable::new(2);
        assert_eq!(t.stance(Faction(0), Faction(99)), Stance::Neutral);
    }

    #[test]
    fn ragged_deserialized_relations_do_not_panic() {
        let mut t = FactionTable {
            relations: vec![vec![Stance::Ally], vec![]],
            local_player: None,
        };

        assert_eq!(t.stance(Faction(1), Faction(0)), Stance::Neutral);
        t.set(Faction(0), Faction(1), Stance::Hostile);
        assert_eq!(t.stance(Faction(0), Faction(1)), Stance::Neutral);
    }
}
