function Find-BuildDependency([string]$Explicit, [string[]]$Candidates, [string]$Required, [string]$Name) {
    $paths = if ($Explicit) { @($Explicit) } else { $Candidates }
    foreach ($path in $paths) {
        if (-not $path) { continue }
        foreach ($candidate in @($path, (Split-Path -Parent $path))) {
            if ($candidate -and (Test-Path -LiteralPath (Join-Path $candidate $Required) -PathType Leaf)) {
                return (Resolve-Path -LiteralPath $candidate).Path
            }
        }
    }
    throw "Missing $Name. Specify its source directory."
}

function Copy-BuildTree([string]$Source, [string]$Destination) {
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null
    & robocopy $Source $Destination /E /R:1 /W:1 /NFL /NDL /NJH /NJS /NP /XJ /XD .git /XF *.lic *.ulic | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "Failed to copy build dependency: $Source" }
}

function Read-BundledCompiler([string]$Payload, [string]$Relative, [string]$Driver) {
    $compiler = Join-Path $Payload $Relative
    if ($Driver -eq 'gcc') {
        $version = (& $compiler -dumpfullversion -dumpversion | Out-String).Trim()
        if ($LASTEXITCODE -ne 0) { throw "Cannot execute $compiler" }
        $target = (& $compiler -dumpmachine | Out-String).Trim()
        if ($LASTEXITCODE -ne 0) { throw "Cannot identify $compiler" }
    } else {
        $start = New-Object Diagnostics.ProcessStartInfo
        $start.FileName = $compiler
        $start.Arguments = '--version'
        $start.UseShellExecute = $false
        $start.CreateNoWindow = $true
        $start.RedirectStandardOutput = $true
        $start.RedirectStandardError = $true
        $process = [Diagnostics.Process]::Start($start)
        try {
            $stdout = $process.StandardOutput.ReadToEndAsync()
            $stderr = $process.StandardError.ReadToEndAsync()
            if (-not $process.WaitForExit(10000)) {
                $process.Kill()
                throw "Compiler version check timed out: $compiler"
            }
            $description = $stdout.Result + $stderr.Result
        } finally {
            $process.Dispose()
        }
        if ($description -notmatch '(?i)(?:version|Compiler(?: for Embedded)?[,]?)\s*(\d+(?:\.\d+){1,3})') {
            throw "Cannot identify $compiler"
        }
        $version = $Matches[1]
        $target = 'arm-none-eabi'
    }
    if ($version -notmatch '^\d+(\.\d+)+$') { throw "Invalid compiler version: $compiler" }
    return [ordered]@{
        id = "bundled-$Driver-$target-$version"
        compiler = $Driver
        version = $version
        target = $target
        executable = $Relative
        license_required = ($Driver -eq 'armclang')
    }
}

function Copy-BuildEnvironment([string]$Payload, [switch]$GccOnly) {
    $gnuCommand = Get-Command arm-none-eabi-gcc.exe -ErrorAction SilentlyContinue
    $gnuBin = if ($gnuCommand) { Split-Path -Parent $gnuCommand.Source } else { '' }
    if (-not $GccOnly) {
        $ac6 = Find-BuildDependency $ArmCompilerDirectory @(
            (Join-Path $repoRoot 'runtime/toolchains/armclang'), $env:ARM_COMPILER6_PATH,
            'C:\Keil_v5\ARM\ARMCLANG', 'D:\Keil_v5\ARM\ARMCLANG'
        ) 'bin/armclang.exe' 'Arm Compiler 6'
    }
    $gnu = Find-BuildDependency $GnuArmDirectory @(
        (Join-Path $repoRoot 'runtime/toolchains/arm-gcc'), $env:GCC_ARM_PATH,
        (Join-Path $repoRoot '.tools/arm-gcc'), $gnuBin,
        (Join-Path $env:USERPROFILE 'scoop/apps/gcc-arm-none-eabi/current')
    ) 'bin/arm-none-eabi-gcc.exe' 'GNU Arm GCC'
    $riscv = Find-BuildDependency $RiscVDirectory @(
        (Join-Path $repoRoot 'runtime/toolchains/hpm-riscv'), (Join-Path $repoRoot '.tools/hpm-riscv')
    ) 'bin/riscv32-unknown-elf-gcc.exe' 'HPM RISC-V GCC'
    $compilers = [ordered]@{ 'arm-gcc' = $gnu; 'hpm-riscv' = $riscv }
    if (-not $GccOnly) { $compilers['armclang'] = $ac6 }
    foreach ($tool in $compilers.GetEnumerator()) {
        $destination = Join-Path $Payload ('runtime/toolchains/' + $tool.Key)
        foreach ($folder in @('bin', 'include', 'lib', 'libexec', 'share', 'sw', 'arm-none-eabi', 'riscv32-unknown-elf')) {
            $source = Join-Path $tool.Value $folder
            if (Test-Path -LiteralPath $source -PathType Container) {
                Copy-BuildTree $source (Join-Path $destination $folder)
            }
        }
        Get-ChildItem -LiteralPath $tool.Value -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT|manifest|\.version)' } | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $destination
        }
    }
    foreach ($relative in @(
        if (-not $GccOnly) {
            'runtime/toolchains/armclang/bin/armlink.exe'
            'runtime/toolchains/armclang/bin/armar.exe'
            'runtime/toolchains/armclang/bin/fromelf.exe'
        }
        'runtime/toolchains/arm-gcc/bin/arm-none-eabi-ar.exe',
        'runtime/toolchains/arm-gcc/bin/arm-none-eabi-objcopy.exe',
        'runtime/toolchains/hpm-riscv/bin/riscv32-unknown-elf-ar.exe',
        'runtime/toolchains/hpm-riscv/bin/riscv32-unknown-elf-objcopy.exe'
    )) {
        if (-not (Test-Path -LiteralPath (Join-Path $Payload $relative) -PathType Leaf)) {
            throw "Incomplete build environment: $relative"
        }
    }
    $toolchains = @(
        Read-BundledCompiler $Payload 'runtime/toolchains/arm-gcc/bin/arm-none-eabi-gcc.exe' 'gcc'
        if (-not $GccOnly) {
            Read-BundledCompiler $Payload 'runtime/toolchains/armclang/bin/armclang.exe' 'armclang'
        }
        Read-BundledCompiler $Payload 'runtime/toolchains/hpm-riscv/bin/riscv32-unknown-elf-gcc.exe' 'gcc'
    )
    $files = @(foreach ($folder in @('runtime/toolchains')) {
        Get-ChildItem -LiteralPath (Join-Path $Payload $folder) -File -Recurse | Sort-Object FullName | ForEach-Object {
            [ordered]@{
                path = $_.FullName.Substring($Payload.Length + 1).Replace('\', '/')
                size = $_.Length
                sha256 = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
            }
        }
    })
    $fileManifest = Join-Path $Payload 'runtime/build-files.json'
    [IO.File]::WriteAllText($fileManifest, ($files | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
    $manifest = [ordered]@{
        schema = 1
        toolchains = $toolchains
        sdks = @()
        file_manifest = 'runtime/build-files.json'
        file_manifest_sha256 = (Get-FileHash -LiteralPath $fileManifest -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    [IO.File]::WriteAllText((Join-Path $Payload 'runtime/build-environment.json'), ($manifest | ConvertTo-Json -Depth 6), [Text.UTF8Encoding]::new($false))
    return $manifest
}
