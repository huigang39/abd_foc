#include "drive.h"

const DriveConfig project_config = {
#include "../../hardware/actuator/config.inc"
#include "../../algorithms/compensator/config.inc"
#include "../../algorithms/current_loop/config.inc"
#include "../../algorithms/filter/config.inc"
#include "../../algorithms/modulation/config.inc"
#include "../../algorithms/observer/config.inc"
#include "../../application/calibration/config.inc"
#include "../../application/control_loop/config.inc"
#include "../../application/fault/config.inc"
#include "../../application/parameters/config.inc"
#include "../../application/scheduler/config.inc"
#include "../../application/state_machine/config.inc"
#include "../../hardware/board/config.inc"
};
