use super::playback::*;
use super::*;

#[test]
fn bundled_nokia_midi_parses_and_emits_valid_mailbox_frames() {
    let mut rt = MidiRuntime::default();
    assert!(!rt.song.tracks.is_empty());
    assert!(rt.duration_s() > 1.0);
    rt.playing = true;

    let env = rt.step_mailbox_sound(0.01, 5.0).expect("envelope frame");
    assert_eq!(env[1], SOUND_SETTINGS_MAGIC);
    assert!(env[4] <= 5.0);

    let voice = rt.step_mailbox_sound(0.02, 5.0).expect("voice frame");
    assert!((14_000_000.0..=14_016_383.0).contains(&voice[1]));
    assert!(voice[2] >= 20.0 && voice[2] <= 8000.0);
}

#[test]
#[ignore = "timing harness, run with --ignored --nocapture"]
fn perf_midi_tempo_changes() {
    let mut events = Vec::new();
    for i in 0..4096 {
        events.extend([0, 0xff, 0x51, 3, 7, 0xa1, i as u8]);
        events.extend([0, 0x90, 60, 80, 32, 0x80, 60, 0]);
    }
    events.extend([0, 0xff, 0x2f, 0]);
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    file.extend((events.len() as u32).to_be_bytes());
    file.extend(events);

    let start = std::time::Instant::now();
    let song = MidiSong::from_bytes("tempo.mid", std::hint::black_box(&file)).unwrap();
    eprintln!("4096 MIDI notes and tempos in {:?}", start.elapsed());
    assert_eq!(song.tracks[0].notes.len(), 4096);
}
