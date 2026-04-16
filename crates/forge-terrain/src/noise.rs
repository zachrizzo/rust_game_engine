//! Shared Perlin noise primitives and LCG utilities used by both the voxel
//! generation system and the heightmap-based procedural terrain generator.

/// LCG multiplier constant (same as the PCG family).
pub const LCG_MULTIPLIER: u64 = 6364136223846793005;
/// LCG increment constant.
pub const LCG_INCREMENT: u64 = 1442695040888963407;

/// Advance an LCG state by one step.
#[inline]
pub fn lcg_step(state: u64) -> u64 {
    state
        .wrapping_mul(LCG_MULTIPLIER)
        .wrapping_add(LCG_INCREMENT)
}

/// Build a 512-entry permutation table seeded from a `u64` seed.
pub fn build_perm_table(seed: u64) -> [u8; 512] {
    let mut perm = [0u8; 256];
    for i in 0..256u16 {
        perm[i as usize] = i as u8;
    }
    let mut rng = seed;
    for i in (1..256).rev() {
        rng = lcg_step(rng);
        let j = (rng >> 33) as usize % (i + 1);
        perm.swap(i, j);
    }
    let mut table = [0u8; 512];
    for i in 0..512 {
        table[i] = perm[i % 256];
    }
    table
}

/// Quintic fade curve for Perlin noise.
#[inline]
pub fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Linear interpolation (re-exported from `forge_math`).
pub use forge_math::interpolation::lerp;

/// 2D gradient function for Perlin noise.
#[inline]
pub fn grad2d(hash: u8, x: f32, y: f32) -> f32 {
    match hash & 3 {
        0 => x + y,
        1 => -x + y,
        2 => x - y,
        _ => -x - y,
    }
}

/// 3D gradient function for Perlin noise.
#[inline]
pub fn grad3d(hash: u8, x: f32, y: f32, z: f32) -> f32 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    let a = if h & 1 == 0 { u } else { -u };
    let b = if h & 2 == 0 { v } else { -v };
    a + b
}

/// Classic 2D Perlin noise, result in `[0, 1]`.
pub fn perlin2d(perm: &[u8; 512], x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32 & 255;
    let yi = y.floor() as i32 & 255;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let u = fade(xf);
    let v = fade(yf);
    let xi = xi as usize;
    let yi = yi as usize;
    let aa = perm[perm[xi] as usize + yi];
    let ab = perm[perm[xi] as usize + yi + 1];
    let ba = perm[perm[xi + 1] as usize + yi];
    let bb = perm[perm[xi + 1] as usize + yi + 1];
    let x1 = lerp(grad2d(aa, xf, yf), grad2d(ba, xf - 1.0, yf), u);
    let x2 = lerp(
        grad2d(ab, xf, yf - 1.0),
        grad2d(bb, xf - 1.0, yf - 1.0),
        u,
    );
    (lerp(x1, x2, v) + 1.0) * 0.5
}

/// Classic 3D Perlin noise, result in `[0, 1]`.
pub fn perlin3d(perm: &[u8; 512], x: f32, y: f32, z: f32) -> f32 {
    let xi = x.floor() as i32 & 255;
    let yi = y.floor() as i32 & 255;
    let zi = z.floor() as i32 & 255;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let zf = z - z.floor();
    let u = fade(xf);
    let v = fade(yf);
    let w = fade(zf);
    let xi = xi as usize;
    let yi = yi as usize;
    let zi = zi as usize;

    let a = perm[xi] as usize + yi;
    let aa = perm[a] as usize + zi;
    let ab = perm[a + 1] as usize + zi;
    let b = perm[xi + 1] as usize + yi;
    let ba = perm[b] as usize + zi;
    let bb = perm[b + 1] as usize + zi;

    let x1 = lerp(
        grad3d(perm[aa], xf, yf, zf),
        grad3d(perm[ba], xf - 1.0, yf, zf),
        u,
    );
    let x2 = lerp(
        grad3d(perm[ab], xf, yf - 1.0, zf),
        grad3d(perm[bb], xf - 1.0, yf - 1.0, zf),
        u,
    );
    let y1 = lerp(x1, x2, v);

    let x3 = lerp(
        grad3d(perm[aa + 1], xf, yf, zf - 1.0),
        grad3d(perm[ba + 1], xf - 1.0, yf, zf - 1.0),
        u,
    );
    let x4 = lerp(
        grad3d(perm[ab + 1], xf, yf - 1.0, zf - 1.0),
        grad3d(perm[bb + 1], xf - 1.0, yf - 1.0, zf - 1.0),
        u,
    );
    let y2 = lerp(x3, x4, v);

    (lerp(y1, y2, w) + 1.0) * 0.5
}

/// Generic octave accumulation loop for FBM-style noise.
///
/// For each octave, calls `sample_fn(freq)` to obtain a per-octave contribution,
/// accumulates with amplitude weighting, then scales frequency and amplitude.
/// Returns the normalized result in `[0, 1]`.
fn accumulate_octaves(
    octaves: u32,
    frequency: f32,
    lacunarity: f32,
    persistence: f32,
    mut sample_fn: impl FnMut(f32) -> f32,
) -> f32 {
    let mut value = 0.0f32;
    let mut freq = frequency;
    let mut amp = 1.0f32;
    let mut max_amp = 0.0f32;
    for _ in 0..octaves {
        value += sample_fn(freq) * amp;
        max_amp += amp;
        freq *= lacunarity;
        amp *= persistence;
    }
    value / max_amp
}

/// Fractional Brownian motion: sum of 2D Perlin noise octaves, result in `[0, 1]`.
pub fn fbm2d(
    perm: &[u8; 512],
    x: f32,
    y: f32,
    octaves: u32,
    frequency: f32,
    lacunarity: f32,
    persistence: f32,
) -> f32 {
    accumulate_octaves(octaves, frequency, lacunarity, persistence, |freq| {
        perlin2d(perm, x * freq, y * freq)
    })
}

/// Ridged FBM: absolute value gives sharp ridges, result in `[0, 1]`.
pub fn ridged_fbm2d(
    perm: &[u8; 512],
    x: f32,
    y: f32,
    octaves: u32,
    frequency: f32,
    lacunarity: f32,
    persistence: f32,
) -> f32 {
    accumulate_octaves(octaves, frequency, lacunarity, persistence, |freq| {
        let n = perlin2d(perm, x * freq, y * freq);
        let ridge = 1.0 - (n * 2.0 - 1.0).abs();
        ridge * ridge
    })
}

/// Simple hash combining a seed with two integer coordinates.
pub fn simple_hash(seed: u64, x: i32, z: i32) -> u64 {
    let mut h = seed;
    h = h.wrapping_add(x as u64).wrapping_mul(LCG_MULTIPLIER);
    h = h.wrapping_add(z as u64).wrapping_mul(LCG_INCREMENT);
    h ^ (h >> 33)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_perm_table_is_permutation() {
        let table = build_perm_table(42);
        // First 256 entries should be a permutation of 0..256
        let mut counts = [0u32; 256];
        for i in 0..256 {
            counts[table[i] as usize] += 1;
        }
        for c in &counts {
            assert_eq!(*c, 1, "permutation table is not a true permutation");
        }
        // Second half mirrors the first
        for i in 0..256 {
            assert_eq!(table[i], table[i + 256]);
        }
    }

    #[test]
    fn test_perlin2d_range() {
        let perm = build_perm_table(42);
        for i in 0..100 {
            let v = perlin2d(&perm, i as f32 * 0.1, i as f32 * 0.13);
            assert!(v >= 0.0 && v <= 1.0, "perlin2d out of [0,1]: {v}");
        }
    }

    #[test]
    fn test_perlin3d_range() {
        let perm = build_perm_table(99);
        for i in 0..100 {
            let v = perlin3d(
                &perm,
                i as f32 * 0.1,
                i as f32 * 0.07,
                i as f32 * 0.13,
            );
            assert!(v >= 0.0 && v <= 1.0, "perlin3d out of [0,1]: {v}");
        }
    }

    #[test]
    fn test_fbm2d_range() {
        let perm = build_perm_table(42);
        for i in 0..50 {
            let v = fbm2d(&perm, i as f32 * 0.5, i as f32 * 0.3, 4, 0.01, 2.0, 0.5);
            assert!(v >= 0.0 && v <= 1.0, "fbm2d out of [0,1]: {v}");
        }
    }

    #[test]
    fn test_lcg_step_deterministic() {
        let a = lcg_step(42);
        let b = lcg_step(42);
        assert_eq!(a, b);
        assert_ne!(a, 42);
    }
}
