//! Pattern: Decorator (test) – hostile glTF files meet the gate: no outside source, no cut container, no flood of parts.

use crate::model_check::{Fault, ModelLimits, floor, inspect};
use crate::models::Held;

pub(crate) fn glb(json: &str) -> Vec<u8> {
    with_bin(json, &[0; 8])
}

pub(crate) fn with_bin(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut json = json.as_bytes().to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let total = u32::try_from(20 + json.len() + 8 + bin.len()).expect("small");
    let mut out = b"glTF".to_vec();
    out.extend(2u32.to_le_bytes());
    out.extend(total.to_le_bytes());
    out.extend(u32::try_from(json.len()).expect("small").to_le_bytes());
    out.extend(0x4E4F_534Au32.to_le_bytes());
    out.extend(json);
    out.extend(u32::try_from(bin.len()).expect("small").to_le_bytes());
    out.extend(0x004E_4942u32.to_le_bytes());
    out.extend(bin);
    out
}

const PLAIN: &str = r#"{"asset":{"version":"2.0"},"nodes":[{}],"buffers":[{"byteLength":8}]}"#;

#[test]
fn a_plain_file_passes() {
    assert_eq!(inspect(&glb(PLAIN), &ModelLimits::default()), Ok(()));
}

#[test]
fn no_uri_is_followed_whatever_it_looks_like() {
    for uri in [
        "a.bin",
        "../a.bin",
        "/etc/passwd",
        "file:///etc/passwd",
        "embedded://x.glb",
        "fs-model://other.glb",
        "https://example.org/a.bin",
        "data:application/octet-stream;base64,AAAA",
    ] {
        for part in ["buffers", "images"] {
            let json = format!(
                r#"{{"asset":{{"version":"2.0"}},"{part}":[{{"uri":"{uri}","byteLength":4}}]}}"#
            );
            assert_eq!(
                inspect(&glb(&json), &ModelLimits::default()),
                Err(Fault::External),
                "{part} {uri}"
            );
        }
    }
}

#[test]
fn a_second_buffer_is_an_outside_source() {
    let json = r#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":4},{"byteLength":4}]}"#;
    assert_eq!(
        inspect(&glb(json), &ModelLimits::default()),
        Err(Fault::External)
    );
}

#[test]
fn a_required_extension_we_do_not_read_is_refused() {
    let json = r#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_draco_mesh_compression"]}"#;
    assert_eq!(
        inspect(&glb(json), &ModelLimits::default()),
        Err(Fault::Extension)
    );
    let json = r#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_texture_transform"]}"#;
    assert_eq!(inspect(&glb(json), &ModelLimits::default()), Ok(()));
}

#[test]
fn a_broken_container_is_refused_without_a_panic() {
    let good = glb(PLAIN);
    let limits = ModelLimits::default();
    assert_eq!(inspect(&[], &limits), Err(Fault::NotGlb));
    assert_eq!(inspect(&good[..19], &limits), Err(Fault::NotGlb));
    assert_eq!(inspect(&good[..good.len() - 4], &limits), Err(Fault::Cut));
    let mut other = good.clone();
    other[0] = b'X';
    assert_eq!(inspect(&other, &limits), Err(Fault::NotGlb));
    let mut lying = good.clone();
    lying[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(inspect(&lying, &limits), Err(Fault::JsonTooLarge));
    let mut broken = good;
    broken[20] = b'#';
    assert_eq!(inspect(&broken, &limits), Err(Fault::NotJson));
}

#[test]
fn counts_are_bounded_and_a_setting_never_passes_a_floor() {
    let tight = ModelLimits {
        nodes: 1,
        ..ModelLimits::default()
    };
    let json = r#"{"asset":{"version":"2.0"},"nodes":[{},{}]}"#;
    assert_eq!(inspect(&glb(json), &tight), Err(Fault::TooMany));
    let json =
        r#"{"asset":{"version":"2.0"},"accessors":[{"count":18446744073709551615},{"count":2}]}"#;
    assert_eq!(
        inspect(&glb(json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
    let wide = ModelLimits {
        file: usize::MAX,
        json: usize::MAX,
        nodes: usize::MAX,
        vertices: u64::MAX,
        images: usize::MAX,
        read: u64::MAX,
        meshes: usize::MAX,
        primitives: usize::MAX,
        materials: usize::MAX,
        pixels: u64::MAX,
        ..ModelLimits::default()
    }
    .tightened();
    assert_eq!(
        (wide.file, wide.json, wide.nodes, wide.vertices, wide.images),
        (
            floor::FILE,
            floor::JSON,
            floor::NODES,
            floor::VERTICES,
            floor::IMAGES
        )
    );
    assert_eq!(
        (
            wide.read,
            wide.meshes,
            wide.primitives,
            wide.materials,
            wide.pixels
        ),
        (
            floor::READ,
            floor::MESHES,
            floor::PRIMITIVES,
            floor::MATERIALS,
            floor::PIXELS
        )
    );
}

#[test]
fn memory_names_are_random_and_never_repeat() {
    let names: std::collections::HashSet<_> = (0..64)
        .map(|_| Held::fresh().expect("a random source").0)
        .collect();
    assert_eq!(names.len(), 64);
    assert!(names.iter().all(|n| n.to_string_lossy().len() == 36));
}
