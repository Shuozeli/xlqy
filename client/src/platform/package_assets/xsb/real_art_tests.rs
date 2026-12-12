//! Local exactness check on real art (not run by CI: `#[ignore]`, needs the
//! private art and a launcher packing of it):
//!
//! ```text
//! XLQY_XSB_CONTENT=<content dir with assets/ and assets/xsb/> \
//!   cargo test --release -p xlqy-bevy -- --ignored xsb_members_of_real_art
//! ```
//!
//! Every listed member must be its loose file byte for byte, and every PNG
//! member must decode to the loose file's pixels.

use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::package_assets::frames::DecodedSheet;

#[test]
#[ignore = "needs the private art and its XSB packing"]
fn xsb_members_of_real_art_equal_the_loose_files() {
    // Arrange
    let content = PathBuf::from(std::env::var("XLQY_XSB_CONTENT").expect("XLQY_XSB_CONTENT"));
    let assets = content.join("assets");
    let text = std::fs::read_to_string(assets.join(LIST_RELATIVE)).unwrap();
    let list = XsbList::parse(&text).unwrap();
    let mut packs: HashMap<String, XsbPack> = HashMap::new();

    // Act
    let mut checked = 0usize;
    let mut decoded = 0usize;
    for (relative, pack) in &list.members {
        let pack = packs.entry(pack.to_string()).or_insert_with(|| {
            XsbPack::parse(Arc::new(std::fs::read(assets.join(&**pack)).unwrap())).unwrap()
        });
        let member = pack
            .member(relative)
            .unwrap_or_else(|| panic!("{relative} missing from its pack"));
        let loose = std::fs::read(assets.join(relative)).unwrap();

        // Assert
        assert_eq!(member, loose.as_slice(), "{relative}: bytes");
        if relative.ends_with(".png") {
            let a = DecodedSheet::decode(member).map(DecodedSheet::into_rgba);
            let b = DecodedSheet::decode(&loose).map(DecodedSheet::into_rgba);
            assert_eq!(a, b, "{relative}: pixels");
            decoded += 1;
        }
        checked += 1;
    }
    eprintln!(
        "xsb: {checked} members of {} packs equal their loose files ({decoded} decoded)",
        list.packs()
    );
    assert!(checked > 0);
}
