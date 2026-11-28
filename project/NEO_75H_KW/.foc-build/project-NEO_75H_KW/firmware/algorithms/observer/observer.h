#ifndef OBSERVER_H
#define OBSERVER_H

#include <stdbool.h>
#include <stdint.h>

#include "angle_tracker.h"

typedef struct {
    float bandwidth_hz;
    float max_sample_interval_s;
    int8_t direction;
} ObserverConfig;

typedef struct {

    float angle_rad;

    float dt_s;
    bool valid;
} ObserverInput;

typedef struct {

    float angle_rad;

    float velocity_rad_s;

    bool valid;
    bool initialized;
} ObserverOutput;

typedef struct {
    ObserverConfig config;
    float pole_rad_s;
    float phase_rad;
    float velocity_rad_s;
    float elapsed_since_valid_s;
    bool configured;
    bool initialized;
} ObserverState;

bool observer_init(ObserverState *state, const ObserverConfig *config);

void observer_reset(ObserverState *state);
ObserverOutput observer_update(ObserverState *state, ObserverInput input);

typedef struct {
    float a;
    float b;
} Ab;

typedef enum { OBSERVER_MODEL_SMO = 0, OBSERVER_MODEL_FLUX = 1 } ObserverModel;

typedef enum { OBSERVER_EXTRACTION_PLL = 0, OBSERVER_EXTRACTION_ATAN2 = 1 } ObserverExtraction;

typedef struct {
    float rs;
    float ld;
    float lq;
    float psi_f;
} ObserverMotor;

#define OBSERVER_FLUX_MIN_MAGNITUDE 1.0e-6f

typedef struct {
    float bandwidth_hz;
    float damping;
    float speed_filter_hz;
} PllConfig;

typedef struct {
    float theta, omega, lpf_omega;
    float kp, ki, ki_out;
    float theta_err, prev_theta, ffd_omega, lpf_ffd_omega;
    float fs, inverse_fs, ki_ts;
    float lpf_alpha, lpf_beta, ffd_lpf_alpha, ffd_lpf_beta;
} PllState;

bool pll_init(PllState *state, const PllConfig *config, float fs);
void pll_reset(PllState *state);
void pll_step_ab(PllState *state, Ab signal);
void pll_step_theta_err(PllState *state, float theta_err);
void pll_step_theta(PllState *state, float theta);

typedef struct {
    float fs;
    ObserverMotor motor;
    float gain;
    float boundary;
    float emf_filter_hz;
    ObserverExtraction extraction;
    PllConfig pll;
    float speed_filter_hz;
    float valid_time_s;
    float signal_floor;
} SmoConfig;

typedef struct {
    float elec_theta;
    float elec_omega;
    bool valid;
} SmoOutput;

typedef struct {
    SmoConfig config;
    float est_i_a, est_i_b;
    float emf_a, emf_b;
    float emf_lpf_a, emf_lpf_b;
    float emf_lpf_alpha, emf_lpf_beta;
    PllState pll;
    AngleTrackerState angle;
    float above_floor_s;
    float elec_theta, elec_omega;
    bool valid;
    bool configured;
} SmoState;

bool smo_validate_config(const SmoConfig *config);
bool smo_init(SmoState *state, const SmoConfig *config);
void smo_reset(SmoState *state);
bool smo_step(SmoState *state, Ab current, Ab voltage, SmoOutput *out);

typedef struct {
    float fs;
    ObserverMotor motor;
    float drift_cutoff_hz;
    ObserverExtraction extraction;
    PllConfig pll;
    float speed_filter_hz;
    float valid_time_s;
    float signal_floor;
} FluxConfig;

typedef struct {
    Ab stator_flux;
    Ab rotor_flux;
    float flux;
    float elec_theta;
    float elec_omega;
    bool valid;
} FluxOutput;

typedef struct {
    FluxConfig config;
    Ab stator_flux;
    Ab rotor_flux;
    float flux;
    float target_flux;
    float drift_wc;
    PllState pll;
    AngleTrackerState angle;
    float above_floor_s;
    float elec_theta, elec_omega;
    bool valid;
    bool configured;
} FluxState;

bool flux_validate_config(const FluxConfig *config);
bool flux_init(FluxState *state, const FluxConfig *config);
void flux_reset(FluxState *state);
bool flux_step(FluxState *state, Ab current, Ab voltage, FluxOutput *out);

typedef union {
    SmoState smo;
    FluxState flux;
} ObserverCore;

typedef struct {
    float elec_theta;
    float elec_omega;
    bool valid;
} ObserverEstimate;

typedef struct {
    ObserverModel model;
    bool (*init)(ObserverCore *core, const SmoConfig *smo, const FluxConfig *flux);
    void (*reset)(ObserverCore *core);
    bool (*step)(ObserverCore *core, Ab current, Ab voltage, ObserverEstimate *out);
} ObserverDriver;

extern const ObserverDriver smo_driver;
extern const ObserverDriver flux_driver;

#endif
