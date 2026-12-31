use super::*;

#[test]
fn window_pictures_have_an_enlarged_copy_and_the_map_does_not() {
    // Arrange
    let paths = [
        "items/258b6e034e0494e9.png",
        "skills/002e9934bdb7213f_icon.png",
        "ui/session/character-background.jpg",
        "ui/character-creation/heroes/buddhist-male_f000.png",
        "skills/01019d3fcb4d7f36_f000.png",
        "img/物件/亭子/001_f000.png",
        "ui/items/vending-sign_f000.png",
        "ui/phone-keys/bag.webp",
    ];

    // Act
    let copies = paths.map(enlarged);

    // Assert
    assert_eq!(
        copies.each_ref().map(Option::as_deref),
        [
            Some("hd/items/258b6e034e0494e9.webp"),
            Some("hd/skills/002e9934bdb7213f_icon.webp"),
            Some("hd/ui/session/character-background.webp"),
            Some("hd/ui/character-creation/heroes/buddhist-male_f000.webp"),
            None,
            None,
            None,
            None,
        ]
    );
}

#[test]
fn a_cut_out_picture_keeps_its_colour_in_every_size() {
    // Arrange: a red left half, and a right half that is transparent black.
    let picture = RgbaImage::from_fn(6, 4, |x, _| {
        if x < 3 {
            Rgba([200, 0, 0, 255])
        } else {
            Rgba([0, 0, 0, 0])
        }
    });

    // Act
    let bytes = with_smaller_sizes(picture);

    // Assert: 6×4, 3×2, 1×1.
    assert_eq!(bytes.len(), (24 + 6 + 1) * 4);
    assert!(bytes.chunks_exact(4).all(|pixel| pixel[..3] == [200, 0, 0]));
}
