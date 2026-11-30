//! FastCDC content-defined chunking (FastCDC 2020, `fastcdc` crate) for files
//! larger than `PackParams::chunk_threshold`. Boundaries depend only on
//! content, so an insertion only changes the chunks around it.

use crate::model::PackParams;

/// `(offset, length)` of each chunk; covers `data` exactly.
pub fn chunk_ranges(data: &[u8], params: &PackParams) -> Vec<(u64, u64)> {
    if data.is_empty() {
        return Vec::new();
    }
    fastcdc::v2020::FastCDC::new(data, params.cdc_min, params.cdc_avg, params.cdc_max)
        .map(|chunk| (chunk.offset as u64, chunk.length as u64))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256;
    use std::collections::HashSet;

    /// Deterministic pseudo-random bytes (xorshift64*), no RNG dependency.
    fn noise(len: usize, mut state: u64) -> Vec<u8> {
        (0..len)
            .map(|_| {
                state ^= state >> 12;
                state ^= state << 25;
                state ^= state >> 27;
                (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 56) as u8
            })
            .collect()
    }

    fn chunk_hashes(data: &[u8]) -> Vec<[u8; 32]> {
        chunk_ranges(data, &PackParams::default())
            .into_iter()
            .map(|(o, l)| sha256(&data[o as usize..(o + l) as usize]))
            .collect()
    }

    #[test]
    fn chunks_cover_input_within_bounds() {
        // Arrange
        let data = noise(40 * 1024 * 1024, 7);
        let params = PackParams::default();

        // Act
        let ranges = chunk_ranges(&data, &params);

        // Assert
        let mut next = 0;
        for (index, (offset, length)) in ranges.iter().enumerate() {
            assert_eq!(*offset, next);
            assert!(*length <= u64::from(params.cdc_max));
            if index + 1 < ranges.len() {
                assert!(*length >= u64::from(params.cdc_min));
            }
            next += length;
        }
        assert_eq!(next, data.len() as u64);
    }

    #[test]
    fn chunk_boundaries_are_stable_on_insert() {
        // Arrange
        let original = noise(40 * 1024 * 1024, 11);
        let mut edited = original.clone();
        let insert_at = 20 * 1024 * 1024;
        edited.splice(insert_at..insert_at, noise(1000, 99));

        // Act
        let before: HashSet<_> = chunk_hashes(&original).into_iter().collect();
        let after = chunk_hashes(&edited);

        // Assert: all but at most two chunks (around the edit) are reused.
        let changed = after.iter().filter(|h| !before.contains(*h)).count();
        assert!(
            after.len() >= 10,
            "expected many chunks, got {}",
            after.len()
        );
        assert!(changed <= 2, "{changed} of {} chunks changed", after.len());
    }

    #[test]
    fn chunking_is_deterministic() {
        // Arrange
        let data = noise(20 * 1024 * 1024, 3);

        // Act
        let first = chunk_ranges(&data, &PackParams::default());
        let second = chunk_ranges(&data, &PackParams::default());

        // Assert
        assert_eq!(first, second);
    }
}
