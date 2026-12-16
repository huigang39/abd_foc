#ifndef TEST_CALIBRATION_REVIEW_RUNTIME_PARAMETERS_H
#define TEST_CALIBRATION_REVIEW_RUNTIME_PARAMETERS_H

#include <stdlib.h>

static uint16_t runtime_parameter_index(uint32_t id) {
    (void)id;
    abort();
}

static float runtime_parameter_value(const DriveConfig *config, uint32_t id) {
    (void)config;
    (void)id;
    abort();
}

static void runtime_parameter_assign(DriveConfig *config, uint32_t id, float value) {
    (void)config;
    (void)id;
    (void)value;
    abort();
}

static void runtime_parameter_init(Parameters *parameters, const DriveConfig *limits) {
    (void)parameters;
    (void)limits;
    abort();
}

#endif
