#include "actuator.h"
#include <assert.h>
#include <math.h>
#include <stdio.h>

static void expect_pair(const TorqueCalibration *table, float current, float torque) {
    float result;
    assert(actuator_current_to_effort(table, current, &result));
    assert(result == torque);
    assert(actuator_effort_to_current(table, torque, 100, &result));
    assert(result == current);
}

static void single_slope(void) {
    TorqueCalibration table = {0};
    expect_pair(&table, -4, -4);
    table = (TorqueCalibration){.count = 1, .current_a = {2}, .torque_nm = {6}};
    expect_pair(&table, -4, -12);
    table = (TorqueCalibration){.count = 2, .current_a = {0, 2}, .torque_nm = {0, 6}};
    expect_pair(&table, 4, 12);
    table = (TorqueCalibration){.count = 2, .current_a = {-2, 0}, .torque_nm = {-6, 0}};
    expect_pair(&table, 4, 12);
}

static void signed_segments(void) {
    TorqueCalibration table = {
        .count = 4, .current_a = {-8, -2, 4, 6}, .torque_nm = {-10, -4, 12, 16}};
    expect_pair(&table, 0, 0);
    expect_pair(&table, -1, -2);
    expect_pair(&table, 1, 3);
    expect_pair(&table, -5, -7);
    expect_pair(&table, 5, 14);
    float low, high, current;
    assert(actuator_effort_limits(&table, 7, &low, &high));
    assert(low == -9 && high == 16);
    assert(actuator_effort_to_current(&table, -40, 10, &current) && current == -8);
    assert(actuator_effort_to_current(&table, 40, 4, &current) && current == 4);
    table.count = 2;
    expect_pair(&table, -1, -2);
    expect_pair(&table, 1, 2);
    expect_pair(&table, 5, 7);
    assert(actuator_effort_limits(&table, 10, &low, &high));
    assert(low == -10 && high == 10);
}

static void full_table(void) {
    TorqueCalibration table = {.count = ACTUATOR_TORQUE_POINTS};
    for (unsigned i = 0; i < table.count; ++i) {
        table.current_a[i] = (float)(i + 1);
        table.torque_nm[i] = table.current_a[i] * table.current_a[i];
    }
    for (unsigned i = 0; i < table.count; ++i) {
        const float x = table.current_a[i];
        const float y = table.torque_nm[i];
        expect_pair(&table, x, y);
        expect_pair(&table, -x, -y);
        expect_pair(&table, x - 0.5f, y - x + 0.5f);
        expect_pair(&table, 0.5f - x, x - y - 0.5f);
    }
    float current;
    table.current_a[table.count - 1] = table.current_a[table.count - 2];
    assert(!actuator_effort_to_current(&table, 1, 10, &current) && current == 0);
    table.current_a[table.count - 1] = NAN;
    assert(!actuator_effort_to_current(&table, 1, 10, &current) && current == 0);
    ++table.count;
    assert(!actuator_torque_validate(&table));
}

int main(void) {
    single_slope();
    signed_segments();
    full_table();
    puts("Torque table interpolation checks passed");
    return 0;
}
