#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
output="target/drive-tests"
mkdir -p "$output/include"
includes=(-iquote "$output/include")
while IFS= read -r flag; do includes+=("$flag"); done < <(python3 tests/firmware/library_sources.py includes)
sources=()
while IFS= read -r source; do sources+=("$source"); done < <(python3 tests/firmware/library_sources.py sources 0)
printf '#define ABD_ENABLE_SPEED 0\n' > "$output/include/features.h"
for test in calibration calibration_faults protection_policy fault_detection temperature_faults host_telemetry ethercat_telemetry; do
    "${CC:-cc}" -std=c11 -Wall -Wextra -Werror "${includes[@]}" "tests/firmware/$test.c" \
        "${sources[@]}" -lm -o "$output/$test"
    "$output/$test"
done
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -DABD_ENABLE_CALIBRATION_BACKUP=0 "${includes[@]}" \
    tests/firmware/hpm_host_capabilities.c "${sources[@]}" -lm -o "$output/hpm_host_capabilities"
"$output/hpm_host_capabilities"
"${CC:-cc}" -std=c11 -Wall -Wextra -Werror -Icodebase/hardware/drivers/encoder \
    -Icodebase/hardware/platform -Icodebase/hardware/platform/stm32h745 tests/firmware/encoder_transport.c \
    codebase/hardware/drivers/encoder/encoder.c -lm -o "$output/encoder_transport"
"$output/encoder_transport"
printf '#define ABD_ENABLE_SPEED 1\n' > "$output/include/features.h"
sources=()
while IFS= read -r source; do sources+=("$source"); done < <(python3 tests/firmware/library_sources.py sources 1)
for test in calibration_faults background_tasks; do
    "${CC:-cc}" -std=c11 -Wall -Wextra -Werror "${includes[@]}" "tests/firmware/$test.c" \
        "${sources[@]}" -lm -o "$output/$test-speed"
    "$output/$test-speed"
done
