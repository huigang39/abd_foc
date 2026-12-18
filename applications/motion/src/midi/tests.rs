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
fn polyphonic_notes_stay_pinned_to_their_voice_slots_across_melody_changes_and_rests() {
    let mut rt = MidiRuntime::default();
    rt.song = MidiSong {
        name: "poly".into(),
        tracks: vec![MidiTrackData {
            title: "4-voice".into(),
            duration_s: 0.40,
            min_pitch: 48,
            max_pitch: 76,
            notes: vec![
                // Held bass and inner voices from 0.00..0.24
                MidiNote { id: 1, pitch: 48, velocity: 90, start_s: 0.00, duration_s: 0.24 },
                MidiNote { id: 2, pitch: 60, velocity: 90, start_s: 0.00, duration_s: 0.24 },
                MidiNote { id: 3, pitch: 64, velocity: 90, start_s: 0.00, duration_s: 0.24 },
                // Higher melody enters at 0.04 and ends at 0.12
                MidiNote { id: 4, pitch: 72, velocity: 100, start_s: 0.04, duration_s: 0.08 },
                // Even higher melody enters at 0.14 and ends at 0.20
                MidiNote { id: 5, pitch: 76, velocity: 100, start_s: 0.14, duration_s: 0.06 },
                // Silent rest from 0.24..0.30, then a new note at 0.30..0.38
                MidiNote { id: 6, pitch: 67, velocity: 96, start_s: 0.30, duration_s: 0.08 },
            ],
        }],
    };
    rt.auto_tune_track();
    assert!(!rt.torque_axis, "auto-tune always injects on d-axis");
    assert_eq!(rt.polyphony, 4);
    assert!(rt.harmonics, "low-register bass track should enable harmonics");
    rt.playing = true;

    let env = rt.step_mailbox_sound(0.004, 5.0).expect("settings frame");
    assert_eq!(env[1], SOUND_SETTINGS_MAGIC);

    let mut assigned_slot = std::collections::HashMap::<u32, u32>::new();
    let mut release_frames = 0usize;
    let mut mono_reset_during_rest = false;

    for _ in 0..95 {
        let Some(frame) = rt.step_mailbox_sound(0.004, 5.0) else {
            continue;
        };
        if frame[1] >= SOUND_WIRE_MAGIC && frame[1] < SOUND_VOICE_BASE {
            if rt.playing {
                mono_reset_during_rest = true;
            }
            continue;
        }
        assert!(
            (SOUND_VOICE_BASE..=14_016_383.0).contains(&frame[1]),
            "unexpected frame magic {}",
            frame[1]
        );
        let packed = (frame[1] - SOUND_VOICE_BASE) as u32;
        let note_id = packed >> 4;
        let slot = (packed >> 2) & 3;
        if frame[3] == 0.0 {
            assert_eq!(note_id, 0);
            release_frames += 1;
        } else {
            let prev = *assigned_slot.entry(note_id).or_insert(slot);
            assert_eq!(prev, slot, "note {note_id} jumped from slot {prev} to {slot}");
        }
    }

    assert_eq!(assigned_slot.len(), 6, "all 6 notes must be emitted");
    assert!(release_frames >= 4, "ended slots must emit explicit gate-off releases");
    assert!(!mono_reset_during_rest, "rests must not emit monophonic stop frames that reset ADSR");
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
