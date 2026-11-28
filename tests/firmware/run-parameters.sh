#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
output="target/parameter-tests"
mkdir -p "$output/include"
includes=(-iquote "$output/include")
while IFS= read -r flag; do includes+=("$flag"); done < <(python3 tests/firmware/library_sources.py includes)
flags=(-std=c11 -Wall -Wextra -Werror -O1 -g)
"${CC:-cc}" "${flags[@]}" "${includes[@]}" tests/firmware/parameter_store.c \
    codebase/application/parameters/parameter_store.c -o "$output/store"
"$output/store"
for speed in 0 1; do
    printf '#define ABD_ENABLE_SPEED %s\n' "$speed" > "$output/include/features.h"
    sources=(tests/firmware/parameters.c codebase/application/parameters/parameters.c
        codebase/application/parameters/parameter_store.c codebase/algorithms/current/current.c codebase/algorithms/compensator/angle_delay.c)
    if [[ "$speed" == 1 ]]; then
        sources+=(codebase/algorithms/observer/observer.c codebase/application/control/speed.c)
    fi
    "${CC:-cc}" "${flags[@]}" "${includes[@]}" "${sources[@]}" -lm -o "$output/parameters-$speed"
    "$output/parameters-$speed"
done
"$output/parameters-1" write-new "$output/compatibility.flash"
"$output/parameters-0" edit-old "$output/compatibility.flash"
"$output/parameters-1" read-new "$output/compatibility.flash"
