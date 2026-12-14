use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut image = image::RgbaImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        *pixel = image::Rgba([x as u8, y as u8, 7, 255]);
    }
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

#[test]
fn stepped_decode_matches_one_shot_decode() {
    // Arrange
    let source = png(5, 6);
    let mut decoder = SheetDecoder::new(&source).unwrap();

    // Act
    let mut steps = 0;
    while !decoder.step(5).unwrap() {
        steps += 1;
    }
    let stepped = decoder.finish().unwrap();

    // Assert
    assert_eq!(steps, 5, "one 5-pixel row per step");
    assert_eq!(stepped, DecodedSheet::decode(&source).unwrap());
}

#[test]
fn crop_copies_the_requested_rectangle() {
    // Arrange
    let sheet = DecodedSheet::decode(&png(4, 4)).unwrap();

    // Act
    let crop = sheet.crop(1, 2, 2, 1).unwrap();

    // Assert
    assert_eq!(crop.as_raw(), &vec![1, 2, 7, 255, 2, 2, 7, 255]);
}

#[test]
fn crop_outside_the_sheet_is_refused() {
    // Arrange
    let sheet = DecodedSheet::decode(&png(4, 4)).unwrap();

    // Act
    let crop = sheet.crop(3, 0, 2, 1);

    // Assert
    assert!(crop.is_none());
}

#[test]
fn declared_size_reads_only_the_header() {
    // Arrange
    let source = png(3, 2);

    // Act
    let bytes = declared_rgba_bytes(&source);

    // Assert
    assert_eq!(bytes, Some(24));
}

#[test]
fn unfinished_decode_does_not_produce_a_sheet() {
    // Arrange
    let source = png(2, 3);
    let mut decoder = SheetDecoder::new(&source).unwrap();
    decoder.step(1).unwrap();

    // Act
    let sheet = decoder.finish();

    // Assert
    assert!(sheet.is_err());
}

#[test]
fn whole_sheet_becomes_a_raw_frame_of_its_size() {
    // Arrange
    let sheet = DecodedSheet::decode(&png(3, 2)).unwrap();

    // Act
    let frame = sheet.into_raw_frame();

    // Assert
    let (width, height, pixels) = super::super::raw::decode(&frame).unwrap();
    assert_eq!((width, height), (3, 2));
    assert_eq!(&pixels[..4], &[0, 0, 7, 255]);
}
