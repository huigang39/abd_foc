param(
    [string]$JLinkDirectory,
    [switch]$RequireDrivers,
    [switch]$Utf8
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($Utf8) { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) }

function Get-JLinkDirectories {
    foreach ($base in @($env:ProgramW6432, $env:ProgramFiles, ${env:ProgramFiles(x86)})) {
        if ($base) {
            Get-ChildItem -LiteralPath (Join-Path $base 'SEGGER') -Directory -Filter 'JLink*' -ErrorAction SilentlyContinue |
                Select-Object -ExpandProperty FullName
        }
    }
    Get-Command -Name JLink.exe -CommandType Application -All -ErrorAction SilentlyContinue |
        ForEach-Object { Split-Path -Parent $_.Source }
}

function Test-JLinkX64([string]$Path) {
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Path))
    try {
        if ($reader.ReadUInt16() -ne 0x5a4d) { return $false }
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        return $reader.ReadUInt32() -eq 0x4550 -and $reader.ReadUInt16() -eq 0x8664
    } finally {
        $reader.Dispose()
    }
}

function Get-JLinkCandidate([string]$Directory) {
    $exe = Join-Path $Directory 'JLink.exe'
    $dll = Join-Path $Directory 'JLink_x64.dll'
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf) -or -not (Test-Path -LiteralPath $dll -PathType Leaf)) { return }
    if ($RequireDrivers) {
        $drivers = Join-Path $Directory 'USBDriver/x64'
        foreach ($name in @('JLink.inf', 'JLink.cat', 'JLinkx64.sys', 'JLinkWinUSB.inf', 'JLinkWinUSB.cat')) {
            if (-not (Test-Path -LiteralPath (Join-Path $drivers $name) -PathType Leaf)) { return }
        }
    }
    if (-not (Test-JLinkX64 $dll) -or -not (Test-JLinkX64 $exe)) { return }
    $v = [Diagnostics.FileVersionInfo]::GetVersionInfo($dll)
    if ($v.FileMajorPart -le 0) { return }
    [pscustomobject]@{
        Directory = $Directory
        Version = [version]::new($v.FileMajorPart, $v.FileMinorPart, $v.FileBuildPart, $v.FilePrivatePart)
    }
}

if (-not $JLinkDirectory) { $JLinkDirectory = $env:JLINK_PATH }
$directories = if ($JLinkDirectory) {
    $item = Get-Item -LiteralPath $JLinkDirectory.Trim('"')
    if ($item.PSIsContainer) { $item.FullName }
    elseif ($item.Name -in @('JLink.exe', 'JLink_x64.dll')) { $item.DirectoryName }
    else { throw "Invalid J-Link path: $JLinkDirectory" }
} else {
    Get-JLinkDirectories | Sort-Object -Unique
}

$candidates = foreach ($directory in $directories) {
    try {
        Get-JLinkCandidate $directory
    } catch {
        if ($JLinkDirectory) { throw }
        Write-Verbose "Skipping $directory. $_"
    }
}
foreach ($candidate in ($candidates | Sort-Object Version -Descending)) {
    $directory = $candidate.Directory
    if ((Get-AuthenticodeSignature -LiteralPath (Join-Path $directory 'JLink.exe')).Status -eq 'Valid' -and
        (Get-AuthenticodeSignature -LiteralPath (Join-Path $directory 'JLink_x64.dll')).Status -eq 'Valid') {
        return $directory
    }
}
$required = if ($RequireDrivers) { ' and USBDriver/x64 drivers' } else { '' }
throw "No signed x64 J-Link installation with JLink.exe, JLink_x64.dll$required found. Check -JLinkDirectory or JLINK_PATH. $JLinkDirectory"
