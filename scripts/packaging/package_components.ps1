#Requires -Version 5.1
[CmdletBinding()]
param(
    [ValidateSet('codebase', 'stm32h7', 'hpm5e', 'psc3', 'ethercat-ssc')]
    [string[]]$Components = @('codebase'),
    [string]$OutputDirectory,
    [string]$BundleDirectory,
    [uri]$DownloadBaseUrl,
    [string]$PreviousManifest,
    [ValidatePattern('^[A-Za-z0-9][A-Za-z0-9._-]*$')]
    [string]$Version,
    [string]$Stm32SdkDirectory,
    [string]$HpmSdkDirectory,
    [string]$Psc3SdkDirectory,
    [string]$EthercatSscDirectory
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $PSScriptRoot 'package_build_environment.ps1')
. (Join-Path $PSScriptRoot 'windows_portable.ps1')
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $repoRoot 'dist' }
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null

function Get-ComponentVersion([string]$Id, [string]$Folder, [string]$Hash) {
    $metadataFile = switch ($Id) {
        'stm32h7' { 'package.xml' }
        'hpm5e' { 'VERSION' }
        'psc3' { 'manifest.json' }
        'ethercat-ssc' { 'ecat_def.h' }
    }
    $file = Join-Path $Folder $metadataFile
    if (Test-Path -LiteralPath $file -PathType Leaf) {
        $metadata = Get-Content -LiteralPath $file -Raw -Encoding UTF8
        switch ($Id) {
            'stm32h7' {
                if ($metadata -match 'Release="FW\.H7\.(\d+\.\d+\.\d+)"') { return $Matches[1] }
            }
            'hpm5e' {
                if ($metadata -match '(?s)VERSION_MAJOR\s*=\s*(\d+).*?VERSION_MINOR\s*=\s*(\d+).*?PATCHLEVEL\s*=\s*(\d+)') {
                    return "$($Matches[1]).$($Matches[2]).$($Matches[3])"
                }
            }
            'psc3' {
                if ($metadata -match '"source"\s*:\s*"[^"]*_V(\d+(?:\.\d+)+)"') { return $Matches[1] }
            }
            'ethercat-ssc' {
                if ($metadata -match 'SSC version\s*:\s*(\d+(?:\.\d+)+)') { return $Matches[1] }
            }
        }
    }
    return $Hash.Substring(0, 10)
}

function Copy-Component([string]$Id, [string]$Destination) {
    $required = @()
    switch ($Id) {
        'codebase' {
            $source = Join-Path $repoRoot 'codebase'
            $library = Get-Content -LiteralPath (Join-Path $source 'library.json') -Raw -Encoding UTF8 | ConvertFrom-Json
            foreach ($file in $library.files) {
                if (-not (Test-Path -LiteralPath (Join-Path $source $file.path) -PathType Leaf)) {
                    throw "Missing source file: $($file.path)"
                }
            }
        }
        'stm32h7' {
            $cubeRoots = @(Get-ChildItem -LiteralPath (Join-Path $env:USERPROFILE 'STM32Cube/Repository') -Directory -Filter 'STM32Cube_FW_H7_V*' -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -ExpandProperty FullName)
            $source = Find-BuildDependency $Stm32SdkDirectory (@(
                (Join-Path $repoRoot 'runtime/sdks/stm32h7'), $env:STM32CUBE_H7, (Join-Path $repoRoot '.tools/stm32h7-sdk')
            ) + $cubeRoots) 'Drivers/STM32H7xx_HAL_Driver/Inc/stm32h7xx_hal.h' 'STM32CubeH7 SDK'
            foreach ($folder in @('CMSIS', 'STM32H7xx_HAL_Driver')) {
                Copy-BuildTree (Join-Path $source "Drivers/$folder") (Join-Path $Destination "Drivers/$folder")
            }
            Get-ChildItem -LiteralPath $source -File | Where-Object { $_.Name -match 'LICENSE|NOTICE|COPYING|Release_Notes|package.xml' } | ForEach-Object {
                Copy-Item -LiteralPath $_.FullName -Destination $Destination
            }
            foreach ($relative in @('Include/core_cm7.h', 'Device/ST/STM32H7xx/Source/Templates/gcc/startup_stm32h745xx.s',
                    'Device/ST/STM32H7xx/Source/Templates/arm/startup_stm32h745xx.s', 'Device/ST/STM32H7xx/Source/Templates/system_stm32h7xx.c')) {
                if (-not (Test-Path -LiteralPath (Join-Path $Destination "Drivers/CMSIS/$relative") -PathType Leaf)) {
                    throw "Incomplete STM32CubeH7 SDK: $relative"
                }
            }
            return
        }
        'hpm5e' {
            $source = Find-BuildDependency $HpmSdkDirectory @(
                (Join-Path $repoRoot 'runtime/sdks/hpm5e'), (Join-Path $repoRoot 'runtime/sdks/hpm'),
                $env:HPM_SDK_BASE, (Join-Path $repoRoot '.tools/hpm-sdk')
            ) 'soc/HPM5E00/HPM5E3Y/hpm_soc.h' 'HPM SDK'
            $required = @('soc/HPM5E00/HPM5E31/toolchains/gcc/start.S', 'drivers/inc/hpm_adc16_drv.h')
        }
        'psc3' {
            $source = Find-BuildDependency $Psc3SdkDirectory @(
                $env:PSC3_SDK_ROOT, (Join-Path $repoRoot 'vendor/psc3')
            ) 'PSC3_GaN/bsps/TARGET_APP_KIT_PSC3M5_EVK/system_psc3.c' 'PSC3 SDK'
            $recipe = (Get-Content -LiteralPath (Join-Path $repoRoot 'catalog/platforms/psc3.json') -Encoding UTF8 -Raw | ConvertFrom-Json).build
            $required = @($recipe.sdkSources) + @($recipe.sdkIncludeDirs)
        }
        'ethercat-ssc' {
            $source = Find-BuildDependency $EthercatSscDirectory @(
                (Join-Path $repoRoot 'runtime/sdks/ethercat-ssc'), $env:ABD_SSC_ROOT,
                (Join-Path $repoRoot '.workbench-local/dependencies/ssc-5.13'), (Join-Path $repoRoot '.tools/ethercat-ssc')
            ) 'ecat_def.h' 'EtherCAT SSC'
            $required = @('ecatslv.c')
        }
    }
    foreach ($path in $required) {
        if (-not (Test-Path -LiteralPath (Join-Path $source $path))) { throw "Incomplete $Id package, missing $path" }
    }
    Copy-BuildTree $source $Destination
}

$parent = (New-Item -ItemType Directory -Path (Join-Path $repoRoot 'target/package') -Force).FullName
$leaf = 'components-' + [guid]::NewGuid().ToString('N')
$stage = (New-Item -ItemType Directory -Path (Join-Path $parent $leaf)).FullName
$index = [ordered]@{}
if ($DownloadBaseUrl) {
    if (-not $DownloadBaseUrl.IsAbsoluteUri -or $DownloadBaseUrl.Scheme -ne 'https' -or
        $DownloadBaseUrl.UserInfo -or $DownloadBaseUrl.Query -or $DownloadBaseUrl.Fragment) {
        throw 'DownloadBaseUrl must be an absolute HTTPS directory URL.'
    }
    $DownloadBaseUrl = [Uri]($DownloadBaseUrl.AbsoluteUri.TrimEnd('/') + '/')
}
if ($PreviousManifest) {
    if (-not $DownloadBaseUrl -or $BundleDirectory) {
        throw 'PreviousManifest is only for a standalone update with DownloadBaseUrl.'
    }
    $previous = Get-Content -LiteralPath $PreviousManifest -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($previous.schema_version -ne 1) { throw 'Unknown component manifest version.' }
    foreach ($entry in $previous.components.PSObject.Properties) {
        $index[$entry.Name] = $entry.Value
    }
}
try {
    foreach ($id in ($Components | Sort-Object -Unique)) {
        $id = $id.ToLowerInvariant()
        $payload = Join-Path $stage $id
        Copy-Component $id $payload
        $name = if ($id -eq 'codebase') { 'ABD-FOC-Codebase' } else { "ABD-FOC-SDK-$id" }
        $tag = $Version
        if (-not $tag -and $id -eq 'codebase') {
            $tag = (Get-Content -LiteralPath (Join-Path $payload 'library.json') -Raw -Encoding UTF8 | ConvertFrom-Json).version
            if ($tag -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]*$') { throw 'Invalid codebase version.' }
        }
        if ($tag) { $name += "-$tag" }
        # The client compares ZIP hashes. A new staging timestamp must not create a false update.
        $stamp = [DateTime]::new(2000, 1, 1, 0, 0, 0, [DateTimeKind]::Local)
        Get-ChildItem -LiteralPath $payload -Recurse -Force | ForEach-Object { $_.LastWriteTime = $stamp }
        [IO.Directory]::SetLastWriteTime($payload, $stamp)
        Write-PackageArchive $payload $OutputDirectory "$name.zip"
        $asset = Get-Item -LiteralPath (Join-Path $OutputDirectory "$name.zip")
        $sha = (Get-FileHash -LiteralPath $asset.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        $index[$id] = [ordered]@{
            version = if ($tag) { $tag } else { Get-ComponentVersion $id $payload $sha }
            sha256 = $sha
            size = $asset.Length
        }
        if ($DownloadBaseUrl) {
            $index[$id].url = [Uri]::new($DownloadBaseUrl, $asset.Name).AbsoluteUri
        }
        if ($BundleDirectory) {
            $relative = if ($id -eq 'codebase') { $id } else { "runtime/sdks/$id" }
            Copy-BuildTree $payload (Join-Path $BundleDirectory $relative)
        }
    }
    if ($BundleDirectory) {
        [IO.File]::WriteAllText((Join-Path $BundleDirectory 'components-installed.json'), ($index | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
    }
    if ($DownloadBaseUrl) {
        $doc = [ordered]@{ schema_version = 1; components = $index }
        [IO.File]::WriteAllText((Join-Path $OutputDirectory 'components.json'), ($doc | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
    }
} finally {
    $actual = (Resolve-Path -LiteralPath $stage).Path
    if ((Split-Path -Parent $actual) -eq $parent -and (Split-Path -Leaf $actual) -eq $leaf) {
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
