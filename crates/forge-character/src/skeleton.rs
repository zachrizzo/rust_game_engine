//! Skeleton — named attachment anchors for character parts.

use serde::{Deserialize, Serialize};

// ── Anchor ────────────────────────────────────────────────────────────────────

/// A named attachment point in skeleton-local space.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Anchor {
    pub name: String,
    pub offset: [f32; 3],
}

// ── Skeleton ──────────────────────────────────────────────────────────────────

/// A set of named anchors that define where parts attach.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skeleton {
    pub anchors: Vec<Anchor>,
}

impl Skeleton {
    /// Pre-built humanoid skeleton (~1.8 m tall).
    ///
    /// Anchors (unscaled):
    /// - root(0, 0, 0)
    /// - pelvis(0, 0.5, 0)
    /// - torso(0, 0.9, 0)
    /// - head(0, 1.45, 0)
    /// - l_shoulder(−0.25, 1.2, 0)
    /// - r_shoulder(0.25, 1.2, 0)
    /// - l_hand(−0.3, 0.75, 0)
    /// - r_hand(0.3, 0.75, 0)
    /// - l_foot(−0.12, 0.05, 0)
    /// - r_foot(0.12, 0.05, 0)
    pub fn humanoid() -> Self {
        Self {
            anchors: vec![
                Anchor {
                    name: "root".into(),
                    offset: [0.0, 0.0, 0.0],
                },
                Anchor {
                    name: "pelvis".into(),
                    offset: [0.0, 0.5, 0.0],
                },
                Anchor {
                    name: "torso".into(),
                    offset: [0.0, 0.9, 0.0],
                },
                Anchor {
                    name: "head".into(),
                    offset: [0.0, 1.45, 0.0],
                },
                Anchor {
                    name: "l_shoulder".into(),
                    offset: [-0.25, 1.2, 0.0],
                },
                Anchor {
                    name: "r_shoulder".into(),
                    offset: [0.25, 1.2, 0.0],
                },
                Anchor {
                    name: "l_hand".into(),
                    offset: [-0.3, 0.75, 0.0],
                },
                Anchor {
                    name: "r_hand".into(),
                    offset: [0.3, 0.75, 0.0],
                },
                Anchor {
                    name: "l_foot".into(),
                    offset: [-0.12, 0.05, 0.0],
                },
                Anchor {
                    name: "r_foot".into(),
                    offset: [0.12, 0.05, 0.0],
                },
            ],
        }
    }

    /// Returns the local offset of the anchor with the given name, or `None`.
    pub fn anchor_offset(&self, name: &str) -> Option<glam::Vec3> {
        self.anchors
            .iter()
            .find(|a| a.name == name)
            .map(|a| glam::Vec3::from(a.offset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn humanoid_anchor_count() {
        let sk = Skeleton::humanoid();
        assert_eq!(sk.anchors.len(), 10);
    }

    #[test]
    fn humanoid_head_above_torso() {
        let sk = Skeleton::humanoid();
        let head_y = sk.anchor_offset("head").unwrap().y;
        let torso_y = sk.anchor_offset("torso").unwrap().y;
        assert!(head_y > torso_y, "head must be above torso");
    }

    #[test]
    fn humanoid_feet_near_ground() {
        let sk = Skeleton::humanoid();
        let lf = sk.anchor_offset("l_foot").unwrap().y;
        let rf = sk.anchor_offset("r_foot").unwrap().y;
        assert!(lf < 0.2, "l_foot should be near ground, got {lf}");
        assert!(rf < 0.2, "r_foot should be near ground, got {rf}");
    }

    #[test]
    fn humanoid_total_height_reasonable() {
        let sk = Skeleton::humanoid();
        let head_y = sk.anchor_offset("head").unwrap().y;
        assert!(
            head_y > 1.3 && head_y < 1.9,
            "head anchor should be ~1.4–1.8 m, got {head_y}"
        );
    }

    #[test]
    fn anchor_offset_missing_returns_none() {
        let sk = Skeleton::humanoid();
        assert!(sk.anchor_offset("nonexistent").is_none());
    }
}
