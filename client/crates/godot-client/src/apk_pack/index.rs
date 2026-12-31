//! Where the files lie in the APK and in a pack.

use std::{collections::HashMap, fs::File};

#[derive(Clone, Copy, Debug)]
pub(super) struct ZipSlice {
    pub(super) data_offset: u64,
    pub(super) size: u64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct XlpkEntry {
    pub(super) shard_id: u16,
    pub(super) offset: u64,
    pub(super) length: u32,
    pub(super) mime_code: u8,
}

#[cfg(unix)]
pub(super) fn read_exact_at(
    file: &File,
    mut buf: &mut [u8],
    mut offset: u64,
) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    while !buf.is_empty() {
        let n = file.read_at(buf, offset)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "short pread",
            ));
        }
        buf = &mut buf[n..];
        offset += n as u64;
    }
    Ok(())
}

#[cfg(not(unix))]
pub(super) fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom};
    let mut clone = file.try_clone()?;
    clone.seek(SeekFrom::Start(offset))?;
    clone.read_exact(buf)
}

fn u16_le(b: &[u8], at: usize) -> Option<u16> {
    let s = b.get(at..at + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_le(b: &[u8], at: usize) -> Option<u64> {
    let s = b.get(at..at + 8)?;
    Some(u64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

/// Parse uncompressed (`STORE`, method 0) `assets/...` entries from an APK
/// (supporting both standard ZIP and ZIP64 for >4 GiB / >65535-entry APKs).
pub(super) fn index_apk_stored_assets(apk_file: &File) -> Option<HashMap<String, ZipSlice>> {
    let file_len = apk_file.metadata().ok()?.len();
    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    let mut tail = vec![0u8; tail_len];
    read_exact_at(apk_file, &mut tail, tail_start).ok()?;

    // Scan backwards for End of Central Directory signature 0x06054b50.
    let mut eocd_pos = None;
    for i in (0..=tail.len().saturating_sub(22)).rev() {
        if u32_le(&tail, i) == Some(0x0605_4b50) {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = eocd_pos?;
    let mut cd_size = u32_le(&tail, eocd + 12)? as u64;
    let mut cd_offset = u32_le(&tail, eocd + 16)? as u64;

    // Check ZIP64 EOCD Locator (20 bytes immediately preceding EOCD: 0x07064b50).
    if eocd >= 20 && u32_le(&tail, eocd - 20) == Some(0x0706_4b50) {
        if let Some(z64_eocd_offset) = u64_le(&tail, eocd - 12) {
            let mut z64 = [0u8; 56];
            if read_exact_at(apk_file, &mut z64, z64_eocd_offset).is_ok()
                && u32_le(&z64, 0) == Some(0x0606_4b50)
            {
                if let (Some(sz), Some(off)) = (u64_le(&z64, 40), u64_le(&z64, 48)) {
                    cd_size = sz;
                    cd_offset = off;
                }
            }
        }
    }

    if cd_size > 64 * 1024 * 1024 || cd_offset + cd_size > file_len {
        return None;
    }
    let mut cd = vec![0u8; cd_size as usize];
    read_exact_at(apk_file, &mut cd, cd_offset).ok()?;

    let mut out = HashMap::new();
    let mut cur = 0usize;
    while cur + 46 <= cd.len() {
        if u32_le(&cd, cur) != Some(0x0201_4b50) {
            break;
        }
        let method = u16_le(&cd, cur + 10)?;
        let mut comp_size = u32_le(&cd, cur + 20)? as u64;
        let mut uncomp_size = u32_le(&cd, cur + 24)? as u64;
        let name_len = u16_le(&cd, cur + 28)? as usize;
        let extra_len = u16_le(&cd, cur + 30)? as usize;
        let comment_len = u16_le(&cd, cur + 32)? as usize;
        let mut lfh_offset = u32_le(&cd, cur + 42)? as u64;

        let name_end = cur + 46 + name_len;
        let extra_end = name_end + extra_len;
        let next = extra_end + comment_len;
        if next > cd.len() {
            break;
        }

        if let Ok(name) = std::str::from_utf8(&cd[cur + 46..name_end]) {
            if method == 0 && name.starts_with("assets/") {
                // Parse ZIP64 extra field (header ID 0x0001) if any 32-bit field overflowed.
                if uncomp_size == 0xFFFF_FFFF
                    || comp_size == 0xFFFF_FFFF
                    || lfh_offset == 0xFFFF_FFFF
                {
                    let extra = &cd[name_end..extra_end];
                    let mut ep = 0usize;
                    while ep + 4 <= extra.len() {
                        let id = u16_le(extra, ep).unwrap_or(0);
                        let sz = u16_le(extra, ep + 2).unwrap_or(0) as usize;
                        if ep + 4 + sz > extra.len() {
                            break;
                        }
                        if id == 0x0001 {
                            let mut zp = ep + 4;
                            if uncomp_size == 0xFFFF_FFFF && zp + 8 <= ep + 4 + sz {
                                uncomp_size = u64_le(extra, zp).unwrap_or(uncomp_size);
                                zp += 8;
                            }
                            if comp_size == 0xFFFF_FFFF && zp + 8 <= ep + 4 + sz {
                                zp += 8;
                            }
                            if lfh_offset == 0xFFFF_FFFF && zp + 8 <= ep + 4 + sz {
                                lfh_offset = u64_le(extra, zp).unwrap_or(lfh_offset);
                            }
                            break;
                        }
                        ep += 4 + sz;
                    }
                }

                // Read 30-byte Local File Header to get exact variable extra length.
                let mut lfh = [0u8; 30];
                if read_exact_at(apk_file, &mut lfh, lfh_offset).is_ok()
                    && u32_le(&lfh, 0) == Some(0x0403_4b50)
                {
                    let lfh_name = u16_le(&lfh, 26).unwrap_or(0) as u64;
                    let lfh_extra = u16_le(&lfh, 28).unwrap_or(0) as u64;
                    let data_offset = lfh_offset + 30 + lfh_name + lfh_extra;
                    out.insert(
                        name.to_owned(),
                        ZipSlice {
                            data_offset,
                            size: uncomp_size,
                        },
                    );
                }
            }
        }
        cur = next;
    }
    Some(out)
}

pub(super) fn parse_xlpk_index(raw: &[u8]) -> Option<(usize, HashMap<String, XlpkEntry>)> {
    if raw.len() < 16 || &raw[0..4] != b"XLPK" {
        return None;
    }
    let version = u32_le(raw, 4)?;
    if version != 1 {
        return None;
    }
    let shard_count = u32_le(raw, 8)? as usize;
    let count = u32_le(raw, 12)? as usize;
    let mut map = HashMap::with_capacity(count);
    let mut pos = 16usize;
    for _ in 0..count {
        let path_len = u16_le(raw, pos)? as usize;
        pos += 2;
        let path_bytes = raw.get(pos..pos + path_len)?;
        let path = std::str::from_utf8(path_bytes).ok()?.to_owned();
        pos += path_len;
        let shard_id = u16_le(raw, pos)?;
        pos += 2;
        let offset = u64_le(raw, pos)?;
        pos += 8;
        let length = u32_le(raw, pos)?;
        pos += 4;
        let mime_code = *raw.get(pos)?;
        pos += 1;
        map.insert(
            path,
            XlpkEntry {
                shard_id,
                offset,
                length,
                mime_code,
            },
        );
    }
    Some((shard_count, map))
}
