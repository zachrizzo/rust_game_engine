//! Shared test utilities for the atmosphere crate.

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

pub(crate) use assert_json_roundtrip;
