    /* Both axes stop commutation while the driver queries the failure reason. */
    const uint32_t stage = (frame->encoder_calibration_progress >> 16) & 0xffu;
    if (config->encoder_calibration_observer && stage != 0x36u && stage != 0x3fu &&
        !sensorless_calibration_step(state, elapsed_us)) {
        state->calibrating = false;
        state->encoder_calibration_ready = false;
        drive_state_disable(state, out);
        fault_trip(state, FAULT_CALIBRATION, out);
        return;
    }
