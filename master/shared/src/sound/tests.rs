use super::drums::*;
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

    let chord = rt
        .step_mailbox_sound(0.02, 5.0)
        .expect("atomic chord frame");
    let (_, lease_us, voices) = unpack_chord_frame(chord).expect("valid chord frame");
    assert!((24_000..=SOUND_LEASE_US).contains(&lease_us));
    assert!(
        voices
            .iter()
            .any(|v| v.amp6 > 0 && (12..=118).contains(&v.pitch)),
        "at least one voice must be active in chord frame"
    );
}

#[test]
fn chord_frame_pack_unpack_is_bit_exact_for_all_four_voices() {
    let voices = [
        PackedChordVoice {
            pitch: 36,
            amp6: 45,
            gen3: 1,
            role: VOICE_ROLE_BASS,
        },
        PackedChordVoice {
            pitch: 60,
            amp6: 31,
            gen3: 5,
            role: VOICE_ROLE_HARMONY,
        },
        PackedChordVoice {
            pitch: 64,
            amp6: 33,
            gen3: 7,
            role: VOICE_ROLE_HARMONY,
        },
        PackedChordVoice {
            pitch: 79,
            amp6: 63,
            gen3: 3,
            role: VOICE_ROLE_MELODY,
        },
    ];
    let frame = pack_chord_frame(42, 3, 86_000, voices);
    for &v in &frame {
        assert!(v.is_finite());
        assert_eq!(v.floor(), v);
        assert!((0.0..=16_777_215.0).contains(&v));
    }
    let (inj, lease_us, decoded) = unpack_chord_frame(frame).expect("decode chord");
    assert_eq!(inj, 3);
    assert_eq!(lease_us, 86_000);
    assert_eq!(decoded, voices);
}

#[test]
fn polyphonic_chord_arrives_atomically_and_pins_slots_across_melody_changes_and_rests() {
    let mut rt = MidiRuntime::default();
    rt.song = MidiSong {
        name: "poly".into(),
        tracks: vec![MidiTrackData {
            title: "4-voice".into(),
            duration_s: 0.40,
            min_pitch: 48,
            max_pitch: 76,
            notes: vec![
                MidiNote {
                    id: 1,
                    pitch: 48,
                    velocity: 90,
                    start_s: 0.00,
                    duration_s: 0.24,
                },
                MidiNote {
                    id: 2,
                    pitch: 60,
                    velocity: 90,
                    start_s: 0.00,
                    duration_s: 0.24,
                },
                MidiNote {
                    id: 3,
                    pitch: 64,
                    velocity: 90,
                    start_s: 0.00,
                    duration_s: 0.24,
                },
                MidiNote {
                    id: 4,
                    pitch: 72,
                    velocity: 100,
                    start_s: 0.00,
                    duration_s: 0.12,
                },
                MidiNote {
                    id: 5,
                    pitch: 76,
                    velocity: 100,
                    start_s: 0.14,
                    duration_s: 0.06,
                },
                MidiNote {
                    id: 6,
                    pitch: 67,
                    velocity: 96,
                    start_s: 0.30,
                    duration_s: 0.08,
                },
            ],
        }],
        drums: Vec::new(),
        beat_times_s: Vec::new(),
    };
    rt.auto_tune_track();
    assert!(!rt.torque_axis, "default injects on d-axis");
    assert_eq!(rt.polyphony, 4);
    assert!(
        rt.harmonics,
        "low-register bass track should enable harmonics"
    );
    rt.playing = true;

    let env = rt.step_mailbox_sound(0.004, 5.0).expect("settings frame");
    assert_eq!(env[1], SOUND_SETTINGS_MAGIC);

    let first_chord = rt
        .step_mailbox_sound(0.004, 5.0)
        .expect("first chord frame");
    let (_, _, first_voices) = unpack_chord_frame(first_chord).expect("atomic chord");
    let mut first_pitches: Vec<u8> = first_voices
        .iter()
        .filter(|v| v.amp6 > 0)
        .map(|v| v.pitch)
        .collect();
    first_pitches.sort_unstable();
    assert_eq!(
        first_pitches,
        vec![48, 60, 64, 72],
        "all 4 simultaneous notes must arrive atomically in one single frame"
    );

    let mut assigned_slot = std::collections::HashMap::<(u8, u8), usize>::new();
    for (slot, v) in first_voices.iter().enumerate() {
        if v.amp6 > 0 {
            assigned_slot.insert((v.pitch, v.gen3), slot);
        }
    }
    let mut saw_rest_release = false;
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
        let (_, _, voices) = unpack_chord_frame(frame).expect("chord frame");
        let active_count = voices.iter().filter(|v| v.amp6 > 0).count();
        if active_count == 0 {
            saw_rest_release = true;
        }
        for (slot, v) in voices.iter().enumerate() {
            if v.amp6 > 0 {
                let prev = *assigned_slot.entry((v.pitch, v.gen3)).or_insert(slot);
                assert_eq!(
                    prev, slot,
                    "pitch {} gen {} jumped from slot {prev} to {slot}",
                    v.pitch, v.gen3
                );
            }
        }
    }

    assert!(
        assigned_slot.keys().any(|&(p, _)| p == 76),
        "melody note 76 emitted"
    );
    assert!(
        assigned_slot.keys().any(|&(p, _)| p == 67),
        "post-rest note 67 emitted"
    );
    assert!(
        saw_rest_release,
        "rest must emit an atomic all-zero release chord frame"
    );
    assert!(
        !mono_reset_during_rest,
        "rests must not emit monophonic stop frames that reset ADSR"
    );
}

#[test]
fn outer_voice_priority_preserves_bass_and_melody_and_dedups_octaves() {
    let mut rt = MidiRuntime::default();
    rt.song = MidiSong {
        name: "dense-chord".into(),
        tracks: vec![MidiTrackData {
            title: "6-note".into(),
            duration_s: 0.5,
            min_pitch: 36,
            max_pitch: 83,
            notes: vec![
                MidiNote {
                    id: 1,
                    pitch: 36,
                    velocity: 95,
                    start_s: 0.0,
                    duration_s: 0.4,
                },
                MidiNote {
                    id: 2,
                    pitch: 48,
                    velocity: 95,
                    start_s: 0.0,
                    duration_s: 0.4,
                },
                MidiNote {
                    id: 3,
                    pitch: 60,
                    velocity: 95,
                    start_s: 0.0,
                    duration_s: 0.4,
                },
                MidiNote {
                    id: 4,
                    pitch: 64,
                    velocity: 90,
                    start_s: 0.0,
                    duration_s: 0.4,
                },
                MidiNote {
                    id: 5,
                    pitch: 67,
                    velocity: 90,
                    start_s: 0.0,
                    duration_s: 0.4,
                },
                MidiNote {
                    id: 6,
                    pitch: 83,
                    velocity: 95,
                    start_s: 0.0,
                    duration_s: 0.4,
                },
            ],
        }],
        drums: Vec::new(),
        beat_times_s: Vec::new(),
    };
    rt.auto_tune_track();
    rt.playing = true;
    let _ = rt.step_mailbox_sound(0.004, 5.0).expect("settings");
    let frame = rt.step_mailbox_sound(0.004, 5.0).expect("chord");
    let (_, _, voices) = unpack_chord_frame(frame).expect("unpack");

    let mut pitches: Vec<u8> = voices.iter().map(|v| v.pitch).collect();
    pitches.sort_unstable();
    assert_eq!(
        pitches,
        vec![36, 64, 67, 83],
        "must preserve bass (36), melody (83), and unique chord tones (64, 67) over octave duplicates (48, 60)"
    );
    let melody = voices.iter().find(|v| v.pitch == 83).unwrap();
    let bass = voices.iter().find(|v| v.pitch == 36).unwrap();
    let harmony = voices.iter().find(|v| v.pitch == 64).unwrap();
    assert_eq!(melody.role, VOICE_ROLE_MELODY);
    assert_eq!(bass.role, VOICE_ROLE_BASS);
    assert_eq!(harmony.role, VOICE_ROLE_HARMONY);
    assert!(
        melody.amp6 > harmony.amp6,
        "melody ({}) should have higher amplitude than inner harmony ({})",
        melody.amp6,
        harmony.amp6
    );
}

#[test]
fn torque_axis_can_switch_between_d_and_q_and_persists_across_retune() {
    let mut rt = MidiRuntime::default();
    assert!(!rt.torque_axis);
    assert_eq!(rt.to_full_json()["torqueAxis"], "d");

    rt.set_params(&serde_json::json!({"torqueAxis": "q"}));
    assert!(rt.torque_axis);
    assert_eq!(rt.to_full_json()["torqueAxis"], "q");

    rt.set_params(&serde_json::json!({"transpose": 2}));
    assert!(rt.torque_axis);
    rt.load_demo();
    assert!(rt.torque_axis);

    rt.playing = true;
    let env = rt.step_mailbox_sound(0.01, 5.0).expect("settings frame");
    assert_eq!(env[1], SOUND_SETTINGS_MAGIC);

    let q_chord = rt
        .step_mailbox_sound(0.02, 5.0)
        .expect("q-axis chord frame");
    let (q_inj, _, _) = unpack_chord_frame(q_chord).expect("q chord");
    assert_eq!(q_inj & 1, 1, "q-axis sets injection bit 0");

    rt.set_params(&serde_json::json!({"torqueAxis": "split"}));
    assert_eq!(rt.axis_mode, super::SoundAxisMode::Split);
    assert_eq!(rt.to_full_json()["torqueAxis"], "split");
    let split_chord = rt.step_mailbox_sound(0.01, 5.0).expect("split chord frame");
    let (split_inj, _, _) = unpack_chord_frame(split_chord).expect("split chord");
    assert_eq!(
        split_inj & 5,
        4,
        "split mode sets injection bit 2 and clears bit 0"
    );

    rt.set_params(&serde_json::json!({"torqueAxis": "d"}));
    assert!(!rt.torque_axis);
    assert_eq!(rt.axis_mode, super::SoundAxisMode::D);
    let d_chord = rt
        .step_mailbox_sound(0.01, 5.0)
        .expect("d-axis chord frame");
    let (d_inj, _, _) = unpack_chord_frame(d_chord).expect("d chord");
    assert_eq!(d_inj & 5, 0, "d-axis clears injection bits 0 and 2");
}

#[test]
fn music_to_velocity_follows_pitch_and_direction_and_decays_on_rests() {
    let mut rt = MidiRuntime::default();
    rt.song = MidiSong {
        name: "velocity-link".into(),
        tracks: vec![MidiTrackData {
            title: "melody".into(),
            duration_s: 1.5,
            min_pitch: 48,
            max_pitch: 72,
            notes: vec![
                MidiNote {
                    id: 1,
                    pitch: 48,
                    velocity: 100,
                    start_s: 0.0,
                    duration_s: 0.35,
                },
                MidiNote {
                    id: 2,
                    pitch: 72,
                    velocity: 100,
                    start_s: 0.40,
                    duration_s: 0.35,
                },
            ],
        }],
        drums: Vec::new(),
        beat_times_s: Vec::new(),
    };
    rt.auto_tune_track();
    rt.set_params(&serde_json::json!({
        "velocityLink": "music_to_velocity",
        "velocityLinkMaxRadS": 4.0,
        "velocityLinkDirection": "bidirectional"
    }));
    rt.playing = true;
    let _ = rt.step_mailbox_sound_with_velocity(0.01, 10.0, None);
    for _ in 0..12 {
        let _ = rt.step_mailbox_sound_with_velocity(0.02, 10.0, None);
    }
    assert!(
        rt.linked_velocity_rad_s < -1.0,
        "lowest pitch in bidirectional mode should spin negative, got {}",
        rt.linked_velocity_rad_s
    );
    rt.seek(0.42);
    for _ in 0..15 {
        let _ = rt.step_mailbox_sound_with_velocity(0.02, 10.0, None);
    }
    assert!(
        rt.linked_velocity_rad_s > 1.0,
        "highest pitch in bidirectional mode should spin positive, got {}",
        rt.linked_velocity_rad_s
    );
    rt.seek(0.90);
    for _ in 0..25 {
        let _ = rt.step_mailbox_sound_with_velocity(0.02, 10.0, None);
    }
    assert!(
        rt.linked_velocity_rad_s.abs() < 0.05,
        "rest should smoothly decay linked velocity toward 0, got {}",
        rt.linked_velocity_rad_s
    );
}

#[test]
fn velocity_to_music_scales_rate_and_stalls_cleanly_below_deadband() {
    let mut rt = MidiRuntime::default();
    rt.set_params(&serde_json::json!({
        "velocityLink": "velocity_to_music",
        "velocityLinkRefRadS": 2.0
    }));
    rt.playing = true;
    let _ = rt.step_mailbox_sound_with_velocity(0.01, 10.0, Some(0.0));
    let start_pos = rt.position_s;
    for _ in 0..5 {
        let _ = rt.step_mailbox_sound_with_velocity(0.02, 10.0, Some(0.02));
    }
    assert_eq!(
        rt.position_s, start_pos,
        "below deadband must freeze song cursor"
    );
    assert_eq!(rt.effective_rate, 0.0);

    for _ in 0..12 {
        let _ = rt.step_mailbox_sound_with_velocity(0.02, 10.0, Some(4.0));
    }
    assert!(
        rt.effective_rate > 1.5,
        "4 rad/s at 2 rad/s reference should approach 2x rate, got {}",
        rt.effective_rate
    );
    assert!(rt.position_s > start_pos + 0.1);
}

#[test]
fn loop_mode_wraps_seamlessly_without_stopping() {
    let mut rt = MidiRuntime::default();
    rt.song = MidiSong {
        name: "loop-test".into(),
        tracks: vec![MidiTrackData {
            title: "short".into(),
            duration_s: 0.20,
            min_pitch: 60,
            max_pitch: 64,
            notes: vec![
                MidiNote {
                    id: 1,
                    pitch: 60,
                    velocity: 100,
                    start_s: 0.00,
                    duration_s: 0.09,
                },
                MidiNote {
                    id: 2,
                    pitch: 64,
                    velocity: 100,
                    start_s: 0.10,
                    duration_s: 0.09,
                },
            ],
        }],
        drums: Vec::new(),
        beat_times_s: Vec::new(),
    };
    rt.auto_tune_track();
    rt.set_params(&serde_json::json!({"loop": true}));
    assert!(rt.loop_enabled);
    assert_eq!(rt.to_full_json()["loop"], true);

    rt.playing = true;
    let _ = rt.step_mailbox_sound(0.01, 5.0);
    let mut wrapped = false;
    let mut prev_pos = 0.0;
    for _ in 0..30 {
        let frame = rt.step_mailbox_sound(0.02, 5.0);
        assert!(
            rt.playing,
            "looping playback must stay playing past track end"
        );
        if let Some(f) = frame {
            assert!(
                f[1] < SOUND_WIRE_MAGIC || f[1] >= SOUND_VOICE_BASE,
                "looping wrap must not emit monophonic stop pulse"
            );
        }
        if rt.position_s < prev_pos {
            wrapped = true;
        }
        prev_pos = rt.position_s;
    }
    assert!(wrapped, "cursor must wrap back to start in loop mode");
}

#[test]
fn gm_channel_10_parses_into_drums_without_polluting_melody() {
    let mut events = Vec::new();
    events.extend([0, 0xff, 0x51, 3, 0x07, 0xa1, 0x20]);
    events.extend([0, 0x90, 60, 100]);
    events.extend([0, 0x99, 36, 120, 0, 0x99, 42, 84]);
    events.extend([0x83, 0x60, 0x80, 60, 0, 0, 0x99, 38, 110]);
    events.extend([0x83, 0x60, 0x89, 38, 0, 0, 0xff, 0x2f, 0]);
    let mut file = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    file.extend((events.len() as u32).to_be_bytes());
    file.extend(events);

    let song = MidiSong::from_bytes("gm_drums.mid", &file).expect("parse gm drums");
    assert_eq!(song.tracks.len(), 1);
    assert_eq!(
        song.tracks[0].notes.len(),
        1,
        "GM channel 10 percussion must not leak into melodic notes"
    );
    assert_eq!(song.tracks[0].notes[0].pitch, 60);
    assert_eq!(song.drums.len(), 3);
    assert_eq!(song.drums[0].kind, DrumKind::Kick);
    assert_eq!(song.drums[1].kind, DrumKind::ClosedHat);
    assert_eq!(song.drums[2].kind, DrumKind::Snare);
    assert!((song.drums[2].start_s - 0.5).abs() < 1e-3);
}

#[test]
fn auto_drum_modes_and_drum_frame_packing_emit_clean_triggers() {
    let mut rt = MidiRuntime::default();
    rt.set_params(&serde_json::json!({
        "drumMode": "electronic",
        "drumVolumePct": 80
    }));
    assert_eq!(rt.drum_mode, DrumMode::Electronic);
    assert!((rt.drum_volume - 0.8).abs() < 1e-6);
    assert!(!rt.effective_drums().is_empty());
    let snap = rt.to_full_json();
    assert_eq!(snap["drumMode"], "electronic");
    assert_eq!(snap["drumVolumePct"], 80.0);
    assert!(!snap["drums"].as_array().unwrap().is_empty());

    rt.playing = true;
    let _ = rt.step_mailbox_sound(0.004, 5.0).expect("settings");
    let mut saw_kick = false;
    let mut saw_hat = false;
    let mut saw_clap = false;
    for _ in 0..400 {
        let Some(frame) = rt.step_mailbox_sound(0.004, 5.0) else {
            continue;
        };
        if let Some((_inj, trig, duck, peak)) = unpack_drum_frame(frame) {
            assert!(peak > 0.0 && peak <= 5.0);
            assert!((20..=60).contains(&duck));
            if trig.kick_kind == 1 && trig.kick_amp6 > 0 {
                saw_kick = true;
            }
            if trig.hat_kind > 0 && trig.hat_amp6 > 0 {
                saw_hat = true;
            }
            if trig.snare_kind == 2 && trig.snare_amp6 > 0 {
                saw_clap = true;
            }
        }
    }
    assert!(saw_kick, "electronic auto-drum must emit kick triggers");
    assert!(saw_hat, "electronic auto-drum must emit hi-hat triggers");
    assert!(saw_clap, "electronic auto-drum must emit clap triggers");

    rt.set_params(&serde_json::json!({"drumMode": "rnb"}));
    assert_eq!(rt.drum_mode, DrumMode::Rnb);
    assert_eq!(rt.to_full_json()["drumMode"], "rnb");
    let rnb_drums = rt.effective_drums();
    assert!(rnb_drums.iter().any(|d| d.kind == DrumKind::Kick));
    assert!(rnb_drums.iter().any(|d| d.kind == DrumKind::Snare));
    assert!(rnb_drums.iter().any(|d| d.kind == DrumKind::Rimshot));
    assert!(rnb_drums.iter().any(|d| d.kind == DrumKind::ClosedHat));
}

#[test]
fn live_keyboard_emits_polyphonic_chords_and_releases_cleanly() {
    let mut rt = MidiRuntime::default();
    rt.amplitude_a = 1.5;
    rt.volume = 1.0;

    rt.live_note_on(60, 110);
    rt.live_note_on(64, 110);
    rt.live_note_on(67, 110);
    assert!(rt.is_live_active());

    let settings = rt
        .step_live_mailbox_sound(0.004, 10.0)
        .expect("settings frame");
    assert_eq!(settings[1], SOUND_SETTINGS_MAGIC);

    let chord = rt
        .step_live_mailbox_sound(0.004, 10.0)
        .expect("chord frame");
    let (_inj, lease, voices) = unpack_chord_frame(chord).expect("valid chord frame");
    assert_eq!(lease, SOUND_LEASE_US);
    let pitches: Vec<u8> = voices
        .iter()
        .filter(|v| v.amp6 > 0)
        .map(|v| v.pitch)
        .collect();
    assert_eq!(pitches.len(), 3);
    assert!(pitches.contains(&60) && pitches.contains(&64) && pitches.contains(&67));

    rt.live_note_off(60);
    rt.live_note_off(64);
    rt.live_note_off(67);
    let release = rt
        .step_live_mailbox_sound(0.004, 10.0)
        .expect("release frame");
    let (_inj, lease_after, voices_after) = unpack_chord_frame(release).expect("valid release");
    assert_eq!(lease_after, 0);
    assert!(voices_after.iter().all(|v| v.amp6 == 0));
    assert!(!rt.is_live_active());
}

#[test]
fn live_sustain_fades_out_gradually_and_terminates() {
    let mut rt = MidiRuntime::default();
    rt.amplitude_a = 2.0;
    rt.volume = 1.0;

    rt.live_note_on(60, 110);
    let _ = rt.step_live_mailbox_sound(0.004, 10.0);
    let initial = rt
        .step_live_mailbox_sound(0.004, 10.0)
        .expect("initial chord");
    let (_, _, init_voices) = unpack_chord_frame(initial).unwrap();
    let init_amp = init_voices.iter().map(|v| v.amp6).max().unwrap_or(0);
    assert!(init_amp >= 50);

    rt.live_note_off_with_sustain(60, true);
    let mut amps = Vec::new();
    for _ in 0..80 {
        if let Some(frame) = rt.step_live_mailbox_sound(0.03, 10.0)
            && let Some((_, _, voices)) = unpack_chord_frame(frame)
        {
            amps.push(voices.iter().map(|v| v.amp6).max().unwrap_or(0));
        }
    }
    assert!(amps.len() >= 10, "expected smooth multi-step decay frames");
    assert!(amps.first().copied().unwrap() > 10);
    assert_eq!(amps.last().copied().unwrap(), 0);
    assert!(!rt.is_live_active());
    for pair in amps.windows(2) {
        assert!(pair[1] <= pair[0], "sustain fade must be monotonic");
    }
}

#[test]
fn midi_bass_boost_does_not_crush_mid_and_high_melody_notes() {
    let mut rt = MidiRuntime::default();
    rt.amplitude_a = 4.0;
    rt.volume = 1.0;
    rt.set_params(&serde_json::json!({"bassDb": 12.0}));
    rt.playing = true;
    rt.paused = false;
    rt.position_s = 0.0;
    let mut max_amp6 = 0u8;
    for _ in 0..80 {
        if let Some(frame) = rt.step_mailbox_sound(0.01, 10.0)
            && let Some((_, _, voices)) = unpack_chord_frame(frame)
        {
            for v in voices {
                max_amp6 = max_amp6.max(v.amp6);
            }
        }
    }
    assert!(
        max_amp6 >= 58,
        "boosting bass EQ must not attenuate melody notes; got max amp6={max_amp6}"
    );
}

#[test]
fn midi_song_from_notes_sorts_and_loads_into_runtime() {
    let mut rt = MidiRuntime::default();
    rt.load_notes(
        Some("键盘录谱".into()),
        vec![
            (67, 1.0, 0.4, 108),
            (60, 0.2, 0.5, 100),
            (64, 0.2, 0.5, 104),
        ],
    );
    assert_eq!(rt.song.name, "键盘录谱");
    assert_eq!(rt.track_index, 0);
    let trk = &rt.song.tracks[rt.track_index];
    assert_eq!(trk.notes.len(), 3);
    assert_eq!(trk.notes[0].pitch, 60);
    assert_eq!(trk.notes[1].pitch, 64);
    assert_eq!(trk.notes[2].pitch, 67);
    assert!(trk.duration_s >= 4.0);

    rt.load_notes(Some("空白乐谱".into()), Vec::new());
    let empty = &rt.song.tracks[rt.track_index];
    assert!(empty.notes.is_empty());
    assert!(empty.duration_s >= 4.0);
    assert!(empty.min_pitch < empty.max_pitch);
}

#[test]
fn output_scale_follows_system_volume_and_mutes_to_zero() {
    let mut rt = MidiRuntime::default();
    rt.amplitude_a = 4.0;
    rt.volume = 1.0;
    rt.set_output_scale(1.0);
    assert!((rt.effective_amplitude_a() - 4.0).abs() < 1e-9);

    rt.set_output_scale(0.5);
    assert!((rt.effective_amplitude_a() - 2.0).abs() < 1e-9);

    rt.set_output_scale(0.0);
    assert_eq!(rt.effective_amplitude_a(), 0.0);
    rt.live_note_on(69, 110);
    let _ = rt.step_live_mailbox_sound(0.004, 10.0);
    if let Some(frame) = rt.step_live_mailbox_sound(0.004, 10.0)
        && let Some((_, _, voices)) = unpack_chord_frame(frame)
    {
        assert!(voices.iter().all(|v| v.amp6 == 0));
    }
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
