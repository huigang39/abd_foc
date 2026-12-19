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
        float sound_ff_v = 0.0f;
        const float sound_a = pcm_active
            ? sound_pcm_step(&realtime->sound, dt, room, axis_inductance, voltage_limit, &sound_ff_v)
            : high_frequency_injection_step_with_feedforward(
                  &realtime->sound, &ref->sound, sample_frame->now_us, room,
                  axis_inductance, voltage_limit, &sound_ff_v);
        if (torque_axis) {
            iq_a += sound_a;
            sound_vq_ff_v = sound_ff_v;
        } else {
            id_a += sound_a;
            sound_vd_ff_v = sound_ff_v;
        }
        realtime->sample.sound_amplitude_a = realtime->sound.output_amplitude_a;
        realtime->sample.sound_available_a = room;
    }
