//! Local exactness check on real art (not run by CI: `#[ignore]`, needs the
//! private art and a launcher packing of it):
//!
//! ```text
//! XLQY_XSM_CONTENT=<content dir with assets/ and assets/xsm/> \
//!   cargo test --release -p xlqy-bevy -- --ignored map_pack_images_of_real_art
//! ```
//!
//! Samples images of both pack kinds (ground tiles, map objects; random
//! packs and images, `XLQY_XSM_SEED` or the clock as seed) and compares the
//! client's map pack decode with the client's own decode of the PNG.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::*;
use crate::package_assets::frames::DecodedSheet;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below.max(1)
    }
}

fn png_raw(bytes: &[u8]) -> Vec<u8> {
    DecodedSheet::decode(bytes).unwrap().into_raw_frame()
}

#[test]
#[ignore = "needs the private art and its map packs"]
fn map_pack_images_of_real_art_equal_the_client_decode() {
    // Arrange
    let content = PathBuf::from(std::env::var("XLQY_XSM_CONTENT").expect("XLQY_XSM_CONTENT"));
    let assets = content.join("assets");
    let target: usize = std::env::var("XLQY_XSM_IMAGES").ok().and_then(|v| v.parse().ok()).unwrap_or(3000);
    let seed = std::env::var("XLQY_XSM_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64
    });
    let mut rng = Lcg(seed);
    let list = XsmList::parse(&std::fs::read_to_string(assets.join(LIST_RELATIVE)).unwrap()).unwrap();
    let mut by_kind: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for key in &list.keys {
        let kind = key.split('/').next().unwrap().to_owned();
        by_kind.entry(kind).or_default().push(key.clone());
    }
    for keys in by_kind.values_mut() {
        keys.sort();
    }

    // Act
    let mut checked: BTreeMap<String, usize> = BTreeMap::new();
    let mut mismatches = Vec::new();
    let mut total = 0;
    while total < target {
        for (kind, keys) in &by_kind {
            let key = &keys[rng.next(keys.len())];
            let pack_path = format!("xsm/{key}.xmp");
            let bytes = std::fs::read(assets.join(&pack_path)).unwrap();
            let pack = MapPack::parse(&bytes).unwrap();
            let (name, _, _) = &pack.entries[rng.next(pack.entries.len())];
            let image = format!("{key}/{name}");
            assert_eq!(list.locate(&image).map(|(p, n)| (p, n.to_owned())), Some((pack_path.clone(), name.clone())));
            let decoded = ImageDecoder::decode(pack.image(&bytes, name).unwrap()).unwrap();
            let expected = png_raw(&std::fs::read(assets.join(&image)).unwrap());
            if decoded != expected {
                mismatches.push(image);
            }
            *checked.entry(kind.clone()).or_default() += 1;
            total += 1;
        }
    }

    // Assert
    eprintln!("seed {seed}: checked {checked:?}");
    assert!(mismatches.is_empty(), "{} of {total} differ: {:?}", mismatches.len(), &mismatches[..mismatches.len().min(10)]);
}
