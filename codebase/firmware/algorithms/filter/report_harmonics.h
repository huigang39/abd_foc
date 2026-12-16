#ifndef ABD_ALGORITHMS_FILTER_REPORT_HARMONICS_H
#define ABD_ALGORITHMS_FILTER_REPORT_HARMONICS_H

#include <stdbool.h>

typedef struct {
    float weight[4], slow_nm;
    bool ready;
} ReportHarmonics;

float report_harmonics_step(ReportHarmonics *state,
                            float phase,
                            float motor_speed,
                            float sample_dt,
                            float reported_raw_nm);

#endif
