if ((!ref->forced || ref->sound_only) && !ref->status.calibrating &&
    !(ref->sensorless && ref->sensorless_config.startup && realtime->sensorless.output.blend < 1)) {
    const float limit = ref->current.current_limit_a;
    const bool pcm_active = (!ref->forced || ref->sound_only) &&
                            sound_pcm_stream.magic == SOUND_PCM_MAGIC &&
                            ((sound_pcm_stream.flags & SOUND_PCM_FLAG_ACTIVE) != 0u ||
                             realtime->sound.pcm.fade_gain > 1e-4f);
    if (!pcm_active && !ref->sound.duration_us) {
        if (realtime->sound.sequence || realtime->sound.output_amplitude_a != 0.0f ||
            realtime->sound.remaining_samples || realtime->sound.gain != 0.0f)
            realtime->sound = (HighFrequencyInjection){0};
        realtime->sample.sound_amplitude_a = 0.0f;
        realtime->sample.sound_available_a = SOUND_AVAILABLE_LAZY_SENTINEL;
    } else {
        const bool split_axis = pcm_active
                                    ? ((sound_pcm_stream.flags & SOUND_PCM_FLAG_SPLIT_AXIS) != 0u)
                                    : ((ref->sound.injection & SOUND_INJ_SPLIT_AXIS) != 0u);
        const bool torque_axis = pcm_active
                                     ? ((sound_pcm_stream.flags & SOUND_PCM_FLAG_TORQUE_AXIS) != 0u)
                                     : ((ref->sound.injection & SOUND_INJ_TORQUE_AXIS) != 0u);
        float room = 0.0f;
        if (split_axis) {
            const float base_mag =
                (id_a == 0.0f && iq_a == 0.0f) ? 0.0f : angle_vector_norm(id_a, iq_a);
            room = fmaxf(0.0f, limit - base_mag);
        } else {
            const float other = torque_axis ? id_a : iq_a;
            const float base = torque_axis ? iq_a : id_a;
            const float avail =
                other == 0.0f ? limit : sqrtf(fmaxf(0.0f, limit * limit - other * other));
            room = fmaxf(0.0f, avail - fabsf(base));
        }
        float pcm_d_a = 0.0f, pcm_q_a = 0.0f, pcm_ff_d_v = 0.0f, pcm_ff_q_v = 0.0f;
        float pcm_amp = 0.0f;
        if (pcm_active) {
            sound_pcm_step_axes(&realtime->sound,
                                dt,
                                room,
                                ref->current.inductance_d_h,
                                ref->current.inductance_q_h,
                                voltage_limit,
                                &pcm_d_a,
                                &pcm_q_a,
                                &pcm_ff_d_v,
                                &pcm_ff_q_v);
            pcm_amp = realtime->sound.output_amplitude_a;
        }
        float synth_d_a = 0.0f, synth_q_a = 0.0f, synth_ff_d_v = 0.0f, synth_ff_q_v = 0.0f;
        float synth_amp = 0.0f;
        if (ref->sound.duration_us != 0u || realtime->sound.sequence != 0u) {
            const float prev_ff = realtime->sound.output_feedforward_v;
            high_frequency_injection_step_axes(&realtime->sound,
                                               &ref->sound,
                                               sample_frame->now_us,
                                               room,
                                               ref->current.inductance_d_h,
                                               ref->current.inductance_q_h,
                                               voltage_limit,
                                               &synth_d_a,
                                               &synth_q_a,
                                               &synth_ff_d_v,
                                               &synth_ff_q_v);
            synth_amp = realtime->sound.output_amplitude_a;
            if (pcm_active && fabsf(prev_ff) > fabsf(realtime->sound.output_feedforward_v))
                realtime->sound.output_feedforward_v = prev_ff;
        }

        float sound_d_a = pcm_d_a + synth_d_a;
        float sound_q_a = pcm_q_a + synth_q_a;
        float sound_ff_d_v = pcm_ff_d_v + synth_ff_d_v;
        float sound_ff_q_v = pcm_ff_q_v + synth_ff_q_v;
        const float sound_mag = angle_vector_norm(sound_d_a, sound_q_a);
        if (sound_mag > room && sound_mag > 1e-6f) {
            const float scale = room / sound_mag;
            sound_d_a *= scale;
            sound_q_a *= scale;
            sound_ff_d_v *= scale;
            sound_ff_q_v *= scale;
        }
        if (sound_ff_d_v > voltage_limit)
            sound_ff_d_v = voltage_limit;
        else if (sound_ff_d_v < -voltage_limit)
            sound_ff_d_v = -voltage_limit;
        if (sound_ff_q_v > voltage_limit)
            sound_ff_q_v = voltage_limit;
        else if (sound_ff_q_v < -voltage_limit)
            sound_ff_q_v = -voltage_limit;

        id_a += sound_d_a;
        iq_a += sound_q_a;
        sound_vd_ff_v = sound_ff_d_v;
        sound_vq_ff_v = sound_ff_q_v;

        const float combined_amp = pcm_amp + synth_amp;
        realtime->sound.output_amplitude_a = combined_amp > room ? room : combined_amp;
        realtime->sample.sound_amplitude_a = realtime->sound.output_amplitude_a;
        realtime->sample.sound_available_a = room;
    }
}
