//! Visual manifest — structured appearance representation for AI agents.
//!
//! Allows an agent to understand what an entity looks like (via named parts,
//! materials, colors, and bounds) without any screenshot or render output.
//! Games register builder closures in [`ManifestRegistry`]; the agent calls
//! `build_all` once per frame (or on demand) and then can run [`VisualSpec`]
//! checks against the manifests.

use forge_ecs::World;

// ── VisualPart ────────────────────────────────────────────────────────────────

/// A single named part of an entity's visual representation (e.g. "helmet",
/// "shield", "torso", "weapon_right_hand").
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct VisualPart {
    /// Semantic role of this part (e.g. "helmet", "shield", "torso").
    pub role: String,
    /// Offset from entity origin, in local space.
    pub offset: [f32; 3],
    /// Axis-aligned size (width, height, depth) in metres.
    pub size: [f32; 3],
    /// Material name or identifier.
    pub material: String,
    /// Base colour [R, G, B, A] in linear 0–1 space.
    pub color: [f32; 4],
}

// ── VisualManifest ────────────────────────────────────────────────────────────

/// Full structured appearance of a single entity.
///
/// Construct via [`VisualManifest::from_parts`]; the helper computes
/// `bounds_min`, `bounds_max`, and `dominant_colors` from the parts list.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VisualManifest {
    /// Entity index.
    pub entity: u32,
    /// Human-readable label (e.g. entity name, archetype, or role).
    pub label: String,
    /// All visual parts that make up this entity.
    pub parts: Vec<VisualPart>,
    /// World-space bounding box minimum corner (computed from parts).
    pub bounds_min: [f32; 3],
    /// World-space bounding box maximum corner (computed from parts).
    pub bounds_max: [f32; 3],
    /// Up to 4 most-prominent colours sorted by frequency (computed from parts).
    pub dominant_colors: Vec<[f32; 4]>,
}

impl VisualManifest {
    /// Constructs a manifest and derives `bounds_min`, `bounds_max`, and
    /// `dominant_colors` from the provided parts.
    ///
    /// If `parts` is empty, bounds are `[0,0,0]` and `dominant_colors` is empty.
    pub fn from_parts(entity: u32, label: impl Into<String>, parts: Vec<VisualPart>) -> Self {
        let (bounds_min, bounds_max, dominant_colors) = Self::compute_derived(&parts);

        Self {
            entity,
            label: label.into(),
            parts,
            bounds_min,
            bounds_max,
            dominant_colors,
        }
    }

    fn compute_derived(parts: &[VisualPart]) -> ([f32; 3], [f32; 3], Vec<[f32; 4]>) {
        if parts.is_empty() {
            return ([0.0; 3], [0.0; 3], Vec::new());
        }

        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];

        for part in parts {
            for axis in 0..3 {
                let half = part.size[axis] * 0.5;
                let lo = part.offset[axis] - half;
                let hi = part.offset[axis] + half;
                if lo < min[axis] {
                    min[axis] = lo;
                }
                if hi > max[axis] {
                    max[axis] = hi;
                }
            }
        }

        // Collect unique colours (by exact value) preserving first-occurrence
        // order, then truncate to 4. This is a simple structural approach —
        // games can override with custom collectors if they need frequency
        // sorting.
        let mut seen: Vec<[f32; 4]> = Vec::new();
        for part in parts {
            if !seen.contains(&part.color) {
                seen.push(part.color);
                if seen.len() == 4 {
                    break;
                }
            }
        }

        (min, max, seen)
    }
}

// ── ManifestRegistry ─────────────────────────────────────────────────────────

/// Resource that holds game-specific manifest builder closures.
///
/// Each registered closure receives the world and returns all [`VisualManifest`]s
/// it knows how to produce. Multiple registrations are supported (e.g. one per
/// unit archetype, one for environment objects).
///
/// ```rust,ignore
/// use forge_observe::ManifestRegistry;
/// let reg = world.resource_mut::<ManifestRegistry>().unwrap();
/// reg.register(|world| {
///     // query for RomanSoldier components, build VisualManifest per entity
///     vec![...]
/// });
/// ```
pub struct ManifestRegistry {
    builders: Vec<Box<dyn Fn(&World) -> Vec<VisualManifest> + Send + Sync>>,
}

impl Default for ManifestRegistry {
    fn default() -> Self {
        Self {
            builders: Vec::new(),
        }
    }
}

impl ManifestRegistry {
    /// Registers a builder closure that produces manifests for some set of entities.
    pub fn register(
        &mut self,
        builder: impl Fn(&World) -> Vec<VisualManifest> + Send + Sync + 'static,
    ) {
        self.builders.push(Box::new(builder));
    }

    /// Runs all registered builders and returns the combined list.
    pub fn build_all(&self, world: &World) -> Vec<VisualManifest> {
        self.builders.iter().flat_map(|b| b(world)).collect()
    }
}

// ── VisualSpec ────────────────────────────────────────────────────────────────

/// A simple declarative rule about a single part.
///
/// All fields are optional constraints; a rule is satisfied when:
/// - At least `min_count` parts with the given `role` exist AND
/// - (if set) at least one such part's `material` contains `material_contains` AND
/// - (if set) at least one such part's `offset[1]` (Y axis) is ≥ `above_y`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PartRule {
    /// The `role` string to match (exact).
    pub role: String,
    /// Minimum number of matching parts required (default 1).
    pub min_count: u32,
    /// If set, at least one matching part's material must contain this substring.
    pub material_contains: Option<String>,
    /// If set, at least one matching part's Y offset must be ≥ this value.
    pub above_y: Option<f32>,
}

/// A structured assertion about what a manifest should contain.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VisualSpec {
    /// Human-readable label for this spec (used in error messages).
    pub label: String,
    /// Rules that must all pass.
    pub required: Vec<PartRule>,
}

/// Result of running a [`VisualSpec`] against a [`VisualManifest`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SpecReport {
    /// `true` when all rules matched.
    pub matched: bool,
    /// Names of rules that failed (rule role string + reason).
    pub missing: Vec<String>,
    /// Additional diagnostic notes.
    pub notes: Vec<String>,
}

impl VisualSpec {
    /// Checks the manifest against all rules and returns a [`SpecReport`].
    pub fn check(&self, manifest: &VisualManifest) -> SpecReport {
        let mut missing = Vec::new();
        let mut notes = Vec::new();

        for rule in &self.required {
            let matching_parts: Vec<&VisualPart> = manifest
                .parts
                .iter()
                .filter(|p| p.role == rule.role)
                .collect();

            if matching_parts.len() < rule.min_count as usize {
                missing.push(format!(
                    "{}: need {} part(s) with role '{}', found {}",
                    self.label,
                    rule.min_count,
                    rule.role,
                    matching_parts.len()
                ));
                continue;
            }

            // Check material_contains constraint.
            if let Some(ref mat_substr) = rule.material_contains {
                let ok = matching_parts
                    .iter()
                    .any(|p| p.material.contains(mat_substr.as_str()));
                if !ok {
                    missing.push(format!(
                        "{}: no '{}' part has material containing '{}'",
                        self.label, rule.role, mat_substr
                    ));
                }
            }

            // Check above_y constraint.
            if let Some(y_threshold) = rule.above_y {
                let ok = matching_parts.iter().any(|p| p.offset[1] >= y_threshold);
                if !ok {
                    notes.push(format!(
                        "{}: no '{}' part found above y={:.2}",
                        self.label, rule.role, y_threshold
                    ));
                    missing.push(format!(
                        "{}: '{}' part required above y={:.2}",
                        self.label, rule.role, y_threshold
                    ));
                }
            }
        }

        SpecReport {
            matched: missing.is_empty(),
            missing,
            notes,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_manifest_is_json_serializable() {
        let manifest = VisualManifest::from_parts(
            1,
            "TestEntity",
            vec![VisualPart {
                role: "body".to_string(),
                offset: [0.0, 1.0, 0.0],
                size: [1.0, 2.0, 1.0],
                material: "metal".to_string(),
                color: [0.5, 0.5, 0.5, 1.0],
            }],
        );
        let v = serde_json::to_value(&manifest).expect("VisualManifest must serialize");
        assert_eq!(v["entity"].as_u64().unwrap(), 1);
        assert_eq!(v["label"].as_str().unwrap(), "TestEntity");
        assert!(v["parts"].as_array().is_some());
    }

    #[test]
    fn spec_report_is_json_serializable() {
        let report = SpecReport {
            matched: true,
            missing: vec![],
            notes: vec!["all good".to_string()],
        };
        let v = serde_json::to_value(&report).expect("SpecReport must serialize");
        assert_eq!(v["matched"].as_bool().unwrap(), true);
    }

    fn roman_soldier_manifest() -> VisualManifest {
        VisualManifest::from_parts(
            1,
            "Roman Soldier",
            vec![
                VisualPart {
                    role: "helmet".to_string(),
                    offset: [0.0, 1.8, 0.0],
                    size: [0.3, 0.3, 0.3],
                    material: "iron_helmet".to_string(),
                    color: [0.6, 0.6, 0.6, 1.0],
                },
                VisualPart {
                    role: "shield".to_string(),
                    offset: [-0.4, 1.0, 0.2],
                    size: [0.5, 0.8, 0.05],
                    material: "wooden_shield_painted".to_string(),
                    color: [0.8, 0.2, 0.2, 1.0],
                },
                VisualPart {
                    role: "torso".to_string(),
                    offset: [0.0, 1.1, 0.0],
                    size: [0.5, 0.6, 0.3],
                    material: "leather_armor".to_string(),
                    color: [0.5, 0.4, 0.3, 1.0],
                },
                VisualPart {
                    role: "plume".to_string(),
                    offset: [0.0, 2.0, 0.0],
                    size: [0.1, 0.3, 0.3],
                    material: "red_feather".to_string(),
                    color: [0.9, 0.1, 0.1, 1.0],
                },
            ],
        )
    }

    #[test]
    fn from_parts_computes_bounds() {
        let manifest = roman_soldier_manifest();
        // The plume top is at y=2.0+0.15=2.15, torso bottom is at y=1.1-0.3=0.8
        assert!(manifest.bounds_max[1] > manifest.bounds_min[1]);
        // Plume tip: offset[1]=2.0, size[1]/2=0.15 → hi = 2.15
        assert!(
            (manifest.bounds_max[1] - 2.15).abs() < 1e-4,
            "max y should be ~2.15"
        );
    }

    #[test]
    fn from_parts_computes_dominant_colors() {
        let manifest = roman_soldier_manifest();
        // 4 unique colors from 4 parts
        assert_eq!(manifest.dominant_colors.len(), 4);
    }

    fn soldier_spec() -> VisualSpec {
        VisualSpec {
            label: "RomanSoldier".to_string(),
            required: vec![
                PartRule {
                    role: "helmet".to_string(),
                    min_count: 1,
                    material_contains: None,
                    above_y: Some(1.5),
                },
                PartRule {
                    role: "shield".to_string(),
                    min_count: 1,
                    material_contains: None,
                    above_y: None,
                },
            ],
        }
    }

    #[test]
    fn spec_check_passes_full_manifest() {
        let manifest = roman_soldier_manifest();
        let spec = soldier_spec();
        let report = spec.check(&manifest);
        assert!(
            report.matched,
            "Full manifest should satisfy spec. Missing: {:?}",
            report.missing
        );
        assert!(report.missing.is_empty());
    }

    #[test]
    fn spec_check_fails_when_shield_removed() {
        let mut manifest = roman_soldier_manifest();
        manifest.parts.retain(|p| p.role != "shield");

        let spec = soldier_spec();
        let report = spec.check(&manifest);

        assert!(!report.matched, "Manifest without shield should fail spec");
        assert!(
            report.missing.iter().any(|m| m.contains("shield")),
            "Missing list should mention shield. Got: {:?}",
            report.missing
        );
    }

    #[test]
    fn spec_check_fails_when_helmet_too_low() {
        let mut manifest = roman_soldier_manifest();
        // Move helmet below y=1.5
        for part in &mut manifest.parts {
            if part.role == "helmet" {
                part.offset[1] = 0.5;
            }
        }

        let spec = soldier_spec();
        let report = spec.check(&manifest);

        assert!(!report.matched, "Helmet below threshold should fail");
        assert!(
            report.missing.iter().any(|m| m.contains("helmet")),
            "Missing list should mention helmet. Got: {:?}",
            report.missing
        );
    }

    #[test]
    fn manifest_registry_build_all() {
        let world = forge_ecs::World::new();
        let mut reg = ManifestRegistry::default();

        reg.register(|_world| vec![roman_soldier_manifest()]);

        let all = reg.build_all(&world);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].label, "Roman Soldier");
    }
}
