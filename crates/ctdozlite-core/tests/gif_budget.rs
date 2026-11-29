use ctdozlite_core::{gif_animation_info, MAX_GIF_FRAMES, MAX_GIF_RENDER_PIXELS};

// Synthetic stream grammar fixture; Android still validates the compressed image codes.
fn stream(width: u16, height: u16, count: usize) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend(width.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    for _ in 0..count {
        bytes.extend([0x2c, 0, 0, 0, 0]);
        bytes.extend(width.to_le_bytes());
        bytes.extend(height.to_le_bytes());
        bytes.extend([0, 2, 2, 0x44, 1, 0]);
    }
    bytes.push(0x3b);
    bytes
}

#[test]
fn rejects_small_compressed_streams_with_excessive_animation_work() {
    assert!(gif_animation_info(&stream(1, 1, MAX_GIF_FRAMES as usize)).is_some());
    let bomb = stream(1, 1, MAX_GIF_FRAMES as usize + 1);
    assert!(
        ctdozlite_core::gif_dimensions(&bomb).is_some(),
        "Old header-only gate accepted this fixture"
    );
    assert!(gif_animation_info(&bomb).is_none());
    let at_budget = (MAX_GIF_RENDER_PIXELS / 4_000_000) as usize;
    assert!(gif_animation_info(&stream(2000, 2000, at_budget)).is_some());
    assert!(gif_animation_info(&stream(2000, 2000, at_budget + 1)).is_none());
}

#[test]
fn frame_offsets_match_canvas_bounds_across_1024_boundary_cases() {
    for left in 0u16..32 {
        for top in 0u16..32 {
            let mut bytes = stream(16, 16, 1);
            bytes[20..22].copy_from_slice(&left.to_le_bytes());
            bytes[22..24].copy_from_slice(&top.to_le_bytes());
            bytes[24..26].copy_from_slice(&1u16.to_le_bytes());
            bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
            assert_eq!(
                gif_animation_info(&bytes).is_some(),
                left < 16 && top < 16,
                "rectangle at {left},{top}"
            );
        }
    }
}

#[test]
fn accepts_real_synthetic_animation_and_rejects_every_truncated_prefix() {
    let bytes = include_bytes!("../../../docs/verification/sample-animated-48x48.gif");
    let info = gif_animation_info(bytes).unwrap();
    assert_eq!(
        (info.dimensions.width, info.dimensions.height, info.frames),
        (48, 48, 2)
    );
    for end in 0..bytes.len() {
        assert!(
            gif_animation_info(&bytes[..end]).is_none(),
            "truncation at {end}"
        );
    }
}

#[test]
fn rejects_invalid_rectangle_palette_reserved_bits_and_lzw_header() {
    for (offset, value) in [(24, 0), (22, 1), (28, 0x18), (29, 1), (29, 9), (30, 0)] {
        let mut bytes = stream(1, 1, 1);
        bytes[offset] = value;
        assert!(
            gif_animation_info(&bytes).is_none(),
            "field {offset}={value}"
        );
    }
    let mut no_palette = stream(1, 1, 1);
    no_palette[10] = 0;
    no_palette.drain(13..19);
    assert!(gif_animation_info(&no_palette).is_none());
    let mut local = no_palette;
    local[22] = 0x80;
    local.splice(23..23, [0, 0, 0, 255, 255, 255]);
    assert!(gif_animation_info(&local).is_some());
}

#[test]
fn accepts_comments_application_and_controls_but_rejects_broken_lengths() {
    let base = stream(1, 1, 1);
    for extension in [
        vec![0x21, 0xfe, 3, 1, 2, 3, 0],
        [
            vec![0x21, 0xff, 11],
            b"NETSCAPE2.0".to_vec(),
            vec![3, 1, 0, 0, 0],
        ]
        .concat(),
        vec![0x21, 0xf9, 4, 1, 0, 0, 0, 0],
    ] {
        let mut bytes = base.clone();
        bytes.splice(19..19, extension.clone());
        assert!(gif_animation_info(&bytes).is_some());
        let mut invalid = bytes;
        invalid[21] = 255;
        assert!(gif_animation_info(&invalid).is_none());
    }
}

#[test]
fn rejects_unknown_plaintext_duplicate_or_dangling_graphic_controls() {
    for extension in [
        vec![0x21, 0x01, 0],
        vec![0x21, 0x7f, 0],
        vec![0x21, 0xf9, 4, 0xe0, 0, 0, 0, 0],
        vec![0x21, 0xf9, 4, 0x10, 0, 0, 0, 0],
        vec![0x21, 0xf9, 4, 0, 0, 0, 0, 1],
        [0x21, 0xf9, 4, 0, 0, 0, 0, 0].repeat(2),
    ] {
        let mut bytes = stream(1, 1, 1);
        bytes.splice(19..19, extension);
        assert!(gif_animation_info(&bytes).is_none());
    }
    let mut bytes = stream(1, 1, 1);
    let end = bytes.len() - 1;
    bytes.splice(end..end, [0x21, 0xf9, 4, 0, 0, 0, 0, 0]);
    assert!(gif_animation_info(&bytes).is_none());
}

#[test]
fn charges_full_canvas_even_for_tiny_frame_rectangles() {
    let mut bytes = stream(2000, 2000, 1);
    let tiny_frame = stream(1, 1, 1)[19..34].to_vec();
    bytes.truncate(bytes.len() - 1);
    for _ in 0..16 {
        bytes.extend(&tiny_frame);
    }
    bytes.push(0x3b);
    assert!(gif_animation_info(&bytes).is_none());
}

#[test]
fn refuses_trailing_data_empty_streams_and_excessive_extension_work() {
    let mut bytes = stream(1, 1, 1);
    bytes.push(0);
    assert!(gif_animation_info(&bytes).is_none());
    assert!(gif_animation_info(&stream(1, 1, 0)).is_none());
    let mut blocks = stream(1, 1, 1);
    blocks.splice(19..19, [0x21, 0xfe, 0].repeat(4096));
    assert!(gif_animation_info(&blocks).is_none());
    let mut sub_blocks = stream(1, 1, 1);
    let mut extension = vec![0x21, 0xfe];
    extension.extend([1, 0].repeat(65_536));
    extension.push(0);
    sub_blocks.splice(19..19, extension);
    assert!(gif_animation_info(&sub_blocks).is_none());
    assert!(gif_animation_info(&vec![0; 8 * 1024 * 1024 + 1]).is_none());
}
