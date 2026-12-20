    if ((!ref->forced || ref->sound_only) && !ref->status.calibrating &&
        !(ref->sensorless && ref->sensorless_config.startup && realtime->sensorless.output.blend < 1)) {
        const float limit = ref->current.current_limit_a;
        const bool pcm_active = !ref->forced &&
            sound_pcm_stream.magic == SOUND_PCM_MAGIC &&
            ((sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u ||
             realtime->sound.pcm.fade_gain > 1e-4f);
        const bool torque_axis = pcm_active
            ? ((sound_pcm_stream.flags & SOUND_PCM_FLAG_TORQUE_AXIS) != 0u)
            : ((ref->sound.injection & 1u) != 0u);
        const float other = torque_axis ? id_a : iq_a;
        const float base = torque_axis ? iq_a : id_a;
        const float room = fmaxf(0, sqrtf(fmaxf(0, limit * limit - other * other)) - fabsf(base));
        const float axis_inductance = torque_axis ? ref->current.inductance_q_h
                                                  : ref->current.inductance_d_h;
        float pcm_ff_v = 0.0f;
        float pcm_a = 0.0f;
        float pcm_amp = 0.0f;
        if (pcm_active) {
            pcm_a = sound_pcm_step(&realtime->sound, dt, room, axis_inductance, voltage_limit,
                                   &pcm_ff_v);
            pcm_amp = realtime->sound.output_amplitude_a;
        }
        float synth_ff_v = 0.0f;
        const float synth_a = high_frequency_injection_step_with_feedforward(
            &realtime->sound, &ref->sound, sample_frame->now_us, room,
            axis_inductance, voltage_limit, &synth_ff_v);
        const float synth_amp = realtime->sound.output_amplitude_a;
        float sound_a = pcm_a + synth_a;
        if (sound_a > room)
            sound_a = room;
        else if (sound_a < -room)
            sound_a = -room;
        float sound_ff_v = pcm_ff_v + synth_ff_v;
        if (sound_ff_v > voltage_limit)
            sound_ff_v = voltage_limit;
        else if (sound_ff_v < -voltage_limit)
            sound_ff_v = -voltage_limit;
        if (torque_axis) {
            iq_a += sound_a;
            sound_vq_ff_v = sound_ff_v;
        } else {
            id_a += sound_a;
            sound_vd_ff_v = sound_ff_v;
        }
        const float combined_amp = pcm_amp + synth_amp;
        realtime->sound.output_amplitude_a = combined_amp > room ? room : combined_amp;
        realtime->sample.sound_amplitude_a = realtime->sound.output_amplitude_a;
        realtime->sample.sound_available_a = room;
    }
