# Current-project FOC source

This source was generated only from the supplied project and the firmware source library. A board adapter is still required; this is not a flashable firmware image.

Call drive_step once per simultaneous ADC phase-current frame, with measured monotonic microseconds. Motor encoder direction is established by the explicit calibration procedure. The board adapter must normalize output_angle_rad to the same positive mechanical output-axis direction as speed commands before setting output_valid. No previous board wiring, offsets, motor parameters, or calibration are assumed.

All selected control units must execute on one core. The generated build-manifest.json lists every source and required include directory.
