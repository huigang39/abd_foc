# Current-project FOC source

This source was generated only from the supplied project and the firmware source library. A board adapter is still required; this is not a flashable firmware image.

Call drive_current_step from the phase-current ADC interrupt. Run communication, diagnostics, calibration and outer control from the background scheduler at their configured periods. Publish setpoints through double buffering and copy feedback within a short critical section. Motor encoder direction is established by calibration. The board adapter must normalize output_angle_rad before setting output_valid.

All selected control units must execute on one core. The generated build-manifest.json lists every source and required include directory.
