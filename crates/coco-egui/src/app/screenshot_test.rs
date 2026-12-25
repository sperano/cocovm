use super::*;

/// One opaque RGBA pixel whose red channel is `value`.
fn pixel(value: u8) -> [u8; BYTES_PER_PIXEL] {
    [value, 0, 0, u8::MAX]
}

/// A `width`×`height` RGBA frame whose every pixel in row `y` has red `y`.
fn striped_frame(width: u32, height: u32) -> Vec<u8> {
    (0..height)
        .flat_map(|y| (0..width).flat_map(move |_| pixel(y as u8)))
        .collect()
}

const RAW: ScreenshotOptions = ScreenshotOptions {
    aspect_correct: false,
    max_size: None,
};

#[test]
fn aspect_size_doubles_the_canvas_height() {
    assert_eq!(aspect_size(640, 240), (640, 480));
}

#[test]
fn aspect_size_widens_a_frame_narrower_than_four_by_three() {
    assert_eq!(aspect_size(300, 300), (400, 300));
}

#[test]
fn aspect_size_keeps_a_four_by_three_frame() {
    assert_eq!(aspect_size(640, 480), (640, 480));
}

#[test]
fn bounded_size_shrinks_the_longer_side_to_the_limit() {
    assert_eq!(bounded_size(640, 480, 320), (320, 240));
    assert_eq!(bounded_size(240, 640, 320), (120, 320));
}

#[test]
fn bounded_size_never_enlarges() {
    assert_eq!(bounded_size(640, 480, 1000), (640, 480));
    assert_eq!(bounded_size(640, 480, 640), (640, 480));
}

#[test]
fn bounded_size_keeps_one_pixel_on_the_shorter_side() {
    assert_eq!(bounded_size(640, 1, 10), (10, 1));
}

#[test]
fn raw_options_return_the_framebuffer_unchanged() {
    let frame = striped_frame(8, 3);
    let image = scale_frame(&frame, 8, 3, RAW).unwrap();
    assert_eq!(image.dimensions(), (8, 3));
    assert_eq!(image.into_raw(), frame);
}

#[test]
fn aspect_correction_repeats_each_row() {
    let frame = striped_frame(8, 3);
    let options = ScreenshotOptions {
        aspect_correct: true,
        max_size: None,
    };
    let image = scale_frame(&frame, 8, 3, options).unwrap();
    assert_eq!(image.dimensions(), (8, 6));
    let rows: Vec<u8> = (0..6).map(|y| image.get_pixel(0, y)[0]).collect();
    assert_eq!(rows, vec![0, 0, 1, 1, 2, 2]);
}

#[test]
fn max_size_applies_after_aspect_correction() {
    let frame = striped_frame(640, 240);
    let options = ScreenshotOptions {
        aspect_correct: true,
        max_size: Some(320),
    };
    let image = scale_frame(&frame, 640, 240, options).unwrap();
    assert_eq!(image.dimensions(), (320, 240));
}

#[test]
fn max_size_without_aspect_correction_keeps_the_raw_shape() {
    let frame = striped_frame(640, 240);
    let options = ScreenshotOptions {
        aspect_correct: false,
        max_size: Some(320),
    };
    let image = scale_frame(&frame, 640, 240, options).unwrap();
    assert_eq!(image.dimensions(), (320, 120));
}

#[test]
fn a_framebuffer_shorter_than_its_dimensions_is_an_error() {
    let frame = striped_frame(8, 2);
    let err = scale_frame(&frame, 8, 3, RAW).unwrap_err();
    assert_eq!(err, "framebuffer holds fewer than 8×3 pixels");
}
