//! Resource wallets, harvestable nodes, and producers / recipes.

use std::collections::VecDeque;

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// Resource channels. Three is enough for most RTS templates (wood/gold/food,
/// minerals/gas/population, etc.); games that need more can extend locally.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResourceKind {
    Primary,
    Secondary,
    Tertiary,
}

impl ResourceKind {
    pub fn index(self) -> usize {
        match self {
            ResourceKind::Primary => 0,
            ResourceKind::Secondary => 1,
            ResourceKind::Tertiary => 2,
        }
    }
}

/// Per-faction resource balance. Typically stored on a "faction state" entity,
/// not on individual units.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceWallet(pub [u32; 3]);

impl Component for ResourceWallet {}

impl ResourceWallet {
    pub fn get(&self, kind: ResourceKind) -> u32 {
        self.0[kind.index()]
    }

    pub fn add(&mut self, kind: ResourceKind, amount: u32) {
        let slot = &mut self.0[kind.index()];
        *slot = slot.saturating_add(amount);
    }

    /// Try to debit `amount` from `kind`. Returns `true` on success, `false`
    /// and leaves the wallet unchanged if insufficient.
    pub fn try_spend(&mut self, kind: ResourceKind, amount: u32) -> bool {
        let slot = &mut self.0[kind.index()];
        if *slot >= amount {
            *slot -= amount;
            true
        } else {
            false
        }
    }
}

/// A harvestable world node (crystal cluster, tree, ore vein).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceNode {
    pub kind: ResourceKind,
    pub remaining: u32,
}

impl Component for ResourceNode {}

/// Recipe describing a unit/building production job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductionRecipe {
    /// Prefab key to spawn on completion.
    pub output_prefab: String,
    pub cost: ResourceWallet,
    /// Seconds to produce.
    pub duration: f32,
}

/// Entity that consumes queued recipes over time. `progress` is seconds into
/// the current recipe.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Producer {
    pub queue: VecDeque<ProductionRecipe>,
    pub progress: f32,
}

impl Component for Producer {}

impl Producer {
    pub fn enqueue(&mut self, recipe: ProductionRecipe) {
        self.queue.push_back(recipe);
    }

    pub fn current(&self) -> Option<&ProductionRecipe> {
        self.queue.front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wallet_add_and_spend() {
        let mut w = ResourceWallet::default();
        w.add(ResourceKind::Primary, 50);
        assert_eq!(w.get(ResourceKind::Primary), 50);
        assert!(w.try_spend(ResourceKind::Primary, 30));
        assert_eq!(w.get(ResourceKind::Primary), 20);
        assert!(!w.try_spend(ResourceKind::Primary, 999));
        assert_eq!(w.get(ResourceKind::Primary), 20);
    }

    #[test]
    fn wallet_saturates_on_overflow() {
        let mut w = ResourceWallet::default();
        w.add(ResourceKind::Primary, u32::MAX - 1);
        w.add(ResourceKind::Primary, 100);
        assert_eq!(w.get(ResourceKind::Primary), u32::MAX);
    }

    #[test]
    fn producer_queue_order() {
        let r1 = ProductionRecipe {
            output_prefab: "a".into(),
            cost: ResourceWallet::default(),
            duration: 1.0,
        };
        let r2 = ProductionRecipe {
            output_prefab: "b".into(),
            cost: ResourceWallet::default(),
            duration: 2.0,
        };
        let mut p = Producer::default();
        p.enqueue(r1.clone());
        p.enqueue(r2.clone());
        assert_eq!(p.current(), Some(&r1));
    }
}
