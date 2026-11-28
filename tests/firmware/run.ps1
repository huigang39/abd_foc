param([string]$Compiler = 'gcc')
$ErrorActionPreference = 'Stop'
$root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
Push-Location $root
try {
    $output = 'target/firmware-tests'
    New-Item -ItemType Directory -Path "$output/include" -Force | Out-Null
    $files = (Get-Content codebase/library.json -Raw | ConvertFrom-Json).files
    $includes = @("-I$output/include") + @($files | ForEach-Object {
        '-Icodebase/' + (Split-Path $_.path -Parent)
    } | Sort-Object -Unique)
    foreach ($speed in @(0, 1)) {
        "#define ABD_ENABLE_SPEED $speed" | Set-Content "$output/include/features.h"
        $sources = @($files | Where-Object {
            $_.path.EndsWith('.c') -and
            ((!$_.feature) -or ($_.feature -eq 'speed' -and $speed -eq 1) -or
             $_.path -eq 'application/communication/host.c') -and
            ((!$_.vendor) -or $_.vendor -eq 'svpwm')
        } | ForEach-Object { 'codebase/' + $_.path })
        $tests = if ($speed) { @('calibration_faults', 'background_tasks') } else {
            @('calibration', 'calibration_faults', 'protection_policy', 'fault_detection',
              'temperature_faults', 'host_telemetry', 'ethercat_telemetry')
        }
        if ($speed -eq 0) {
            & $Compiler -std=c11 -Wall -Wextra -Werror -DABD_ENABLE_CALIBRATION_BACKUP=0 @includes tests/firmware/hpm_host_capabilities.c @sources -lm -o "$output/hpm_host_capabilities.exe"
            if ($LASTEXITCODE -ne 0) { throw 'HPM host test compilation failed' }
            & "$output/hpm_host_capabilities.exe"
            if ($LASTEXITCODE -ne 0) { throw 'HPM host test failed' }
        }
        foreach ($test in $tests) {
            & $Compiler -std=c11 -Wall -Wextra -Werror @includes "tests/firmware/$test.c" @sources -lm -o "$output/$test-$speed.exe"
            if ($LASTEXITCODE -ne 0) { throw "$test compilation failed" }
            & "$output/$test-$speed.exe"
            if ($LASTEXITCODE -ne 0) { throw "$test failed" }
        }
    }
    & $Compiler -std=c11 -Wall -Wextra -Werror -Icodebase/hardware/drivers/encoder -Icodebase/hardware/platform -Icodebase/hardware/platform/stm32h745 tests/firmware/encoder_transport.c codebase/hardware/drivers/encoder/encoder.c -o "$output/encoder_transport.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Encoder test compilation failed' }
    & "$output/encoder_transport.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Encoder transport test failed' }
} finally {
    Pop-Location
}
