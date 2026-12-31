//! What a whole pack looks like, for packs that came without checksums: its
//! table is complete and its data ends where the table says. That finds a
//! pack that was cut short, not one with a changed byte.

use crate::{xsb, xsf};

/// Which kind of packs a folder holds (formats in the modules named).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// `.xsp` ([`xsf`]).
    Sprites,
    /// `.xmp` ([`xsf::maps`]).
    Maps,
    /// `.xsb` ([`xsb`]).
    Small,
}

impl Kind {
    /// The packs an `index.txt` names; `None` for another format.
    pub(super) fn packs(self, index: &str) -> Option<Vec<String>> {
        let (header, pack): (_, fn(&str) -> Option<String>) = match self {
            Self::Sprites => (xsf::INDEX_HEADER, |line| Some(format!("{}.xsp", line.strip_suffix(".png")?))),
            Self::Maps => (xsf::MAPS_INDEX_HEADER, |line| Some(format!("{line}.xmp"))),
            Self::Small => (xsb::INDEX_HEADER, |line| line.strip_prefix("pack ").map(str::to_owned)),
        };
        let mut lines = index.lines();
        (lines.next()? == header).then(|| lines.filter_map(pack).collect())
    }

    pub(super) fn whole(self, bytes: &[u8]) -> bool {
        match self {
            Self::Sprites => sprites_end(bytes) == Some(bytes.len()),
            Self::Maps => maps_end(bytes) == Some(bytes.len()),
            Self::Small => xsb::decode_pack(bytes).is_ok(),
        }
    }
}

/// Little-endian numbers one after the other.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self, length: usize) -> Option<&[u8]> {
        let start = self.at;
        self.at = start.checked_add(length)?;
        self.bytes.get(start..self.at)
    }

    fn u16(&mut self) -> Option<usize> {
        self.skip(2).map(|two| u16::from_le_bytes([two[0], two[1]]).into())
    }

    fn u32(&mut self) -> Option<usize> {
        self.skip(4).map(|four| u32::from_le_bytes([four[0], four[1], four[2], four[3]]) as usize)
    }
}

/// Where the last frame of an `XSP1` pack ends.
fn sprites_end(bytes: &[u8]) -> Option<usize> {
    let mut pack = Reader { bytes, at: 0 };
    (pack.skip(4)? == xsf::PACK_MAGIC).then_some(())?;
    pack.skip(4)?; // cell size
    let cells = pack.u16()? * pack.u16()?;
    pack.skip(1)?; // kind
    let palette = pack.u16()? * 4;
    pack.skip(palette)?;
    for _ in 0..pack.u16()? {
        let length = pack.u16()?;
        pack.skip(length)?;
    }
    let mut end = 0;
    for _ in 0..cells {
        let (owner, offset, length) = (pack.u16()?, pack.u32()?, pack.u32()?);
        if owner == 0 {
            end = end.max(offset + length);
        }
    }
    Some(pack.at + end)
}

/// Where the last picture of an `XMP1` pack ends.
fn maps_end(bytes: &[u8]) -> Option<usize> {
    let mut pack = Reader { bytes, at: 0 };
    (pack.skip(4)? == xsf::maps::MAP_PACK_MAGIC).then_some(())?;
    let mut end = 0;
    for _ in 0..pack.u32()? {
        let length = pack.u16()?;
        pack.skip(length)?;
        end = end.max(pack.u32()? + pack.u32()?);
    }
    Some(pack.at + end)
}
