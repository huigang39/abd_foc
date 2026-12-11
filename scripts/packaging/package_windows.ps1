#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$IsccPath,
    [string]$OutputDirectory,
    [string]$BuildDirectory,
    [string]$JLinkDirectory,
    [string]$ArmCompilerDirectory,
    [string]$GnuArmDirectory,
    [string]$RiscVDirectory,
    [string]$Stm32SdkDirectory,
    [string]$HpmSdkDirectory,
    [string]$EthercatSscDirectory,
    [Parameter(Mandatory = $true)]
    [string]$NpcapInstallerPath,
    [ValidateSet('interactive', 'oem')]
    [string]$NpcapInstallMode = 'interactive',
    [ValidateRange(1, 64)]
    [int]$Jobs = 3,
    [string]$UpdateUrl = 'https://github.com/huigang39/abd_foc/releases/latest/download/latest.json',
    [string]$DownloadBaseUrl,
    [string]$ReleaseNotesFile
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if ($env:OS -ne 'Windows_NT') {
    throw 'Run this script on Windows with Rust MSVC and Inno Setup 7 installed.'
}
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $PSScriptRoot 'package_build_environment.ps1')
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $repoRoot 'dist' }
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
if (-not $BuildDirectory) { $BuildDirectory = Join-Path $repoRoot 'target/package-build' }
$BuildDirectory = [IO.Path]::GetFullPath($BuildDirectory)
$NpcapInstallerPath = (Resolve-Path -LiteralPath $NpcapInstallerPath).Path
$npcapSignature = Get-AuthenticodeSignature -LiteralPath $NpcapInstallerPath
if ($npcapSignature.Status -ne 'Valid' -or $npcapSignature.SignerCertificate.Subject -notmatch 'Nmap Software') {
    throw 'NpcapInstallerPath must point to a signed Nmap Npcap installer.'
}
if ($NpcapInstallMode -eq 'oem' -and (Get-FileHash -LiteralPath $NpcapInstallerPath -Algorithm SHA256).Hash -eq '682B57E1C05EF375931975C9D6DED40888F4BFDF9F4B11571E654F962F1199B6') {
    throw 'This is the public Npcap 1.90 installer. Use interactive mode or supply the OEM installer.'
}
if (-not $JLinkDirectory) {
    $jlinkCommand = Get-Command JLink.exe -ErrorAction SilentlyContinue
    if ($jlinkCommand) { $JLinkDirectory = Split-Path -Parent $jlinkCommand.Source }
}
if (-not $JLinkDirectory) {
    $jlinkCandidates = foreach ($base in @($env:ProgramFiles, ${env:ProgramFiles(x86)})) {
        if ($base) { Get-ChildItem -LiteralPath (Join-Path $base 'SEGGER') -Directory -Filter 'JLink*' -ErrorAction SilentlyContinue }
    }
    $JLinkDirectory = $jlinkCandidates | Sort-Object Name -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (-not $JLinkDirectory) { throw 'Pass -JLinkDirectory with the J-Link runtime and USB drivers.' }
$JLinkDirectory = (Resolve-Path -LiteralPath $JLinkDirectory).Path
$sourceUri = [Uri]$UpdateUrl
if (-not $sourceUri.IsAbsoluteUri -or $sourceUri.Scheme -ne 'https' -or $sourceUri.UserInfo -or $sourceUri.Fragment) {
    throw 'UpdateUrl must be an absolute HTTPS URL without credentials or a fragment.'
}
$releaseNotes = ''
if ($ReleaseNotesFile) { $releaseNotes = Get-Content -LiteralPath $ReleaseNotesFile -Raw -Encoding UTF8 }
if ($releaseNotes.Length -gt 30000) { throw 'Release notes must be at most 30000 characters.' }

function Find-InnoCompiler {
    if ($IsccPath) {
        return (Resolve-Path -LiteralPath $IsccPath -ErrorAction Stop).Path
    }
    $command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($command) { return $command.Source }
    foreach ($base in @($env:LOCALAPPDATA, $env:ProgramFiles, ${env:ProgramFiles(x86)})) {
        if (-not $base) { continue }
        foreach ($relative in @('Inno Setup 7\ISCC.exe', 'Programs\Inno Setup 7\ISCC.exe')) {
            $candidate = Join-Path $base $relative
            if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
        }
    }
    throw 'ISCC.exe not found. Install Inno Setup 7 from https://jrsoftware.org/inno-setup/downloads or pass -IsccPath.'
}

function Write-DependencyNotices($Metadata, [string]$Payload) {
    $noticeRoot = Join-Path $Payload 'licenses'
    New-Item -ItemType Directory -Path $noticeRoot -Force | Out-Null
    $lines = [Collections.Generic.List[string]]::new()
    $lines.Add('# Third-party notices')
    $lines.Add('')
    $lines.Add('Dependency metadata and license texts from this build, including build-time dependencies.')
    $lines.Add('')
    foreach ($package in ($Metadata.packages | Sort-Object name, version)) {
        if ($Metadata.workspace_members -contains $package.id) { continue }
        $name = '{0}-{1}' -f $package.name, $package.version
        $source = Split-Path -Parent $package.manifest_path
        $texts = @(Get-ChildItem -LiteralPath $source -File -Recurse | Where-Object {
            $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT|OFL)([._-].*)?$'
        })
        if ($package.license_file -and (Test-Path -LiteralPath (Join-Path $source $package.license_file))) {
            $texts += Get-Item -LiteralPath (Join-Path $source $package.license_file)
        }
        $lines.Add(('- {0}: {1}' -f $name, $package.license))
        if ($package.repository) { $lines.Add(('  {0}' -f $package.repository)) }
        foreach ($file in ($texts | Sort-Object FullName -Unique)) {
            $relative = $file.FullName.Substring($source.Length).TrimStart('\', '/')
            $destination = Join-Path (Join-Path $noticeRoot $name) $relative
            New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force | Out-Null
            Copy-Item -LiteralPath $file.FullName -Destination $destination
        }
    }
    $lines.Add('')
    $lines.Add('SOEM: license and corresponding native library source are included in licenses/SOEM.')
    $noticeSource = Join-Path $repoRoot 'assets/icons/LICENSE'
    if (Test-Path -LiteralPath $noticeSource) {
        Copy-Item -LiteralPath $noticeSource -Destination (Join-Path $noticeRoot 'Lucide-LICENSE.txt')
    }
    Copy-Item -LiteralPath (Join-Path $repoRoot 'tools/rtlink/vendor/soem') -Destination (Join-Path $noticeRoot 'SOEM') -Recurse
    $rustToolchainRoot = & rustc --print sysroot
    if ($LASTEXITCODE -ne 0) { throw 'Cannot locate Rust standard library notices.' }
    $rustNotices = Join-Path $rustToolchainRoot 'share/doc/rust/COPYRIGHT-library.html'
    if (Test-Path -LiteralPath $rustNotices) {
        Copy-Item -LiteralPath $rustNotices -Destination (Join-Path $noticeRoot 'Rust-standard-library.html')
        $lines.Add('Rust standard library: see licenses/Rust-standard-library.html.')
    }
    $lines | Set-Content -LiteralPath (Join-Path $Payload 'THIRD-PARTY-NOTICES.md') -Encoding UTF8
}

function Copy-DeviceRuntime([string]$Payload) {
    $runtime = Join-Path $Payload 'runtime/jlink'
    New-Item -ItemType Directory -Path $runtime -Force | Out-Null
    foreach ($name in @('JLink.exe', 'JLink_x64.dll')) {
        $file = Join-Path $JLinkDirectory $name
        if ((Get-AuthenticodeSignature -LiteralPath $file).Status -ne 'Valid') {
            throw "Invalid J-Link signature: $file"
        }
        Copy-Item -LiteralPath $file -Destination $runtime
    }
    foreach ($pattern in @('msvcp140*.dll', 'vcruntime140*.dll', 'concrt140.dll', 'vccorlib140.dll')) {
        Get-ChildItem -LiteralPath $JLinkDirectory -Filter $pattern -File | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $runtime
        }
    }
    $drivers = Join-Path $JLinkDirectory 'USBDriver/x64'
    foreach ($name in @('JLink.inf', 'JLink.cat', 'JLinkx64.sys', 'JLinkWinUSB.inf', 'JLinkWinUSB.cat')) {
        if (-not (Test-Path -LiteralPath (Join-Path $drivers $name) -PathType Leaf)) {
            throw "Missing J-Link USB driver file: $name"
        }
    }
    Copy-Item -LiteralPath $drivers -Destination (Join-Path $runtime 'drivers') -Recurse
    $npcap = Join-Path $Payload 'runtime/npcap'
    New-Item -ItemType Directory -Path $npcap -Force | Out-Null
    Copy-Item -LiteralPath $NpcapInstallerPath -Destination (Join-Path $npcap 'npcap-installer.exe')
    $files = @(Get-ChildItem -LiteralPath (Join-Path $Payload 'runtime') -File -Recurse | ForEach-Object {
        [ordered]@{
            path = $_.FullName.Substring($Payload.Length + 1).Replace('\', '/')
            size = $_.Length
            sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        }
    })
    [ordered]@{
        jlink_version = (Get-Item -LiteralPath (Join-Path $runtime 'JLink_x64.dll')).VersionInfo.FileVersion
        npcap_version = (Get-Item -LiteralPath $NpcapInstallerPath).VersionInfo.FileVersion
        npcap_install_mode = $NpcapInstallMode
        files = $files
    } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $Payload 'runtime/manifest.json') -Encoding UTF8
}

function Copy-Projects([string]$Payload, $Toolchain) {
    $projectRoot = Join-Path $Payload 'projects'
    $projectDirectories = @(Get-ChildItem -LiteralPath (Join-Path $repoRoot 'projects') -Directory | Where-Object { $_.Name -cmatch '^NEO_[0-9]' } | Sort-Object Name)
    if ($projectDirectories.Count -eq 0) { throw 'No NEO projects found for the installer.' }
    foreach ($directory in $projectDirectories) {
        $source = Join-Path $directory.FullName ($directory.Name + '.json')
        $project = Get-Content -LiteralPath $source -Raw -Encoding UTF8 | ConvertFrom-Json
        $configuration = $project
        if ($project.PSObject.Properties['configuration']) { $configuration = $project.configuration }
        if ($configuration.schemaVersion -ne 2 -or $configuration.name -ne $directory.Name) {
            throw "Invalid project configuration: $source"
        }
        $configuration.build.compiler = $Toolchain.compiler
        $configuration.build.version = $Toolchain.version
        $configuration.build.toolchainId = $Toolchain.id
        $destination = Join-Path $projectRoot $directory.Name
        New-Item -ItemType Directory -Path $destination -Force | Out-Null
        [IO.File]::WriteAllText((Join-Path $destination ($directory.Name + '.json')), ($configuration | ConvertTo-Json -Depth 100), [Text.UTF8Encoding]::new($false))
    }
    return $projectDirectories.Count
}

$compiler = Find-InnoCompiler
Get-Command cargo -ErrorAction Stop | Out-Null
$buildTarget = 'x86_64-pc-windows-msvc'
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $repoRoot
try {
    $env:CARGO_ENCODED_RUSTFLAGS = '-C' + [char]31 + 'target-feature=+crt-static'
    & cargo build --release --locked --offline -j $Jobs -p abd_foc --bin abd_foc --target $buildTarget --target-dir $BuildDirectory
    if ($LASTEXITCODE -ne 0) { throw "Release build failed ($LASTEXITCODE)." }

    $metadataJson = & cargo metadata --locked --offline --format-version 1 --filter-platform $buildTarget
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed ($LASTEXITCODE)." }
    $metadata = ($metadataJson -join "`n") | ConvertFrom-Json
    $package = $metadata.packages | Where-Object { $_.name -eq 'abd_foc' } | Select-Object -First 1
    if ($package.version -notmatch '^\d+\.\d+\.\d+$') {
        throw 'The Windows installer currently requires a numeric major.minor.patch Cargo version.'
    }
    $version = $package.version
    if (-not $DownloadBaseUrl) {
        if ($UpdateUrl -eq 'https://github.com/huigang39/abd_foc/releases/latest/download/latest.json') {
            $DownloadBaseUrl = "https://github.com/huigang39/abd_foc/releases/download/v$version/"
        } else {
            $DownloadBaseUrl = [Uri]::new($sourceUri, '.').AbsoluteUri
        }
    }
    $downloadUri = [Uri]($DownloadBaseUrl.TrimEnd('/') + '/')
    if (-not $downloadUri.IsAbsoluteUri -or $downloadUri.Scheme -ne 'https' -or $downloadUri.UserInfo -or $downloadUri.Fragment -or $downloadUri.Query) {
        throw 'DownloadBaseUrl must be an absolute HTTPS directory URL without credentials, query or fragment.'
    }
    $payload = Join-Path $repoRoot ('target/package/staging-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $payload, $OutputDirectory -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $buildDirectory "$buildTarget/release/abd_foc.exe") -Destination $payload
    Copy-Item -LiteralPath (Join-Path $repoRoot 'codebase') -Destination $payload -Recurse
    Copy-Item -LiteralPath (Join-Path $repoRoot 'presets') -Destination $payload -Recurse
    New-Item -ItemType Directory -Path (Join-Path $payload 'demos') -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $repoRoot 'assets/midi') -Destination (Join-Path $payload 'demos') -Recurse
    New-Item -ItemType Directory -Path (Join-Path $payload 'vendor') -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $repoRoot 'vendor/psc3') -Destination (Join-Path $payload 'vendor') -Recurse
    Copy-DeviceRuntime $payload
    Write-Host 'Bundling compilers and platform SDKs...'
    $buildEnvironment = Copy-BuildEnvironment $payload
    $projectCount = Copy-Projects $payload $buildEnvironment.toolchains[0]
    $projectArchive = Join-Path $OutputDirectory "ABD-FOC-$version-NEO-projects.zip"
    Compress-Archive -LiteralPath (Join-Path $payload 'projects') -DestinationPath $projectArchive -CompressionLevel Optimal -Force
    $sourceJson = [ordered]@{ source = $UpdateUrl; automatic = $true } | ConvertTo-Json
    [IO.File]::WriteAllText((Join-Path $payload 'update-source.json'), $sourceJson, [Text.UTF8Encoding]::new($false))
    Write-DependencyNotices $metadata $payload

    Write-Host "Packaging ABD-FOC $version with $compiler"
    & $compiler /Qp "/DAppVersion=$version" "/DPayloadDir=$payload" "/DDistDir=$OutputDirectory" "/DNpcapInstallMode=$NpcapInstallMode" (Join-Path $repoRoot 'scripts/packaging/abd_foc.iss')
    if ($LASTEXITCODE -ne 0) { throw "Inno Setup compilation failed ($LASTEXITCODE)." }
    $installer = Join-Path $OutputDirectory "ABD-FOC-$version-windows-x64-setup.exe"
    $hash = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $([IO.Path]::GetFileName($installer))" | Set-Content -LiteralPath "$installer.sha256" -Encoding ASCII
    $manifest = [ordered]@{
        schema_version = 1
        version = $version
        published_at = [DateTime]::UtcNow.ToString('o')
        notes = $releaseNotes
        platforms = [ordered]@{
            'windows-x86_64' = [ordered]@{
                url = [Uri]::new($downloadUri, [IO.Path]::GetFileName($installer)).AbsoluteUri
                sha256 = $hash
                size = (Get-Item -LiteralPath $installer).Length
            }
        }
    } | ConvertTo-Json -Depth 5
    [IO.File]::WriteAllText((Join-Path $OutputDirectory 'latest.json'), $manifest, [Text.UTF8Encoding]::new($false))
    [ordered]@{
        version = $version
        target = $buildTarget
        built_at_utc = [DateTime]::UtcNow.ToString('o')
        installer = $installer
        sha256 = $hash
        payload = $payload
        npcap_install_mode = $NpcapInstallMode
        projects = $projectCount
        project_archive = $projectArchive
        build_environment = $buildEnvironment
    } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath "$installer.json" -Encoding UTF8
    Write-Host "Installer: $installer"
    Write-Host "SHA256:    $hash"
    Write-Host "Update manifest: $(Join-Path $OutputDirectory 'latest.json')"
    Write-Host "Projects: $projectArchive ($projectCount)"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
