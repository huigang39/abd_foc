#!/bin/sh
set -eu
FOC_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$FOC_ROOT"
if [ -x "$FOC_ROOT/.tools/cargo/bin/cargo" ]; then
    export CARGO_HOME="$FOC_ROOT/.tools/cargo"
    export RUSTUP_HOME="$FOC_ROOT/.tools/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
exec cargo "$@"
