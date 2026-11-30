//! Which content index file a page reads.
//!
//! A Cloudflare Pages deploy (`tools/web_assets/web_deploy_tree.py finish`)
//! copies the index to a content-named `content-index-<blake2b-64 hex>.bin`
//! and names it in the page (`<meta name="xlqy-content-index">`). The page is
//! the only file served `no-cache`; the CDN zone rewrites the
//! `Cache-Control` of the fixed `content-index.bin` to a 4 h `max-age`, so
//! reading the named copy is what keeps a new deploy's index in step with
//! its page. Without the meta (local file server, Electron shell) the fixed
//! name is read. A meta of any other shape fails closed: no index at all,
//! never the possibly stale fixed file.

/// The page meta naming the deploy's content-named index.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub const INDEX_META: &str = "xlqy-content-index";
/// The fixed index name every origin also serves.
pub const INDEX_FILE: &str = "content-index.bin";

const NAMED_PREFIX: &str = "content-index-";
const NAMED_SUFFIX: &str = ".bin";
const NAMED_HEX: usize = 16;

/// The file (under `assets/`) to read the index from, given the page meta;
/// `Err` carries the rejected meta value.
pub fn index_file(meta: Option<&str>) -> Result<&str, String> {
    let Some(value) = meta.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(INDEX_FILE);
    };
    let hex = value
        .strip_prefix(NAMED_PREFIX)
        .and_then(|rest| rest.strip_suffix(NAMED_SUFFIX));
    match hex {
        Some(hex)
            if hex.len() == NAMED_HEX
                && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) =>
        {
            Ok(value)
        }
        _ => Err(value.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_without_the_meta_reads_the_fixed_index() {
        // Arrange
        let metas = [None, Some(""), Some("  ")];

        // Act
        let files: Vec<_> = metas.iter().map(|meta| index_file(*meta)).collect();

        // Assert
        assert!(files.iter().all(|file| *file == Ok(INDEX_FILE)));
    }

    #[test]
    fn a_deployed_page_reads_its_content_named_index() {
        // Arrange
        let meta = Some("content-index-0123456789abcdef.bin");

        // Act
        let file = index_file(meta);

        // Assert
        assert_eq!(file, Ok("content-index-0123456789abcdef.bin"));
    }

    #[test]
    fn a_malformed_meta_fails_closed() {
        // Arrange
        let bad = [
            "content-index.bin",
            "content-index-0123456789ABCDEF.bin",
            "content-index-0123456789abcde.bin",
            "content-index-0123456789abcdef.bin?v=1",
            "../content-index-0123456789abcdef.bin",
            "index/content-index-0123456789abcdef.bin",
            "https://elsewhere.test/content-index-0123456789abcdef.bin",
        ];

        // Act
        let files: Vec<_> = bad.iter().map(|meta| index_file(Some(meta))).collect();

        // Assert
        for (meta, file) in bad.iter().zip(files) {
            assert_eq!(file, Err((*meta).to_owned()), "{meta}");
        }
    }
}
