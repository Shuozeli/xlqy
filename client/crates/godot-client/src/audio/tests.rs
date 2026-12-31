use super::*;

fn build_test_wav(
    channels: u16,
    sample_rate: u32,
    bits: u16,
    extra_junk: bool,
    payload: &[u8],
) -> Vec<u8> {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&0u32.to_le_bytes()); // patched below
    buf.extend_from_slice(b"WAVE");
    if extra_junk {
        buf.extend_from_slice(b"JUNK");
        buf.extend_from_slice(&3u32.to_le_bytes());
        buf.extend_from_slice(&[1, 2, 3, 0]); // odd chunk + 1 pad byte
    }
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&channels.to_le_bytes());
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    let byte_rate = sample_rate * u32::from(channels) * u32::from(bits / 8);
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    let block_align = channels * (bits / 8);
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&bits.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    buf.extend_from_slice(payload);
    let riff_len = (buf.len() - 8) as u32;
    buf[4..8].copy_from_slice(&riff_len.to_le_bytes());
    buf
}

#[test]
fn decodes_8bit_unsigned_and_16bit_signed_wav_with_extra_chunks() {
    let wav8 = build_test_wav(1, 11_025, 8, true, &[128, 255, 0]);
    let dec8 = decode_wav_to_pcm16(&wav8).expect("valid 8-bit wav");
    assert_eq!(dec8.sample_rate, 11_025);
    assert!(!dec8.stereo);
    assert_eq!(dec8.pcm16_le.len(), 6);
    assert_eq!(i16::from_le_bytes([dec8.pcm16_le[0], dec8.pcm16_le[1]]), 0);
    assert_eq!(
        i16::from_le_bytes([dec8.pcm16_le[2], dec8.pcm16_le[3]]),
        32_512
    );
    assert_eq!(
        i16::from_le_bytes([dec8.pcm16_le[4], dec8.pcm16_le[5]]),
        -32_768
    );

    let wav16 = build_test_wav(2, 22_050, 16, false, &[0x34, 0x12, 0x78, 0x56]);
    let dec16 = decode_wav_to_pcm16(&wav16).expect("valid 16-bit stereo wav");
    assert_eq!(dec16.sample_rate, 22_050);
    assert!(dec16.stereo);
    assert_eq!(dec16.pcm16_le, vec![0x34, 0x12, 0x78, 0x56]);
}

#[test]
fn map_track_handles_instances_and_bgm_controller_respects_mute_and_transitions() {
    assert!(map_track("杭州城").is_some());
    let trial_track = map_track("试炼幻境@99").expect("dungeon instance track");
    assert!(trial_track.starts_with("山洞") && trial_track.ends_with(".mp3"));
    let valley_track = map_track("灵兽谷@3").expect("valley instance track");
    assert!(valley_track.ends_with(".mp3"));

    let mut ctrl = NativeAudioController::default();
    ctrl.step(true, true, false, "", None, 0, None);
    assert_eq!(
        ctrl.desired_bgm_uri,
        format!("assets/audio/music/{TITLE_TRACK}")
    );

    ctrl.step(true, true, true, "试炼幻境@42", None, 0, Some(50));
    assert_eq!(
        ctrl.desired_bgm_uri,
        format!("assets/audio/music/{trial_track}")
    );

    // Muting music immediately clears desired BGM URI
    ctrl.step(false, true, true, "试炼幻境@42", None, 0, Some(50));
    assert_eq!(ctrl.desired_bgm_uri, "");

    // Re-enabling music restores map BGM
    ctrl.step(true, true, true, "灵兽谷@2", None, 0, Some(50));
    assert_eq!(
        ctrl.desired_bgm_uri,
        format!("assets/audio/music/{valley_track}")
    );
}

#[test]
fn sfx_queue_caps_duplicate_voices_and_clears_when_muted() {
    let _ = drain_sfx(false);
    for _ in 0..7 {
        enqueue_sfx("assets/ui/items/pick.wav", 0.7);
    }
    let batch = drain_sfx(true);
    assert_eq!(batch.len(), MAX_VOICES_PER_SFX);

    enqueue_sfx("assets/ui/items/money.wav", 0.8);
    assert!(drain_sfx(false).is_empty());
    assert!(drain_sfx(true).is_empty());
}
