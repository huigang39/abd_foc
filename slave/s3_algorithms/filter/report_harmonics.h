#ifndef REPORT_HARMONICS_H
#define REPORT_HARMONICS_H

#include <stdbool.h>

typedef struct {
    float weight[4], slow_nm;
    bool ready;
} ReportHarmonics;

float report_harmonics_step(ReportHarmonics *state,
                            float phase,
                            float motor_velocity,
                            float sample_dt,
                            float reported_raw_nm);

#endif
