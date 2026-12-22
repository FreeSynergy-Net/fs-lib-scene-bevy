//! Pattern: Decorator (test) – what a model asks the decoder to READ is counted before the decoder starts (references, sparse
//! accessors, pictures by header, ranges inside the binary part).

use crate::model_check::{Fault, ModelLimits, inspect};
use crate::model_check_tests::{glb, with_bin};

const FRAME: &str = r#""asset":{"version":"2.0"}"#;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    out.extend(b"IHDR");
    out.extend(width.to_be_bytes());
    out.extend(height.to_be_bytes());
    out
}

fn one_picture(mime: &str, bytes: &[u8]) -> Vec<u8> {
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":{n}}}],"bufferViews":[{{"buffer":0,"byteLength":{n}}}],"images":[{{"mimeType":"{mime}","bufferView":0}}]}}"#,
        n = bytes.len()
    );
    with_bin(&json, bytes)
}

#[test]
fn a_small_json_cannot_ask_for_terabytes_by_asking_again() {
    // One accessor of 1 000 000 VEC4 floats is 16 MB; referenced 20 times it is 320 MB: over the default read bound of 256 MiB.
    let refs = vec![r#"{"attributes":{"POSITION":0}}"#; 20].join(",");
    let json = format!(
        r#"{{{FRAME},"accessors":[{{"componentType":5126,"type":"VEC4","count":1000000}}],"meshes":[{{"primitives":[{refs}]}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
    // The same accessor used once passes.
    let json = format!(
        r#"{{{FRAME},"accessors":[{{"componentType":5126,"type":"VEC4","count":1000000}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}]}}"#
    );
    assert_eq!(inspect(&glb(&json), &ModelLimits::default()), Ok(()));
}

#[test]
fn a_sparse_accessor_without_a_view_counts_as_what_it_becomes() {
    let json = format!(
        r#"{{{FRAME},"accessors":[{{"componentType":5126,"type":"MAT4","count":5000000,"sparse":{{"count":1}}}}],"skins":[{{"inverseBindMatrices":0}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
}

#[test]
fn animation_samplers_morph_targets_and_a_dangling_reference_count_too() {
    let json = format!(
        r#"{{{FRAME},"accessors":[{{"componentType":5126,"type":"VEC3","count":20000000}}],"animations":[{{"samplers":[{{"input":0,"output":0}}]}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
    let json = format!(r#"{{{FRAME},"skins":[{{"inverseBindMatrices":7}}]}}"#);
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
}

#[test]
fn meshes_primitives_and_materials_are_counted() {
    let tight = ModelLimits {
        materials: 1,
        ..ModelLimits::default()
    };
    let json = format!(r#"{{{FRAME},"materials":[{{}},{{}}]}}"#);
    assert_eq!(inspect(&glb(&json), &tight), Err(Fault::TooMany));
    let tight = ModelLimits {
        primitives: 1,
        ..ModelLimits::default()
    };
    let json = format!(r#"{{{FRAME},"meshes":[{{"primitives":[{{}},{{}}]}}]}}"#);
    assert_eq!(inspect(&glb(&json), &tight), Err(Fault::TooMany));
}

#[test]
fn only_png_and_jpeg_and_their_pixels_are_counted_from_the_header() {
    assert_eq!(
        inspect(
            &one_picture("image/png", &png(256, 256)),
            &ModelLimits::default()
        ),
        Ok(())
    );
    // 60 000 x 60 000 pixels in a 32-byte file.
    assert_eq!(
        inspect(
            &one_picture("image/png", &png(60_000, 60_000)),
            &ModelLimits::default()
        ),
        Err(Fault::TooMany)
    );
    for mime in ["image/ktx2", "image/webp", "image/avif", "image/vnd-ms.dds"] {
        assert_eq!(
            inspect(&one_picture(mime, &png(2, 2)), &ModelLimits::default()),
            Err(Fault::Image),
            "{mime}"
        );
    }
    // A header that says PNG but is not one.
    assert_eq!(
        inspect(&one_picture("image/png", &[1; 40]), &ModelLimits::default()),
        Err(Fault::Image)
    );
    // A JPEG frame header: SOI, SOF0 (length 17), precision, height 2, width 3.
    let jpeg = [
        0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0, 2, 0, 3, 3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1,
    ];
    assert_eq!(
        inspect(&one_picture("image/jpeg", &jpeg), &ModelLimits::default()),
        Ok(())
    );
}

#[test]
fn texture_extensions_that_unpack_without_a_bound_are_refused_even_when_only_used() {
    for name in ["KHR_texture_basisu", "EXT_texture_webp", "EXT_texture_avif"] {
        let json = format!(r#"{{{FRAME},"extensionsUsed":["{name}"]}}"#);
        assert_eq!(
            inspect(&glb(&json), &ModelLimits::default()),
            Err(Fault::Extension),
            "{name}"
        );
    }
}

#[test]
fn a_range_outside_the_binary_part_is_refused_not_sliced() {
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":8}}],"bufferViews":[{{"buffer":0,"byteOffset":4,"byteLength":8}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::Range)
    );
    let json = format!(r#"{{{FRAME},"buffers":[{{"byteLength":9}}]}}"#);
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::Range)
    );
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":8}}],"bufferViews":[{{"buffer":0,"byteOffset":18446744073709551615,"byteLength":8}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::Range)
    );
}
