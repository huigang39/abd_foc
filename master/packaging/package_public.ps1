#Requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-[a-zA-Z0-9.-]+)?$')][string]$Version,
    [string]$SigningKey = "$env:USERPROFILE\.abd-foc-release\ABD-FOC-Releases.pk8",
    [string]$Iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
    [switch]$UseStagedBinaries,
    [switch]$Ci,
    [switch]$SkipTests
)
$ErrorActionPreference = 'Stop'
$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Push-Location $repoRoot
try {
    $target = 'target/release-windows'
    $bins = Join-Path $target 'x86_64-pc-windows-msvc/release'
    if ($UseStagedBinaries) {
        $bins = "target/public-bins/$Version"
    } else {
        $prevReleaseVersion = $env:RTSTUDIO_RELEASE_VERSION
        $prevRustflags = $env:CARGO_ENCODED_RUSTFLAGS
        $prevStrip = $env:CARGO_PROFILE_RELEASE_STRIP
        $prevCodegen = $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS
        $prevOpt = $env:CARGO_PROFILE_RELEASE_OPT_LEVEL
        try {
            $env:RTSTUDIO_RELEASE_VERSION = $Version
            $env:CARGO_ENCODED_RUSTFLAGS = @('-C','target-feature=+crt-static','--remap-path-prefix',"$repoRoot=.",'--remap-path-prefix',"$env:USERPROFILE=/build/user") -join [char]31
            $env:CARGO_PROFILE_RELEASE_STRIP = 'debuginfo'
            $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
            $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = '2'
            cargo build --locked --release --target x86_64-pc-windows-msvc --target-dir $target --workspace --bins
            if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
        } finally {
            $env:RTSTUDIO_RELEASE_VERSION = $prevReleaseVersion
            $env:CARGO_ENCODED_RUSTFLAGS = $prevRustflags
            $env:CARGO_PROFILE_RELEASE_STRIP = $prevStrip
            $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $prevCodegen
            $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = $prevOpt
        }
    }
    if (-not $SkipTests) {
        $testArgs = @((Join-Path $repoRoot 'test/run.py'), '--bin-dir', (Resolve-Path $bins).Path)
        if ($Ci) { $testArgs += '--ci' }
        python -X utf8 @testArgs
        if ($LASTEXITCODE -ne 0) { throw "Pre-release tests failed ($LASTEXITCODE)." }
    }
    $publisher = Join-Path $bins 'rt-publish.exe'
    $repo = 'huigang39/ABD-FOC-Releases'
    $public = & $publisher public $SigningKey
    if ($LASTEXITCODE -ne 0 -or $public -cne 'vzlkhBXHBeLcP4NO4IhDrWLUwMcYMvWChoBbG9ePqCk=') { throw 'Unexpected publisher key' }
    $payload = (New-Item -ItemType Directory -Path "target/public-payload/$Version-$([guid]::NewGuid().ToString('N').Substring(0,8))").FullName
    $out = (New-Item -ItemType Directory -Path "dist/ABD-FOC/v$Version" -Force).FullName
    foreach ($exe in 'rtstudio','rtlink','rtcode','rtscope') {
        Copy-Item -LiteralPath (Join-Path $bins "$exe.exe") -Destination $payload
    }
    $reported = & (Join-Path $payload 'rtstudio.exe') --version --json | Out-String | ConvertFrom-Json
    if ($reported.version -cne $Version) { throw 'Executable version mismatch' }
    foreach ($catalogRoot in 'master/m2_rtcode/catalog','master/shared/catalog') {
        $baseDir = Join-Path $repoRoot $catalogRoot
        foreach ($file in (Get-ChildItem -LiteralPath $baseDir -Recurse -File -Filter '*.json')) {
            $dest = Join-Path (Join-Path $payload 'catalog') ([IO.Path]::GetRelativePath($baseDir,$file.FullName))
            New-Item -ItemType Directory -Path (Split-Path -Parent $dest) -Force | Out-Null
            Copy-Item -LiteralPath $file.FullName -Destination $dest
        }
    }
    Copy-Item -LiteralPath (Join-Path $repoRoot 'master/workbench/ui.json') -Destination (Join-Path $payload 'catalog/ui.json') -Force
    $projectsRoot = Join-Path $repoRoot 'projects'
    foreach ($projDir in (Get-ChildItem -LiteralPath $projectsRoot -Directory)) {
        $projFile = Join-Path $projDir.FullName "$($projDir.Name).rtcode.json"
        if (Test-Path -LiteralPath $projFile) {
            $dest = Join-Path (Join-Path (Join-Path $payload 'catalog/projects') $projDir.Name) "$($projDir.Name).rtcode.json"
            New-Item -ItemType Directory -Path (Split-Path -Parent $dest) -Force | Out-Null
            Copy-Item -LiteralPath $projFile -Destination $dest
        }
    }
    python -X utf8 (Join-Path $PSScriptRoot 'public_components.py') $Version $out $publisher $SigningKey
    if ($LASTEXITCODE -ne 0) { throw 'Public component preparation failed' }
    Copy-Item -LiteralPath (Join-Path $out 'components.json') -Destination (Join-Path $payload 'catalog/components.json') -Force
    & $publisher pack $payload $out $repo $Version $SigningKey
    if ($LASTEXITCODE -ne 0) { throw 'Signing failed' }
    if (-not (Test-Path -LiteralPath $Iscc)) {
        $detectedIscc = @(
            (Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
            'C:\Program Files (x86)\Inno Setup 7\ISCC.exe',
            'C:\Program Files\Inno Setup 7\ISCC.exe',
            'C:\Program Files (x86)\Inno Setup 6\ISCC.exe',
            'C:\Program Files\Inno Setup 6\ISCC.exe',
            "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
        if (-not $detectedIscc) { throw "Inno Setup compiler ISCC.exe not found (checked '$Iscc' and standard paths)" }
        $Iscc = $detectedIscc
    }
    $numeric = ($Version -split '-')[0] + '.0'
    $stage = [IO.Directory]::CreateTempSubdirectory('abd-installer-').FullName
    $setup = "ABD-FOC-$Version-windows-x64-setup.exe"
    try {
        & $Iscc /Qp "/DAppVersion=$Version" "/DNumericVersion=$numeric" "/DPayloadDir=$payload" "/DDistDir=$stage" (Join-Path $PSScriptRoot 'rtstudio_public.iss')
        if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
        Move-Item -LiteralPath (Join-Path $stage $setup) -Destination (Join-Path $out $setup) -Force
    } finally {
        if (-not (Get-ChildItem -LiteralPath $stage -Force)) { Remove-Item -LiteralPath $stage }
    }
    $components = Get-Content -Raw -LiteralPath 'target/public-components/components-unsigned.json' | ConvertFrom-Json -AsHashtable
    $signed = Get-Content -Raw -LiteralPath (Join-Path $out 'app-update.json') | ConvertFrom-Json
    $update = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($signed.body)) | ConvertFrom-Json -AsHashtable
    if ($update.archive -cne "ABD-FOC-$Version-windows-x64.zip" -or $update.repository -cne $repo) {
        throw 'Unexpected signed application archive or repository'
    }
    $names = @($setup,$update.archive,'app-update.json','components.json')
    $names += @($components.components.Values | ForEach-Object { [IO.Path]::GetFileName(([uri]$_.url).AbsolutePath) })
    $hashes = foreach ($name in $names) {
        $digest = (Get-FileHash -LiteralPath (Join-Path $out $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$digest  $name"
    }
    $hashes | Set-Content -LiteralPath (Join-Path $out 'SHA256SUMS.txt') -Encoding ascii
    Write-Output $payload
    Write-Output $out
} finally {
    Pop-Location
}
