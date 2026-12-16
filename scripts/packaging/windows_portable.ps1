function Write-PortableArchive([string]$Payload, [string]$OutputDirectory, [string]$Version, [string]$Edition) {
    $guide = @(
        "RTStudio $Version | Windows 10 / 11 x64"
        ''
        '将整个 RTStudio 文件夹解压到可写目录，双击 rtstudio.exe。'
        '请保留同目录的辅助程序和资源。工程位于 projects，打开对应的 .rtcode.json 文件。'
        '首次使用建议解压到较短的路径，例如 D:\RTStudio。更新前请备份自己的工程和记录。'
        ''
        '应用不含源码库和平台 SDK。在“构建 → 检查环境”中，分别导入源码库及当前平台的 ZIP 或目录。'
        '使用 EtherCAT 的 STM32H7 工程还需单独导入 SSC。更新应用后可以继续使用已导入的组件。'
        if ($Edition -eq 'Offline') {
            '离线开发版内含 Arm 和 RISC-V GCC 工具链。随包工程已选择对应的 GCC。'
        } else {
            '便携版支持工程配置和调试。编译固件需要本机工具链或 Offline 包。'
        }
        ''
        '连接硬件'
        'J-Link 运行库已随包提供。系统若未识别探针，可在设备管理器中选择 runtime\jlink\drivers 安装驱动。'
        'EtherCAT 需要另装 Npcap。CAN-FD 需要相应的硬件驱动和厂商运行库。'
        '启动软件和查看工程无需安装这些驱动。'
    )
    $guide | Set-Content -LiteralPath (Join-Path $Payload 'README.txt') -Encoding UTF8
    $name = "RTStudio-$Version-Windows-x64-$Edition.zip"
    Write-PackageArchive $Payload $OutputDirectory $name
}

function Write-PackageArchive([string]$Payload, [string]$OutputDirectory, [string]$Name) {
    $archive = Join-Path $OutputDirectory $Name
    $temporary = Join-Path $OutputDirectory ([guid]::NewGuid().ToString('N') + '.zip')
    $zip = Get-Command 7z.exe -ErrorAction SilentlyContinue
    Write-Host "Creating $name"
    try {
        if ($zip) {
            Push-Location (Split-Path -Parent $Payload)
            try {
                & $zip.Source a -tzip -mm=Deflate -mx=5 -mmt=2 -mcu=on -bso0 $temporary (Split-Path -Leaf $Payload)
                if ($LASTEXITCODE -ne 0) { throw "ZIP compression failed ($LASTEXITCODE)." }
            } finally {
                Pop-Location
            }
        } else {
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            [IO.Compression.ZipFile]::CreateFromDirectory($Payload, $temporary, [IO.Compression.CompressionLevel]::Optimal, $true)
        }
        $hash = (Get-FileHash -LiteralPath $temporary -Algorithm SHA256).Hash.ToLowerInvariant()
        Move-Item -LiteralPath $temporary -Destination $archive -Force
        "$hash  $name" | Set-Content -LiteralPath "$archive.sha256" -Encoding ASCII
        Write-Host "Archive: $archive"
        Write-Host "SHA256:  $hash"
    } finally {
        if (Test-Path -LiteralPath $temporary -PathType Leaf) {
            Remove-Item -LiteralPath $temporary
        }
    }
}
