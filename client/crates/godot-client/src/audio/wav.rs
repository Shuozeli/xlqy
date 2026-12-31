//! Reading a WAV file.

/// Decoded RIFF PCM WAV payload normalized to 16-bit signed little-endian PCM.
#[derive(Debug, PartialEq, Eq)]
pub struct DecodedWavPcm16 {
    pub sample_rate: u32,
    pub stereo: bool,
    pub pcm16_le: Vec<u8>,
}

/// Parse a RIFF WAVE buffer (8-bit unsigned or 16-bit signed linear PCM, with
/// arbitrary `LIST`/`fact`/`JUNK` metadata chunks) into clean 16-bit signed LE PCM.
pub fn decode_wav_to_pcm16(bytes: &[u8]) -> Result<DecodedWavPcm16, &'static str> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("invalid RIFF WAVE header");
    }
    let mut pos = 12usize;
    let mut fmt_info: Option<(u16, u16, u32, u16)> = None;
    let mut raw_data: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(chunk_len).min(bytes.len());

        if chunk_id == b"fmt " && data_end.saturating_sub(data_start) >= 16 {
            let fmt_slice = &bytes[data_start..data_end];
            let audio_fmt = u16::from_le_bytes([fmt_slice[0], fmt_slice[1]]);
            let channels = u16::from_le_bytes([fmt_slice[2], fmt_slice[3]]);
            let sample_rate =
                u32::from_le_bytes([fmt_slice[4], fmt_slice[5], fmt_slice[6], fmt_slice[7]]);
            let bits_per_sample = u16::from_le_bytes([fmt_slice[14], fmt_slice[15]]);
            fmt_info = Some((audio_fmt, channels, sample_rate, bits_per_sample));
        } else if chunk_id == b"data" {
            raw_data = Some(&bytes[data_start..data_end]);
            if fmt_info.is_some() {
                break;
            }
        }

        let padded = chunk_len.saturating_add(chunk_len & 1);
        pos = match data_start.checked_add(padded) {
            Some(next) if next > pos => next,
            _ => break,
        };
    }

    let (audio_fmt, channels, sample_rate, bits_per_sample) =
        fmt_info.ok_or("missing fmt chunk")?;
    if audio_fmt != 1 || channels == 0 || sample_rate == 0 {
        return Err("unsupported WAV format (expected PCM)");
    }
    let data = raw_data.ok_or("missing data chunk")?;

    let pcm16_le = match bits_per_sample {
        8 => {
            // Convert unsigned 8-bit [0..255] (center 128) -> signed 16-bit LE [-32768..32512]
            let mut out = Vec::with_capacity(data.len() * 2);
            for &u in data {
                let s16 = ((i16::from(u) - 128) * 256).to_le_bytes();
                out.extend_from_slice(&s16);
            }
            out
        }
        16 => {
            let even_len = data.len() & !1;
            data[..even_len].to_vec()
        }
        _ => return Err("unsupported WAV bit depth"),
    };

    Ok(DecodedWavPcm16 {
        sample_rate,
        stereo: channels >= 2,
        pcm16_le,
    })
}
