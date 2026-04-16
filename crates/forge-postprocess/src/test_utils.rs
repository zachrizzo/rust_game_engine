//! Shared test utilities for the postprocess crate.

/// Assert that a value survives a RON serialize-then-deserialize roundtrip
/// and produces an equal value.
///
/// Usage: `assert_ron_roundtrip!(BloomConfig { threshold: 0.8, .. });`
macro_rules! assert_ron_roundtrip {
    ($value:expr, $ty:ty) => {{
        let original: $ty = $value;
        let serialized = ron::to_string(&original).expect("serialize");
        let deserialized: $ty = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(original, deserialized);
    }};
}

pub(crate) use assert_ron_roundtrip;
