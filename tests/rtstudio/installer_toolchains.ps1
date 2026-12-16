#Requires -Version 5.1
# Exercise the real manifest generator without installing drivers or running Setup.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $repo 'scripts/packaging/installer_toolchains.ps1')

$required = @(
    'arm-gcc/bin/arm-none-eabi-gcc.exe', 'arm-gcc/share/doc/gcc/Copying.html',
    'arm-gcc/libexec/gcc/arm-none-eabi/15/lto1.exe', 'armclang/lib/armlib/c_w.l',
    'armclang/include/stdlib.h', 'armclang/lib/libcxx/LICENSE.txt',
    'hpm-riscv/riscv32-unknown-elf/lib/rv32imafdc_zicsr/ilp32d/libc_nano.a',
    'future-tool/bin/example.exe'
)
$optional = @(
    'arm-gcc/arm-none-eabi/include/c++/15/iostream', 'arm-gcc/share/doc/gcc/index.html',
    'arm-gcc/bin/arm-none-eabi-gfortran.exe', 'arm-gcc/libexec/gcc/arm-none-eabi/15/cc1plus.exe',
    'armclang/lib/libcxx/c++.a', 'armclang/include/libcxx/string',
    'hpm-riscv/riscv32-unknown-elf/lib/libstdc++.a'
)
$parent = (New-Item -ItemType Directory -Path (Join-Path $repo 'target/package') -Force).FullName
$leaf = 'test-toolchains-' + [guid]::NewGuid().ToString('N')
$folder = (New-Item -ItemType Directory -Path (Join-Path $parent $leaf)).FullName
try {
    $payload = Join-Path $folder 'stage'
    $runtime = (New-Item -ItemType Directory -Path (Join-Path $payload 'runtime') -Force).FullName
    $files = foreach ($relative in ($optional + $required)) {
        @{ path = "runtime/toolchains/$relative"; size = 1024; sha256 = 'a' * 64 }
    }
    $inventory = Join-Path $runtime 'build-files.json'
    $files | ConvertTo-Json | Set-Content -LiteralPath $inventory -Encoding UTF8
    $hash = (Get-FileHash -LiteralPath $inventory -Algorithm SHA256).Hash
    @{ file_manifest_sha256 = $hash } | ConvertTo-Json |
        Set-Content -LiteralPath (Join-Path $runtime 'build-environment.json') -Encoding UTF8
    $list = New-InstallerToolchainList $payload
    $lines = Get-Content -LiteralPath $list -Encoding UTF8
    $toolFiles = @($lines | Where-Object { $_.Contains('\runtime\toolchains\') })
    if ($toolFiles.Count -ne $files.Count) { throw 'Installer dropped or duplicated compiler files' }
    foreach ($path in $required + $optional) {
        $entry = @($toolFiles | Where-Object { $_.Contains($path.Replace('/', '\') + '"') })
        if ($entry.Count -ne 1 -or $entry[0].Contains('Tasks: toolchainextras') -ne ($path -in $optional)) {
            throw "Incorrect installation group for $path"
        }
    }
    $boundary = @($lines | Select-String 'solidbreak')
    if ($boundary.Count -ne 1 -or $boundary[0].LineNumber -ne ($required.Count + 3)) {
        throw 'Expected one separate stream after the default files and manifests'
    }
    $setup = Split-Path -Parent $list
    $fast = Join-Path $setup 'build-files.json'
    $manifest = Get-Content -LiteralPath (Join-Path $setup 'build-environment.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $actual = Get-Content -LiteralPath $fast -Raw -Encoding UTF8 | ConvertFrom-Json
    if ((Compare-Object $required ($actual.path -replace '^runtime/toolchains/', '')) -or
        (Get-FileHash -LiteralPath $fast -Algorithm SHA256).Hash -ne $manifest.file_manifest_sha256 -or
        (Get-FileHash -LiteralPath $inventory -Algorithm SHA256).Hash -ne $hash) {
        throw 'Toolchain inventory or digest mismatch'
    }
    Write-Output 'PASS toolchain selection, stream boundary and manifest hashes'
} finally {
    $actualPath = (Resolve-Path -LiteralPath $folder).Path
    if ((Split-Path -Parent $actualPath) -eq $parent -and (Split-Path -Leaf $actualPath) -eq $leaf) {
        Remove-Item -LiteralPath $actualPath -Recurse -Force
    }
}
