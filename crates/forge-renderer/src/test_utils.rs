//! Shared test utilities for the renderer crate.

/// Assert that a value survives a JSON serialize-then-deserialize roundtrip
/// and produces an equal value.
macro_rules! assert_json_roundtrip {
    ($value:expr, $ty:ty) => {{
        let original: $ty = $value;
        let json = serde_json::to_string(&original).expect("serialize");
        let deserialized: $ty = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(original, deserialized);
    }};
}

/// Assert that two `f32` values are approximately equal within the given
/// tolerance. Replaces the repetitive `(a - b).abs() < eps` pattern
/// scattered across renderer tests.
macro_rules! assert_f32_near {
    ($left:expr, $right:expr, $eps:expr) => {{
        let (left, right, eps) = ($left as f32, $right as f32, $eps as f32);
        assert!(
            (left - right).abs() < eps,
            "assertion failed: |{} - {}| = {} >= {}",
            left,
            right,
            (left - right).abs(),
            eps,
        );
    }};
    ($left:expr, $right:expr) => {
        $crate::test_utils::assert_f32_near!($left, $right, 1e-5)
    };
}

pub(crate) use assert_f32_near;
pub(crate) use assert_json_roundtrip;
