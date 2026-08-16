include!(concat!(env!("OUT_DIR"), "/arc_field.rs"));

use alloc::sync::Arc;
use prost::Message;

/// The generated `Foo::bar` field is wrapped in an `Arc<Bar>`.
#[test]
fn test_bar_is_arc() {
    let _ = Foo {
        bar: Some(Arc::new(Bar {
            name: "hello".to_string(),
            value: 42,
        })),
        extra: "world".to_string(),
    };
}

/// Encoding a `Foo` with an `Arc<Bar>` produces the same wire bytes as an
/// equivalent message without the Arc wrapper (i.e., the wire format is
/// unchanged by the Arc wrapping).
#[test]
fn test_arc_field_wire_format_matches_boxed() {
    let foo = Foo {
        bar: Some(Arc::new(Bar {
            name: "alpha".to_string(),
            value: 7,
        })),
        extra: "beta".to_string(),
    };

    // Manually build the equivalent wire bytes: field 1 (Bar, length-delimited)
    // then field 2 (string "beta").
    let inner = Bar {
        name: "alpha".to_string(),
        value: 7,
    };
    let inner_bytes = inner.encode_to_vec();
    let mut expected = Vec::new();
    // tag=1, wire_type=LEN
    expected.push(0x0a);
    // length prefix
    prost::encoding::encode_varint(inner_bytes.len() as u64, &mut expected);
    expected.extend_from_slice(&inner_bytes);
    // tag=2, wire_type=LEN
    expected.push(0x12);
    prost::encoding::encode_varint(4, &mut expected);
    expected.extend_from_slice(b"beta");

    assert_eq!(foo.encode_to_vec(), expected);
}

/// Encoding does not clone the underlying `Bar`: the reference count on the
/// shared `Arc` stays the same before and after `encode_to_vec`.
#[test]
fn test_encode_does_not_clone_arc_contents() {
    let bar = Arc::new(Bar {
        name: "shared".to_string(),
        value: 99,
    });
    let foo = Foo {
        bar: Some(bar.clone()),
        extra: String::new(),
    };
    // Two strong refs: one held by `bar`, one inside `foo.bar`.
    assert_eq!(Arc::strong_count(&bar), 2);
    let _ = foo.encode_to_vec();
    // Encode must not have cloned the inner Bar — count unchanged.
    assert_eq!(Arc::strong_count(&bar), 2);
}

/// Round-trip: encode a Foo, decode it back, verify the Arc'd field survives.
#[test]
fn test_arc_field_roundtrip() {
    let original = Foo {
        bar: Some(Arc::new(Bar {
            name: "roundtrip".to_string(),
            value: 12345,
        })),
        extra: "keep".to_string(),
    };
    let bytes = original.encode_to_vec();
    let decoded = Foo::decode(&*bytes).unwrap();
    assert_eq!(decoded, original);

    let bar = decoded.bar.expect("bar decoded");
    assert_eq!(bar.name, "roundtrip");
    assert_eq!(bar.value, 12345);
}

/// Decoding into an existing message uses `Arc::make_mut`: if the existing
/// Arc is uniquely owned, decode mutates in place; if shared, decode clones.
/// This test exercises both branches by calling `merge` on a Foo whose `bar`
/// slot is populated.
#[test]
fn test_arc_field_merge_via_make_mut() {
    // Encode a Foo with a fresh bar.
    let updater = Foo {
        bar: Some(Arc::new(Bar {
            name: "updated".to_string(),
            value: 2,
        })),
        extra: String::new(),
    };
    let bytes = updater.encode_to_vec();

    // Uniquely-owned target: merge should mutate the inner Bar in place
    // (no extra clone triggered by `Arc::make_mut`).
    let mut target = Foo {
        bar: Some(Arc::new(Bar {
            name: "original".to_string(),
            value: 1,
        })),
        extra: "x".to_string(),
    };
    target.merge(&*bytes).unwrap();
    let bar = target.bar.as_ref().expect("bar merged");
    // Proto3 merge semantics: repeated singular fields overwrite.
    assert_eq!(bar.name, "updated");
    assert_eq!(bar.value, 2);

    // Shared target: merging should still succeed and produce the merged
    // value in the target's Arc; the other holder is untouched.
    let shared = Arc::new(Bar {
        name: "original".to_string(),
        value: 1,
    });
    let mut target = Foo {
        bar: Some(shared.clone()),
        extra: String::new(),
    };
    assert_eq!(Arc::strong_count(&shared), 2);
    target.merge(&*bytes).unwrap();
    // The shared Arc is untouched.
    assert_eq!(shared.name, "original");
    assert_eq!(shared.value, 1);
    // The merged Foo has the new value.
    let bar = target.bar.as_ref().expect("bar merged");
    assert_eq!(bar.name, "updated");
    assert_eq!(bar.value, 2);
}

/// `Foo::default()` produces `bar: None`, and encoding an empty Foo yields
/// no bytes (all fields defaulted).
#[test]
fn test_arc_field_default_and_empty_encoding() {
    let empty = Foo::default();
    assert!(empty.bar.is_none());
    assert!(empty.extra.is_empty());
    assert!(empty.encode_to_vec().is_empty());
}
