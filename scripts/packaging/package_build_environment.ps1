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
    throw "Missing $Name. Pass its directory to package_windows.ps1."
}

function Copy-BuildTree([string]$Source, [string]$Destination) {
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null
    & robocopy $Source $Destination /E /R:1 /W:1 /NFL /NDL /NJH /NJS /NP /XD .git /XF *.lic *.ulic | Out-Null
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

function Copy-BuildEnvironment([string]$Payload) {
    $cubeRoots = @(Get-ChildItem -LiteralPath (Join-Path $env:USERPROFILE 'STM32Cube/Repository') -Directory -Filter 'STM32Cube_FW_H7_V*' -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -ExpandProperty FullName)
    $gnuCommand = Get-Command arm-none-eabi-gcc.exe -ErrorAction SilentlyContinue
    $gnuBin = if ($gnuCommand) { Split-Path -Parent $gnuCommand.Source } else { '' }
    $ac6 = Find-BuildDependency $ArmCompilerDirectory @(
        (Join-Path $repoRoot 'runtime/toolchains/armclang'), $env:ARM_COMPILER6_PATH,
        'C:\Keil_v5\ARM\ARMCLANG', 'D:\Keil_v5\ARM\ARMCLANG'
    ) 'bin/armclang.exe' 'Arm Compiler 6'
    $gnu = Find-BuildDependency $GnuArmDirectory @(
        (Join-Path $repoRoot 'runtime/toolchains/arm-gcc'), $env:GCC_ARM_PATH,
        (Join-Path $repoRoot '.tools/arm-gcc'), $gnuBin,
        (Join-Path $env:USERPROFILE 'scoop/apps/gcc-arm-none-eabi/current')
    ) 'bin/arm-none-eabi-gcc.exe' 'GNU Arm GCC'
    $riscv = Find-BuildDependency $RiscVDirectory @(
        (Join-Path $repoRoot 'runtime/toolchains/hpm-riscv'), (Join-Path $repoRoot '.tools/hpm-riscv')
    ) 'bin/riscv32-unknown-elf-gcc.exe' 'HPM RISC-V GCC'
    $cube = Find-BuildDependency $Stm32SdkDirectory (@(
        (Join-Path $repoRoot 'runtime/sdks/stm32h7'), $env:STM32CUBE_H7
    ) + $cubeRoots) 'Drivers/STM32H7xx_HAL_Driver/Inc/stm32h7xx_hal.h' 'STM32CubeH7 SDK'
    $hpm = Find-BuildDependency $HpmSdkDirectory @(
        (Join-Path $repoRoot 'runtime/sdks/hpm'), $env:HPM_SDK_BASE, (Join-Path $repoRoot '.tools/hpm-sdk')
    ) 'soc/HPM5E00/HPM5E3Y/hpm_soc.h' 'HPM SDK'
    $ssc = Find-BuildDependency $EthercatSscDirectory @(
        (Join-Path $repoRoot 'runtime/sdks/ethercat-ssc'), $env:ABD_SSC_ROOT,
        (Join-Path $repoRoot '.workbench-local/dependencies/ssc-5.13'),
        (Join-Path $repoRoot '../../FSA/neofsa/CM4/EthComm/EtherCAT/SSC/Src')
    ) 'ecat_def.h' 'EtherCAT SSC'

    foreach ($tool in @(@($ac6, 'armclang'), @($gnu, 'arm-gcc'), @($riscv, 'hpm-riscv'))) {
        $destination = Join-Path $Payload ('runtime/toolchains/' + $tool[1])
        foreach ($folder in @('bin', 'include', 'lib', 'libexec', 'share', 'sw', 'arm-none-eabi', 'riscv32-unknown-elf')) {
            $source = Join-Path $tool[0] $folder
            if (Test-Path -LiteralPath $source -PathType Container) {
                Copy-BuildTree $source (Join-Path $destination $folder)
            }
        }
        Get-ChildItem -LiteralPath $tool[0] -File | Where-Object { $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT|manifest|\.version)' } | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $destination
        }
    }
    foreach ($folder in @('CMSIS', 'STM32H7xx_HAL_Driver')) {
        Copy-BuildTree (Join-Path $cube "Drivers/$folder") (Join-Path $Payload "runtime/sdks/stm32h7/Drivers/$folder")
    }
    Get-ChildItem -LiteralPath $cube -File | Where-Object { $_.Name -match 'LICENSE|NOTICE|COPYING|Release_Notes|package.xml' } | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $Payload 'runtime/sdks/stm32h7')
    }
    Copy-BuildTree $hpm (Join-Path $Payload 'runtime/sdks/hpm')
    Copy-BuildTree $ssc (Join-Path $Payload 'runtime/sdks/ethercat-ssc')
    foreach ($relative in @(
        'runtime/toolchains/armclang/bin/armlink.exe',
        'runtime/toolchains/armclang/bin/armar.exe',
        'runtime/toolchains/armclang/bin/fromelf.exe',
        'runtime/toolchains/arm-gcc/bin/arm-none-eabi-ar.exe',
        'runtime/toolchains/arm-gcc/bin/arm-none-eabi-objcopy.exe',
        'runtime/toolchains/hpm-riscv/bin/riscv32-unknown-elf-ar.exe',
        'runtime/toolchains/hpm-riscv/bin/riscv32-unknown-elf-objcopy.exe',
        'runtime/sdks/stm32h7/Drivers/CMSIS/Device/ST/STM32H7xx/Source/Templates/gcc/startup_stm32h745xx.s',
        'runtime/sdks/hpm/soc/HPM5E00/HPM5E31/toolchains/gcc/start.S',
        'runtime/sdks/ethercat-ssc/ecatslv.c',
        'vendor/psc3/PSC3_GaN/bsps/TARGET_APP_KIT_PSC3M5_EVK/system_psc3.c'
    )) {
        if (-not (Test-Path -LiteralPath (Join-Path $Payload $relative) -PathType Leaf)) {
            throw "Incomplete build environment: $relative"
        }
    }
    $toolchains = @(
        (Read-BundledCompiler $Payload 'runtime/toolchains/arm-gcc/bin/arm-none-eabi-gcc.exe' 'gcc'),
        (Read-BundledCompiler $Payload 'runtime/toolchains/armclang/bin/armclang.exe' 'armclang'),
        (Read-BundledCompiler $Payload 'runtime/toolchains/hpm-riscv/bin/riscv32-unknown-elf-gcc.exe' 'gcc')
    )
    $files = @(foreach ($folder in @('runtime/toolchains', 'runtime/sdks', 'vendor/psc3')) {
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
        sdks = @(
            [ordered]@{ id = 'stm32h7'; path = 'runtime/sdks/stm32h7'; source = (Split-Path -Leaf $cube) },
            [ordered]@{ id = 'hpm'; path = 'runtime/sdks/hpm' },
            [ordered]@{ id = 'psc3'; path = 'vendor/psc3' },
            [ordered]@{ id = 'ethercat-ssc'; path = 'runtime/sdks/ethercat-ssc' }
        )
        file_manifest = 'runtime/build-files.json'
        file_manifest_sha256 = (Get-FileHash -LiteralPath $fileManifest -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    [IO.File]::WriteAllText((Join-Path $Payload 'runtime/build-environment.json'), ($manifest | ConvertTo-Json -Depth 6), [Text.UTF8Encoding]::new($false))
    return $manifest
}
