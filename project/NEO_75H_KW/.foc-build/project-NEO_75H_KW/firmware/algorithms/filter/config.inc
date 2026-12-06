    .torque.velocity_cutoff_hz = 100.0f,
    .torque.tracking_filter_configured = true,
    .torque.filter = {
        .cutoff_hz = 100.0f,
        .tracking_q = 2.0f,
        .motor_orders = {2.0f, 4.0f, 6.0f, 8.0f, 10.0f, 0.0f, 0.0f, 0.0f},
    },
    .motor_temperature_filter_us = 198944,
    .inverter_temperature_filter_us = 198944,
