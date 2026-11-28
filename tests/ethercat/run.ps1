param([string]$Compiler = 'clang')
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
Push-Location $repo
try {
    $output = 'target/ethercat-tests'
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    $soem = 'crates/rtlink/vendor/soem'
    $flags = @('-std=c11', '-DWIN32', '-Werror', '-Wno-nonportable-include-path', '-Wno-deprecated-non-prototype', '-Wno-visibility', "-I$soem/soem", "-I$soem/osal", "-I$soem/osal/win32", "-I$soem/oshw/win32", "-I$soem/oshw/win32/wpcap/Include")
    & $Compiler @flags tests/ethercat/receive_deadline.c "$soem/oshw/win32/nicdrv.c" -lws2_32 -lwinmm -o "$output/receive_deadline.exe"
    if ($LASTEXITCODE -ne 0) { throw 'EtherCAT receive test compilation failed' }
    & "$output/receive_deadline.exe"
    if ($LASTEXITCODE -ne 0) { throw 'EtherCAT receive test failed' }
    & $Compiler @flags tests/ethercat/npcap_errors.c -lws2_32 -o "$output/npcap_errors.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Npcap error test compilation failed' }
    & "$output/npcap_errors.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Npcap error test failed' }
} finally {
    Pop-Location
}
