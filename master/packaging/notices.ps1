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
    $noticeSource = Join-Path $repoRoot 'master/m1_rtstudio/assets/icons/LICENSE'
    if (Test-Path -LiteralPath $noticeSource) {
        Copy-Item -LiteralPath $noticeSource -Destination (Join-Path $noticeRoot 'Lucide-LICENSE.txt')
    }
    $source = Join-Path $repoRoot 'master/m3_rtlink/vendor/soem'
    $vendor = Join-Path $noticeRoot 'SOEM'
    foreach ($file in (Get-ChildItem -LiteralPath $source -File -Recurse)) {
        if ($file.Extension -notin '.c', '.h') { continue }
        $target = Join-Path $vendor ($file.FullName.Substring($source.Length).TrimStart('\','/'))
        New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $target
    }
    foreach ($name in 'SOEM-LICENSE.txt', 'GPL-2.0.txt') {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $vendor
    }
    $rustToolchainRoot = & rustc --print sysroot
    if ($LASTEXITCODE -ne 0) { throw 'Cannot locate Rust standard library notices.' }
    $rustNotices = Join-Path $rustToolchainRoot 'share/doc/rust/COPYRIGHT-library.html'
    if (Test-Path -LiteralPath $rustNotices) {
        Copy-Item -LiteralPath $rustNotices -Destination (Join-Path $noticeRoot 'Rust-standard-library.html')
        $lines.Add('Rust standard library: see licenses/Rust-standard-library.html.')
    }
    $lines | Set-Content -LiteralPath (Join-Path $Payload 'THIRD-PARTY-NOTICES.md') -Encoding UTF8
}
