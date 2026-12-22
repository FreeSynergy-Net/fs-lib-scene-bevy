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
        r#"{{{FRAME},"buffers":[{{"byteLength":{n}}}],"bufferViews":[{{"buffer":0,"byteLength":{n}}}],"images":[{{"mimeType":"{mime}","bufferView":0}}],"textures":[{{"source":0}}]}}"#,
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
        r#"{{{FRAME},"accessors":[{{"componentType":5126,"type":"VEC3","count":20000000}}],"animations":[{{"samplers":[{{"input":0,"output":0}}],"channels":[{{"sampler":0}}]}}]}}"#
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
        0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8, 0, 2, 0, 3, 3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1, 0xFF,
        0xDA, 0, 2,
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

#[test]
fn a_sampler_is_read_once_per_channel_and_a_dangling_sampler_is_refused() {
    // One sampler of 5 000 000 VEC3 (60 MB decoded each way), named by 3 channels: 360 MB.
    let json = format!(
        r#"{{{FRAME},"accessors":[{{"componentType":5126,"type":"VEC3","count":5000000}}],"animations":[{{"samplers":[{{"input":0,"output":0}}],"channels":[{{"sampler":0}},{{"sampler":0}},{{"sampler":0}}]}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
    let json = format!(
        r#"{{{FRAME},"accessors":[{{"componentType":5126,"type":"VEC3","count":3}}],"animations":[{{"samplers":[],"channels":[{{"sampler":4}}]}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
}

#[test]
fn a_picture_is_counted_for_every_texture_that_names_it() {
    // One 4000 x 4000 PNG (16 Mpx) named by 5 textures = 80 Mpx: over the default 64 Mpx.
    let textures = [r#"{"source":0}"#; 5].join(",");
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":24}}],"bufferViews":[{{"buffer":0,"byteLength":24}}],"images":[{{"mimeType":"image/png","bufferView":0}}],"textures":[{textures}]}}"#
    );
    assert_eq!(
        inspect(&with_bin(&json, &png(4000, 4000)), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
    let few = ModelLimits {
        textures: 1,
        ..ModelLimits::default()
    };
    let two = r#"{"source":0},{"source":0}"#;
    let json = format!(
        r#"{{{FRAME},"buffers":[{{"byteLength":24}}],"bufferViews":[{{"buffer":0,"byteLength":24}}],"images":[{{"mimeType":"image/png","bufferView":0}}],"textures":[{two}]}}"#
    );
    assert_eq!(
        inspect(&with_bin(&json, &png(2, 2)), &few),
        Err(Fault::TooMany)
    );
}

#[test]
fn a_jpeg_cannot_hide_its_frame_behind_a_fill_byte_or_a_second_frame() {
    // SOI, a fill byte pair FF 00, then a big SOF0: the decoder skips the fill and reads the big frame.
    let hidden = [
        0xFF, 0xD8, 0xFF, 0x00, 0xFF, 0xC0, 0, 17, 8, 0xFF, 0xFF, 0xFF, 0xFF, 3, 1, 0x11, 0, 2,
        0x11, 1, 3, 0x11, 1,
    ];
    assert_eq!(
        inspect(&one_picture("image/jpeg", &hidden), &ModelLimits::default()),
        Err(Fault::Image)
    );
    for marker in [0x01u8, 0xD0, 0xD7, 0xD8, 0xFF] {
        let bytes = [0xFF, 0xD8, 0xFF, marker, 0, 2, 0xFF, 0xC0, 0, 17];
        assert_eq!(
            inspect(&one_picture("image/jpeg", &bytes), &ModelLimits::default()),
            Err(Fault::Image),
            "{marker:#x}"
        );
    }
    let frame = [0xFF, 0xC0, 0, 8, 8, 0, 2, 0, 3, 1];
    let two_frames = [&[0xFF, 0xD8][..], &frame, &frame, &[0xFF, 0xDA, 0, 2]].concat();
    assert_eq!(
        inspect(
            &one_picture("image/jpeg", &two_frames),
            &ModelLimits::default()
        ),
        Err(Fault::Image)
    );
    let one = [&[0xFF, 0xD8][..], &frame, &[0xFF, 0xDA, 0, 2]].concat();
    assert_eq!(
        inspect(&one_picture("image/jpeg", &one), &ModelLimits::default()),
        Ok(())
    );
}

#[test]
fn what_the_decoder_keeps_is_counted_not_what_the_file_stores() {
    // 100 000 000 normalised bytes (SCALAR u8) are 100 MB stored and 400 MB as floats.
    let json = format!(
        r#"{{{FRAME},"accessors":[{{"componentType":5121,"type":"SCALAR","count":18000000,"normalized":true}}],"meshes":[{{"primitives":[{{"attributes":{{"NORMAL":0}}}},{{"attributes":{{"NORMAL":0}}}},{{"attributes":{{"NORMAL":0}}}},{{"attributes":{{"NORMAL":0}}}}]}}]}}"#
    );
    assert_eq!(
        inspect(&glb(&json), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
}

#[test]
fn a_triangle_list_without_normals_is_counted_as_rebuilt() {
    // 5 000 000 indices over a POSITION of 3 000 000: rebuilt = 5 000 000 x (12 + 12) = 120 MB per primitive; two of them pass,
    // four exceed the 256 MiB bound.
    let accessors = r#""accessors":[{"componentType":5126,"type":"VEC3","count":3000000},{"componentType":5125,"type":"SCALAR","count":5000000}]"#;
    let one = r#"{"attributes":{"POSITION":0},"indices":1}"#;
    let json = |n: usize| {
        format!(
            r#"{{{FRAME},{accessors},"meshes":[{{"primitives":[{}]}}]}}"#,
            vec![one; n].join(",")
        )
    };
    let wide = ModelLimits {
        read: 1 << 40,
        ..ModelLimits::default()
    };
    assert_eq!(inspect(&glb(&json(1)), &wide), Ok(()));
    assert_eq!(
        inspect(&glb(&json(4)), &ModelLimits::default()),
        Err(Fault::TooMany)
    );
    // With a normal the same list is not rebuilt: only the stored accessors are read.
    let with_normals = json(1).replace(r#""POSITION":0"#, r#""POSITION":0,"NORMAL":0"#);
    assert_eq!(
        inspect(&glb(&with_normals), &ModelLimits::default()),
        Ok(())
    );
}
