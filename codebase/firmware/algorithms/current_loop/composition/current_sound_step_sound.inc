    if (!ref->forced && !ref->status.calibrating &&
        !(ref->sensorless && ref->sensorless_config.startup && realtime->sensorless.output.blend < 1)) {
        const float limit = ref->current.current_limit_a;
        const bool torque_axis = (ref->sound.injection & 1u) != 0;
        const float other = torque_axis ? id_a : iq_a;
        const float base = torque_axis ? iq_a : id_a;
        const float room = fmaxf(0, sqrtf(fmaxf(0, limit * limit - other * other)) - fabsf(base));
        const float sound_a = high_frequency_injection_step(&realtime->sound, &ref->sound,
            sample_frame->now_us, room);
        if (torque_axis) iq_a += sound_a;
        else id_a += sound_a;
        realtime->sample.sound_amplitude_a = realtime->sound.output_amplitude_a;
        realtime->sample.sound_available_a = room;
    }
