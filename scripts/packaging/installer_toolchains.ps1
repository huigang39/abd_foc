#Requires -Version 5.1
# Partition the existing inventory without copying or modifying the compiler trees.
# C, assembly, all target ABIs, LTO, debug tools and license notices stay in the default install.
function Test-ExtraToolchainFile([string]$Path) {
    $name = [IO.Path]::GetFileName($Path)
    if ($name -match 'license|licence|copying|copyright|notice|authors|readme|manifest') {
        return $false
    }
    if ($Path -match '^runtime/toolchains/armclang/') {
        return $Path -match '/(lib/libcxx|include/libcxx|sw/hlp)/'
    }
    if ($Path -notmatch '^runtime/toolchains/(arm-gcc|hpm-riscv)/') {
        return $false
    }
    return $Path -match '/(include/c\+\+|share/doc|share/info)/' -or
        $name -match '^(libstdc\+\+|libsupc\+\+|libgfortran)' -or
        $name -match '^(cc1plus|f951|g\+\+-mapper-server)\.exe$|-(c\+\+|g\+\+|gfortran|lto-dump)\.exe$'
}

function New-InstallerToolchainList([string]$Payload) {
    $directory = "$Payload-setup"
    New-Item -ItemType Directory -Path $directory -Force | Out-Null
    $full = Get-Content -LiteralPath (Join-Path $Payload 'runtime/build-environment.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $inventory = Join-Path $Payload 'runtime/build-files.json'
    if ((Get-FileHash -LiteralPath $inventory -Algorithm SHA256).Hash -ne $full.file_manifest_sha256) {
        throw 'Compiler inventory does not match the build manifest.'
    }
    $files = Get-Content -LiteralPath $inventory -Raw -Encoding UTF8 | ConvertFrom-Json
    $standard = [Collections.Generic.List[object]]::new()
    $extra = [Collections.Generic.List[string]]::new()
    $lines = [Collections.Generic.List[string]]::new()
    $extraBytes = 0L
    foreach ($entry in $files) {
        $path = $entry.path
        if ($path -notmatch '^runtime/toolchains/[^/]+/.+' -or $path -match '[{}"\\\x00-\x1f]|(^|/)\.\.?(/|$)') {
            throw "Invalid compiler file name: $path"
        }
        $source = $path.Replace('/', '\')
        $destination = [IO.Path]::GetDirectoryName($source)
        $line = 'Source: "{#PayloadDir}\' + $source + '"; DestDir: "{app}\' + $destination + '"; Flags: ignoreversion'
        if (Test-ExtraToolchainFile $path) {
            $extra.Add($line + '; Tasks: toolchainextras')
            $extraBytes += $entry.size
        } else {
            $standard.Add($entry)
            $lines.Add($line)
        }
    }
    if ($standard.Count -eq 0) { throw 'Missing the default compiler files.' }

    # Keep each installation's file list and SHA-256 consistent with its selection.
    $utf8 = [Text.UTF8Encoding]::new($false)
    $manifest = Join-Path $directory 'build-files.json'
    [IO.File]::WriteAllText($manifest, (ConvertTo-Json -InputObject $standard.ToArray() -Depth 5), $utf8)
    $full.file_manifest_sha256 = (Get-FileHash -LiteralPath $manifest -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText((Join-Path $directory 'build-environment.json'), ($full | ConvertTo-Json -Depth 6), $utf8)
    $lines.Add('Source: "{#PayloadDir}-setup\build-files.json"; DestDir: "{app}\runtime"; Flags: ignoreversion; Tasks: not toolchainextras')
    $lines.Add('Source: "{#PayloadDir}-setup\build-environment.json"; DestDir: "{app}\runtime"; Flags: ignoreversion; Tasks: not toolchainextras')

    # Start a separate stream and leave it last so Setup can skip it without inflating it.
    $lines.Add('Source: "{#PayloadDir}\runtime\build-files.json"; DestDir: "{app}\runtime"; Flags: ignoreversion solidbreak; Tasks: toolchainextras')
    $lines.Add('Source: "{#PayloadDir}\runtime\build-environment.json"; DestDir: "{app}\runtime"; Flags: ignoreversion; Tasks: toolchainextras')
    $lines.AddRange($extra)
    $list = Join-Path $directory 'toolchains.iss'
    [IO.File]::WriteAllLines($list, $lines, [Text.UTF8Encoding]::new($true))
    Write-Host ('Compiler files: {0} default, {1} optional ({2:N0} MiB)' -f $standard.Count, $extra.Count, ($extraBytes / 1MB))
    return $list
}
