//! ASCII silhouette rendering for AI verification.

use forge_observe::VisualManifest;
use serde::{Deserialize, Serialize};

/// Which plane to project onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    /// Project onto the XY plane (front view).
    Front,
    /// Project onto the ZY plane (side view).
    Side,
}

/// Renders a `w × h` ASCII silhouette of `manifest`.
///
/// Each cell is filled with the first character of the part's material name
/// (falling back to `#`) for the last part whose bounding box covers it.
/// Y axis goes UP (row 0 = top of the image).
///
/// Returns `h` rows joined by `'\n'`.
pub fn ascii_silhouette(manifest: &VisualManifest, view: View, w: usize, h: usize) -> String {
    if w == 0 || h == 0 || manifest.parts.is_empty() {
        return (0..h).map(|_| " ".repeat(w)).collect::<Vec<_>>().join("\n");
    }

    // Find the bounding box of the projection.
    let (mut min_h_axis, mut max_h_axis) = (f32::MAX, f32::MIN);
    let (mut min_v_axis, mut max_v_axis) = (f32::MAX, f32::MIN);

    for part in &manifest.parts {
        let (hc, vc, hsize, vsize) = projected(part, &view);
        let hh = hsize * 0.5;
        let hv = vsize * 0.5;
        if hc - hh < min_h_axis {
            min_h_axis = hc - hh;
        }
        if hc + hh > max_h_axis {
            max_h_axis = hc + hh;
        }
        if vc - hv < min_v_axis {
            min_v_axis = vc - hv;
        }
        if vc + hv > max_v_axis {
            max_v_axis = vc + hv;
        }
    }

    // Add a small padding so parts right at the edge don't clip.
    let h_pad = (max_h_axis - min_h_axis) * 0.05 + 1e-4;
    let v_pad = (max_v_axis - min_v_axis) * 0.05 + 1e-4;
    min_h_axis -= h_pad;
    max_h_axis += h_pad;
    min_v_axis -= v_pad;
    max_v_axis += v_pad;

    let h_span = (max_h_axis - min_h_axis).max(1e-4);
    let v_span = (max_v_axis - min_v_axis).max(1e-4);

    // Build pixel grid (last-wins).
    let mut grid = vec![vec![' '; w]; h];

    for part in &manifest.parts {
        let fill_char = material_char(&part.material);

        let (hc, vc, hsize, vsize) = projected(part, &view);
        let hh = hsize * 0.5;
        let hv = vsize * 0.5;

        // Map world bounds to grid cell ranges.
        let col_lo = world_to_col(hc - hh, min_h_axis, h_span, w);
        let col_hi = world_to_col(hc + hh, min_h_axis, h_span, w);
        let row_lo = world_to_row(vc + hv, min_v_axis, v_span, h); // higher Y → lower row index
        let row_hi = world_to_row(vc - hv, min_v_axis, v_span, h);

        for row in row_lo..=row_hi.min(h.saturating_sub(1)) {
            for col in col_lo..=col_hi.min(w.saturating_sub(1)) {
                grid[row][col] = fill_char;
            }
        }
    }

    grid.into_iter()
        .map(|row| row.into_iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

// ── helpers ───────────────────────────────────────────────────────────────────

/// Pick the silhouette character for a material. Strips a common engine prefix
/// (`vk_`, `mat_`) first so distinct materials map to distinct letters
/// (`vk_bronze`→'b', `vk_red_crest`→'r', `vk_gladius`→'g') instead of every
/// `vk_`-prefixed material collapsing to 'v'.
fn material_char(material: &str) -> char {
    let stripped = material
        .strip_prefix("vk_")
        .or_else(|| material.strip_prefix("mat_"))
        .unwrap_or(material);
    stripped.chars().next().unwrap_or('#')
}

/// Returns (horizontal_centre, vertical_centre, horizontal_size, vertical_size)
/// for the given view.
fn projected(part: &forge_observe::VisualPart, view: &View) -> (f32, f32, f32, f32) {
    match view {
        View::Front => {
            // XY plane: horizontal=X, vertical=Y
            (part.offset[0], part.offset[1], part.size[0], part.size[1])
        }
        View::Side => {
            // ZY plane: horizontal=Z, vertical=Y
            (part.offset[2], part.offset[1], part.size[2], part.size[1])
        }
    }
}

fn world_to_col(x: f32, min: f32, span: f32, w: usize) -> usize {
    let t = ((x - min) / span).clamp(0.0, 1.0);
    ((t * (w as f32 - 1.0)) as usize).min(w.saturating_sub(1))
}

fn world_to_row(y: f32, min: f32, span: f32, h: usize) -> usize {
    // Y increases upward; row 0 is the top.
    let t = 1.0 - ((y - min) / span).clamp(0.0, 1.0);
    ((t * (h as f32 - 1.0)) as usize).min(h.saturating_sub(1))
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::def::{PartDef, Symmetry};
    use crate::manifest::character_manifest;
    use crate::skeleton::Skeleton;
    use crate::CharacterDef;
    use forge_observe::VisualPart;

    fn single_part_manifest() -> forge_observe::VisualManifest {
        forge_observe::VisualManifest::from_parts(
            1,
            "Test",
            vec![VisualPart {
                role: "torso".into(),
                offset: [0.0, 0.9, 0.0],
                size: [0.5, 0.6, 0.3],
                material: "metal".into(),
                color: [0.5, 0.5, 0.5, 1.0],
            }],
        )
    }

    #[test]
    fn ascii_silhouette_returns_correct_line_count() {
        let manifest = single_part_manifest();
        let output = ascii_silhouette(&manifest, View::Front, 20, 28);
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 28, "should have exactly 28 rows");
        for line in &lines {
            assert_eq!(line.chars().count(), 20, "each row should be 20 chars wide");
        }
    }

    #[test]
    fn ascii_front_and_side_differ() {
        let def = CharacterDef {
            label: "Test".into(),
            skeleton: Skeleton::humanoid(),
            parts: vec![
                PartDef {
                    role: "torso".into(),
                    anchor: "torso".into(),
                    local_offset: [0.0, 0.0, 0.0],
                    size: [0.5, 0.6, 0.3],
                    material: "metal".into(),
                    color: [0.5, 0.5, 0.5, 1.0],
                    symmetry: Symmetry::None,
                    layer: 0,
                },
                PartDef {
                    role: "shield".into(),
                    anchor: "l_shoulder".into(),
                    local_offset: [0.0, 0.0, 0.3],
                    size: [0.05, 0.6, 0.4],
                    material: "wood".into(),
                    color: [0.6, 0.4, 0.2, 1.0],
                    symmetry: Symmetry::None,
                    layer: 0,
                },
            ],
            scale: 1.0,
            expected_spec: None,
        };
        let manifest = character_manifest(&def);
        let front = ascii_silhouette(&manifest, View::Front, 20, 20);
        let side = ascii_silhouette(&manifest, View::Side, 20, 20);
        assert_ne!(
            front, side,
            "Front and Side views should differ for this def"
        );
    }

    #[test]
    fn ascii_torso_column_has_filled_cells() {
        let manifest = single_part_manifest();
        let output = ascii_silhouette(&manifest, View::Front, 20, 20);
        // The torso is centred, so the middle column should have filled chars.
        let mid_col = 20 / 2;
        let filled = output
            .lines()
            .any(|line| line.chars().nth(mid_col).map(|c| c != ' ').unwrap_or(false));
        assert!(
            filled,
            "torso column should have filled cells in the front view"
        );
    }

    #[test]
    fn ascii_non_empty_manifest_produces_non_empty_output() {
        let manifest = single_part_manifest();
        let output = ascii_silhouette(&manifest, View::Front, 20, 10);
        assert!(output.chars().any(|c| c != ' ' && c != '\n'));
    }
}
