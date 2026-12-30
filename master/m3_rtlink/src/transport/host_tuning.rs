use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostOptimizeTarget {
    Ethernet,
    Usb,
    All,
}

impl HostOptimizeTarget {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ethernet" | "nic" | "ethercat" => Self::Ethernet,
            "usb" | "debugger" | "can" | "serial" => Self::Usb,
            _ => Self::All,
        }
    }

    pub fn includes_ethernet(self) -> bool {
        matches!(self, Self::Ethernet | Self::All)
    }

    pub fn title_applied(self) -> &'static str {
        match self {
            Self::Ethernet => "网卡与 USB 实时配置已优化",
            Self::Usb => "USB 实时配置已优化",
            Self::All => "主机网卡与 USB 实时配置已优化",
        }
    }

    pub fn title_already_optimal(self) -> &'static str {
        match self {
            Self::Ethernet => "网卡与 USB 配置已处于最优状态",
            Self::Usb => "USB 实时配置已处于最优状态",
            Self::All => "主机实时配置已处于最优状态",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostOptimizeOutcome {
    Applied {
        title: String,
        summary: String,
        items: Vec<String>,
        restarted_nic: bool,
    },
    AlreadyOptimal {
        title: String,
        summary: String,
    },
    Cancelled,
}

pub fn extract_valid_guid(interface: &str) -> Option<String> {
    let start = interface.find('{')?;
    let end = interface[start..].find('}')? + start;
    let candidate = &interface[start..=end];
    if candidate.len() != 38 {
        return None;
    }
    let bytes = candidate.as_bytes();
    if bytes[0] != b'{' || bytes[37] != b'}' {
        return None;
    }
    for (idx, &b) in bytes[1..37].iter().enumerate() {
        let is_hyphen_pos = matches!(idx, 8 | 13 | 18 | 23);
        if is_hyphen_pos {
            if b != b'-' {
                return None;
            }
        } else if !b.is_ascii_hexdigit() {
            return None;
        }
    }
    Some(candidate.to_ascii_uppercase())
}

pub fn sanitize_linux_ifname(interface: &str) -> Option<String> {
    let trimmed = interface.trim();
    if trimmed.is_empty() || trimmed.len() > 15 {
        return None;
    }
    let first = trimmed.as_bytes()[0];
    if first == b'-' || first == b'.' {
        return None;
    }
    if trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        Some(trimmed.to_owned())
    } else {
        None
    }
}

fn describe_token(token: &str) -> Option<String> {
    if let Some(n) = token.strip_prefix("usb:wmi_power:") {
        let count = n.parse::<usize>().ok().filter(|&c| c > 0)?;
        return Some(format!("关闭 {count} 个 USB/总线控制器的节电断电"));
    }
    if let Some(n) = token.strip_prefix("usb:dev_registry:") {
        let count = n.parse::<usize>().ok().filter(|&c| c > 0)?;
        return Some(format!("关闭 {count} 个 USB 调试/通信外设的选择性暂停"));
    }
    if let Some(n) = token.strip_prefix("usb:ftdi_latency:") {
        let count = n.parse::<usize>().ok().filter(|&c| c > 0)?;
        return Some(format!("优化 {count} 个 USB 串口延迟定时器至 1 ms"));
    }
    match token {
        "nic:interrupt_moderation" => Some("关闭网卡中断节流".into()),
        "nic:eee" => Some("关闭节能以太网 (EEE)".into()),
        "nic:power_saving" => Some("关闭网卡省电模式".into()),
        "nic:green_ethernet" => Some("关闭网卡环保节能".into()),
        "nic:ulp" => Some("关闭网卡超低功耗 (ULP)".into()),
        "nic:flow_control" => Some("关闭网卡流控制".into()),
        "nic:selective_suspend" => Some("关闭 USB 网卡选择性暂停".into()),
        "nic:pnp_power" => Some("禁止系统休眠关闭网卡".into()),
        "nic:linux_pm" => Some("锁定网卡 PCIe/USB 运行时常供电 (power/control=on)".into()),
        "nic:ethtool_coalesce" => Some("关闭网卡收发中断合并 (rx/tx-usecs=0)".into()),
        "nic:ethtool_eee" => Some("关闭网卡硬件 EEE".into()),
        "nic:ethtool_pause" => Some("关闭网卡硬件流控".into()),
        "plan:usb_selective_suspend" => Some("禁用电源计划 USB 选择性暂停".into()),
        "plan:pcie_aspm" => Some("关闭电源计划 PCIe 链接节电 (ASPM)".into()),
        "usb:linux_autosuspend" => Some("关闭内核 USB 自动挂起与串口延迟缓冲".into()),
        "nic:restarted" => None,
        _ => None,
    }
}

pub fn parse_optimization_output(
    target: HostOptimizeTarget,
    nic_label: Option<&str>,
    raw: &str,
) -> Result<HostOptimizeOutcome, String> {
    let cleaned = raw.trim_start_matches('\u{feff}').trim();
    let mut lines = cleaned.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return Err("未收到系统配置优化结果".into());
    };
    if let Some(err) = first.strip_prefix("ERR:") {
        return Err(format!("应用系统实时优化失败: {}", err.trim()));
    }
    if first != "OK" {
        return Err(format!("优化返回异常状态: {first}"));
    }

    let mut restarted_nic = false;
    let mut items = Vec::new();
    for tok in lines {
        if tok == "nic:restarted" {
            restarted_nic = true;
            continue;
        }
        if let Some(desc) = describe_token(tok)
            && !items.contains(&desc)
        {
            items.push(desc);
        }
    }

    let prefix = nic_label
        .map(str::trim)
        .filter(|s| !s.is_empty() && target.includes_ethernet())
        .map(|lbl| format!("[{lbl}] "))
        .unwrap_or_default();

    if items.is_empty() {
        let detail = match target {
            HostOptimizeTarget::Ethernet => format!(
                "{prefix}中断节流, EEE, 省电模式, PCIe ASPM 与 USB 选择性暂停均已关闭, 无需重复修改"
            ),
            HostOptimizeTarget::Usb => {
                "USB 选择性暂停, PCIe ASPM, 控制器节电管理与串口延迟定时器均已处于低延迟状态".into()
            }
            HostOptimizeTarget::All => {
                format!("{prefix}网卡驱动节电项, PCIe ASPM 与 USB 电源策略均已处于低延迟状态")
            }
        };
        return Ok(HostOptimizeOutcome::AlreadyOptimal {
            title: target.title_already_optimal().into(),
            summary: detail,
        });
    }

    let joined = items.join(", ");
    let suffix = if restarted_nic {
        " (已自动重启网卡生效)"
    } else {
        ""
    };
    Ok(HostOptimizeOutcome::Applied {
        title: target.title_applied().into(),
        summary: format!("{prefix}已完成 {} 项优化: {joined}{suffix}", items.len()),
        items,
        restarted_nic,
    })
}

pub fn optimize_host_realtime(
    target: HostOptimizeTarget,
    ethernet_nic: &str,
    nic_label: Option<&str>,
    elevated: bool,
) -> Result<HostOptimizeOutcome, String> {
    if std::env::var_os("RTLINK_VIRTUAL").is_some() {
        return parse_optimization_output(target, nic_label, "OK\n");
    }
    #[cfg(target_os = "windows")]
    {
        optimize_windows(target, ethernet_nic, nic_label, elevated)
    }
    #[cfg(target_os = "linux")]
    {
        optimize_linux(target, ethernet_nic, nic_label, elevated)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = (ethernet_nic, elevated);
        Ok(HostOptimizeOutcome::AlreadyOptimal {
            title: target.title_already_optimal().into(),
            summary: "当前平台已默认启用 BPF 即时收包与用户交互级低延迟调度, 无需额外驱动项配置"
                .into(),
        })
    }
}

#[cfg(target_os = "windows")]
const WINDOWS_OPTIMIZE_PS1: &str = r#"param(
    [string]$Target = "all",
    [string]$Guid = "",
    [string]$OutFile = ""
)
$ErrorActionPreference = 'SilentlyContinue'
$tokens = New-Object System.Collections.Generic.List[string]
function Add-Tag([string]$t) {
    if (-not $tokens.Contains($t)) { [void]$tokens.Add($t) }
}

try {
    if ($Target -eq 'ethernet' -or $Target -eq 'all') {
        $targetGuids = New-Object System.Collections.Generic.List[string]
        if ($Guid -and $Guid.Length -eq 38) {
            [void]$targetGuids.Add($Guid.ToUpper())
        } else {
            Get-NetAdapter -Physical | Where-Object {
                $_.InterfaceGuid -and ($_.MediaType -eq '802.3' -or $_.PhysicalMediaType -match '802\.3')
            } | ForEach-Object {
                $g = $_.InterfaceGuid.ToString().ToUpper()
                if (-not $g.StartsWith('{')) { $g = '{' + $g + '}' }
                if (-not $targetGuids.Contains($g)) { [void]$targetGuids.Add($g) }
            }
        }

        if ($targetGuids.Count -gt 0) {
            $cls = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}'
            $restartedAny = $false
            Get-ChildItem -Path $cls | ForEach-Object {
                $p = $_.PSPath
                $props = Get-ItemProperty -Path $p
                if ($props -and $props.NetCfgInstanceId) {
                    $curGuid = $props.NetCfgInstanceId.ToString().ToUpper()
                    if ($targetGuids.Contains($curGuid)) {
                        $nicChanged = $false
                        $rules = @(
                            @('*InterruptModeration', '0', 'nic:interrupt_moderation'),
                            @('*EEE', '0', 'nic:eee'),
                            @('EEELinkAdvertisement', '0', 'nic:eee'),
                            @('AdvancedEEE', '0', 'nic:eee'),
                            @('PowerSavingMode', '0', 'nic:power_saving'),
                            @('EnableGreenEthernet', '0', 'nic:green_ethernet'),
                            @('ULPMode', '0', 'nic:ulp'),
                            @('*FlowControl', '0', 'nic:flow_control'),
                            @('*SelectiveSuspend', '0', 'nic:selective_suspend')
                        )
                        foreach ($r in $rules) {
                            $k = $r[0]; $v = $r[1]; $tag = $r[2]
                            $exists = ($props.PSObject.Properties.Name -contains $k) -or (Test-Path (Join-Path $p "Ndi\params\$k"))
                            if ($exists) {
                                $cur = [string]$props.$k
                                if ($cur -ne $v) {
                                    Set-ItemProperty -Path $p -Name $k -Value $v -Type String
                                    Add-Tag $tag
                                    $nicChanged = $true
                                }
                            }
                        }
                        $pnp = if ($props.PSObject.Properties.Name -contains 'PnPCapabilities') { [int]$props.PnPCapabilities } else { 0 }
                        if (($pnp -band 0x10) -eq 0) {
                            $nextPnp = ($pnp -bor 0x18)
                            Set-ItemProperty -Path $p -Name 'PnPCapabilities' -Value $nextPnp -Type DWord
                            Add-Tag 'nic:pnp_power'
                            $nicChanged = $true
                        }
                        if ($nicChanged) {
                            $adp = Get-NetAdapter | Where-Object {
                                $_.InterfaceGuid -and ($_.InterfaceGuid.ToString().ToUpper() -eq $curGuid -or ('{' + $_.InterfaceGuid.ToString().ToUpper() + '}') -eq $curGuid)
                            }
                            if ($adp) {
                                Restart-NetAdapter -InputObject $adp -Confirm:$false
                                $restartedAny = $true
                                for ($w = 0; $w -lt 25; $w++) {
                                    Start-Sleep -Milliseconds 120
                                    $chk = Get-NetAdapter -Name $adp.Name
                                    if ($chk -and $chk.AdminStatus -eq 1 -and $chk.Status -ne 'Disabled') { break }
                                }
                            }
                        }
                    }
                }
            }
            if ($restartedAny) { Add-Tag 'nic:restarted' }
        }
    }

    $planUpdated = $false
    $usbQuery = (powercfg /QUERY SCHEME_CURRENT 2a737441-1930-4402-8d77-b2bebba308a3 48e6b7a6-50f5-4782-a5d4-53bb8f07e226) -join "`n"
    $usbMatches = [regex]::Matches($usbQuery, '0x([0-9a-fA-F]{8})')
    $usbNeedOff = $false
    foreach ($m in $usbMatches) {
        if ([Convert]::ToInt64($m.Groups[1].Value, 16) -ne 0) { $usbNeedOff = $true }
    }
    if ($usbNeedOff) {
        [void](powercfg /SETACVALUEINDEX SCHEME_CURRENT 2a737441-1930-4402-8d77-b2bebba308a3 48e6b7a6-50f5-4782-a5d4-53bb8f07e226 0)
        [void](powercfg /SETDCVALUEINDEX SCHEME_CURRENT 2a737441-1930-4402-8d77-b2bebba308a3 48e6b7a6-50f5-4782-a5d4-53bb8f07e226 0)
        Add-Tag 'plan:usb_selective_suspend'
        $planUpdated = $true
    }

    $aspmQuery = (powercfg /QUERY SCHEME_CURRENT 501a4d13-42af-4429-9fd1-a8218c268e20 ee12f906-d277-404b-b6da-e5fa1a576df5) -join "`n"
    $aspmMatches = [regex]::Matches($aspmQuery, '0x([0-9a-fA-F]{8})')
    $aspmNeedOff = $false
    foreach ($m in $aspmMatches) {
        if ([Convert]::ToInt64($m.Groups[1].Value, 16) -ne 0) { $aspmNeedOff = $true }
    }
    if ($aspmNeedOff) {
        [void](powercfg /SETACVALUEINDEX SCHEME_CURRENT 501a4d13-42af-4429-9fd1-a8218c268e20 ee12f906-d277-404b-b6da-e5fa1a576df5 0)
        [void](powercfg /SETDCVALUEINDEX SCHEME_CURRENT 501a4d13-42af-4429-9fd1-a8218c268e20 ee12f906-d277-404b-b6da-e5fa1a576df5 0)
        Add-Tag 'plan:pcie_aspm'
        $planUpdated = $true
    }
    if ($planUpdated) {
        [void](powercfg /SETACTIVE SCHEME_CURRENT)
    }

    $wmiCount = 0
    Get-WmiObject -Namespace root\wmi -Class MSPower_DeviceEnable | ForEach-Object {
        if ($_.Enable -eq $true -and $_.InstanceName -match '^(USB\\|PCI\\)') {
            $_.Enable = $false
            [void]$_.Put()
            $wmiCount++
        }
    }
    if ($wmiCount -gt 0) { Add-Tag ("usb:wmi_power:" + $wmiCount) }

    if ($Target -eq 'usb' -or $Target -eq 'all') {
        $devCount = 0
        $usbEnum = 'HKLM:\SYSTEM\CurrentControlSet\Enum\USB'
        $vidPattern = 'VID_(1366|0483|0D28|C251|1FC9|2E8A|0471|3068|1D50|0403|10C4|1A86|067B|0BDA|0B95)'
        if (Test-Path $usbEnum) {
            Get-ChildItem -Path $usbEnum | Where-Object { $_.PSChildName -match $vidPattern } | ForEach-Object {
                Get-ChildItem -Path $_.PSPath | ForEach-Object {
                    $dp = Join-Path $_.PSPath 'Device Parameters'
                    if (Test-Path $dp) {
                        $dpProps = Get-ItemProperty -Path $dp
                        $touched = $false
                        foreach ($k in @('EnhancedPowerManagementEnabled', 'SelectiveSuspendEnabled', 'DeviceSelectiveSuspended')) {
                            if ($dpProps -and ($dpProps.PSObject.Properties.Name -contains $k) -and ([int]$dpProps.$k -ne 0)) {
                                Set-ItemProperty -Path $dp -Name $k -Value 0 -Type DWord
                                $touched = $true
                            }
                        }
                        if ($touched) { $devCount++ }
                    }
                }
            }
        }
        if ($devCount -gt 0) { Add-Tag ("usb:dev_registry:" + $devCount) }

        $ftdiCount = 0
        $ftdiEnum = 'HKLM:\SYSTEM\CurrentControlSet\Enum\FTDIBUS'
        if (Test-Path $ftdiEnum) {
            Get-ChildItem -Path $ftdiEnum | ForEach-Object {
                Get-ChildItem -Path $_.PSPath | ForEach-Object {
                    $dp = Join-Path $_.PSPath 'Device Parameters'
                    if (Test-Path $dp) {
                        $dpProps = Get-ItemProperty -Path $dp
                        if ($dpProps -and ($dpProps.PSObject.Properties.Name -contains 'LatencyTimer') -and ([int]$dpProps.LatencyTimer -gt 1)) {
                            Set-ItemProperty -Path $dp -Name 'LatencyTimer' -Value 1 -Type DWord
                            $ftdiCount++
                        }
                    }
                }
            }
        }
        if ($ftdiCount -gt 0) { Add-Tag ("usb:ftdi_latency:" + $ftdiCount) }
    }

    $outLines = New-Object System.Collections.Generic.List[string]
    [void]$outLines.Add('OK')
    foreach ($t in $tokens) { [void]$outLines.Add($t) }
    if ($OutFile) {
        [System.IO.File]::WriteAllLines($OutFile, $outLines, [System.Text.Encoding]::ASCII)
    }
} catch {
    if ($OutFile) {
        [System.IO.File]::WriteAllText($OutFile, ('ERR:' + $_.Exception.Message), [System.Text.Encoding]::UTF8)
    }
    exit 1
}
"#;

#[cfg(target_os = "windows")]
fn windows_powershell_path() -> std::path::PathBuf {
    if let Some(root) = std::env::var_os("SystemRoot") {
        let candidate = std::path::PathBuf::from(root)
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe");
        if candidate.is_file() {
            return candidate;
        }
    }
    std::path::PathBuf::from("powershell.exe")
}

#[cfg(target_os = "windows")]
fn temp_work_paths() -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let dir = std::env::temp_dir().join("rtlink");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建临时目录: {e}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let script = dir.join(format!("host-opt-{pid}-{stamp}.ps1"));
    let out = dir.join(format!("host-opt-{pid}-{stamp}.out"));
    Ok((script, out))
}

#[cfg(target_os = "windows")]
struct TempFileGuard(std::path::PathBuf, std::path::PathBuf);

#[cfg(target_os = "windows")]
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(&self.1);
    }
}

#[cfg(target_os = "windows")]
fn optimize_windows(
    target: HostOptimizeTarget,
    ethernet_nic: &str,
    nic_label: Option<&str>,
    elevated: bool,
) -> Result<HostOptimizeOutcome, String> {
    let guid = if target.includes_ethernet() {
        extract_valid_guid(ethernet_nic).unwrap_or_default()
    } else {
        String::new()
    };
    let target_arg = match target {
        HostOptimizeTarget::Ethernet => "ethernet",
        HostOptimizeTarget::Usb => "usb",
        HostOptimizeTarget::All => "all",
    };

    let (script_path, out_path) = temp_work_paths()?;
    let _cleanup = TempFileGuard(script_path.clone(), out_path.clone());
    std::fs::write(&script_path, WINDOWS_OPTIMIZE_PS1)
        .map_err(|e| format!("无法写入优化脚本: {e}"))?;

    let ps_exe = windows_powershell_path();
    if elevated {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let status = std::process::Command::new(&ps_exe)
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(&script_path)
            .arg("-Target")
            .arg(target_arg)
            .arg("-Guid")
            .arg(&guid)
            .arg("-OutFile")
            .arg(&out_path)
            .status()
            .map_err(|e| format!("启动系统配置进程失败: {e}"))?;
        if !out_path.is_file() && !status.success() {
            return Err(format!("系统配置脚本执行失败 (退出码 {:?})", status.code()));
        }
    } else {
        match run_elevated_powershell(&ps_exe, &script_path, target_arg, &guid, &out_path)? {
            ElevatedRun::Completed => {}
            ElevatedRun::Cancelled => return Ok(HostOptimizeOutcome::Cancelled),
        }
    }

    let raw = std::fs::read_to_string(&out_path)
        .map_err(|_| "未读取到管理员配置进程输出, 请确认系统 PowerShell 可用".to_owned())?;
    parse_optimization_output(target, nic_label, &raw)
}

#[cfg(target_os = "windows")]
enum ElevatedRun {
    Completed,
    Cancelled,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct WinShellExecuteInfoW {
    cb_size: u32,
    f_mask: u32,
    hwnd: *mut std::ffi::c_void,
    lp_verb: *const u16,
    lp_file: *const u16,
    lp_parameters: *const u16,
    lp_directory: *const u16,
    n_show: i32,
    h_inst_app: *mut std::ffi::c_void,
    lp_id_list: *mut std::ffi::c_void,
    lp_class: *const u16,
    hkey_class: *mut std::ffi::c_void,
    dw_hot_key: u32,
    h_icon_or_monitor: *mut std::ffi::c_void,
    h_process: *mut std::ffi::c_void,
}

#[cfg(target_os = "windows")]
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteExW(exec_info: *mut WinShellExecuteInfoW) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn GetLastError() -> u32;
}

#[cfg(target_os = "windows")]
fn quote_ps_file_arg(path: &Path) -> Result<String, String> {
    let raw = path.to_str().ok_or("临时目录路径包含非 UTF-8 字符")?;
    if raw.contains('"') {
        return Err("临时路径包含非法引号字符".into());
    }
    Ok(format!("\"{raw}\""))
}

#[cfg(target_os = "windows")]
fn run_elevated_powershell(
    ps_exe: &Path,
    script_path: &Path,
    target_arg: &str,
    guid: &str,
    out_path: &Path,
) -> Result<ElevatedRun, String> {
    use std::os::windows::ffi::OsStrExt;
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SEE_MASK_FLAG_NO_UI: u32 = 0x0000_0400;
    const ERROR_CANCELLED: u32 = 1223;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;

    let params_str = format!(
        "-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File {} -Target {} -Guid \"{}\" -OutFile {}",
        quote_ps_file_arg(script_path)?,
        target_arg,
        guid,
        quote_ps_file_arg(out_path)?
    );
    let verb: Vec<u16> = std::ffi::OsStr::new("runas")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let file: Vec<u16> = ps_exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let params: Vec<u16> = std::ffi::OsStr::new(&params_str)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut sei = WinShellExecuteInfoW {
        cb_size: std::mem::size_of::<WinShellExecuteInfoW>() as u32,
        f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        hwnd: std::ptr::null_mut(),
        lp_verb: verb.as_ptr(),
        lp_file: file.as_ptr(),
        lp_parameters: params.as_ptr(),
        lp_directory: std::ptr::null(),
        n_show: 0,
        h_inst_app: std::ptr::null_mut(),
        lp_id_list: std::ptr::null_mut(),
        lp_class: std::ptr::null(),
        hkey_class: std::ptr::null_mut(),
        dw_hot_key: 0,
        h_icon_or_monitor: std::ptr::null_mut(),
        h_process: std::ptr::null_mut(),
    };

    let ok = unsafe { ShellExecuteExW(&mut sei) };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err == ERROR_CANCELLED {
            return Ok(ElevatedRun::Cancelled);
        }
        return Err(format!("请求管理员权限失败 (Win32 错误码 {err})"));
    }
    if !sei.h_process.is_null() {
        let wait_rc = unsafe { WaitForSingleObject(sei.h_process, 60_000) };
        unsafe {
            let _ = CloseHandle(sei.h_process);
        }
        if wait_rc == WAIT_TIMEOUT {
            return Err("等待网卡与 USB 配置优化完成超时".into());
        }
    }
    Ok(ElevatedRun::Completed)
}

#[cfg(target_os = "linux")]
const LINUX_OPTIMIZE_SH: &str = r#"#!/bin/sh
TARGET="$1"
IFACE="$2"
OUT="$3"
echo "OK" > "$OUT"

if [ "$TARGET" = "ethernet" ] || [ "$TARGET" = "all" ]; then
    if [ -n "$IFACE" ] && [ -d "/sys/class/net/$IFACE" ]; then
        PM="/sys/class/net/$IFACE/device/power/control"
        if [ -f "$PM" ] && [ "$(cat "$PM" 2>/dev/null)" != "on" ]; then
            echo on > "$PM" 2>/dev/null && echo "nic:linux_pm" >> "$OUT"
        fi
        if command -v ethtool >/dev/null 2>&1; then
            ethtool -C "$IFACE" rx-usecs 0 tx-usecs 0 >/dev/null 2>&1 && echo "nic:ethtool_coalesce" >> "$OUT"
            ethtool --set-eee "$IFACE" eee off >/dev/null 2>&1 && echo "nic:ethtool_eee" >> "$OUT"
            ethtool -A "$IFACE" rx off tx off >/dev/null 2>&1 && echo "nic:ethtool_pause" >> "$OUT"
        fi
    fi
fi

USB_CHANGED=0
if [ -f /sys/module/usbcore/parameters/autosuspend ]; then
    if [ "$(cat /sys/module/usbcore/parameters/autosuspend 2>/dev/null)" != "-1" ]; then
        echo -1 > /sys/module/usbcore/parameters/autosuspend 2>/dev/null && USB_CHANGED=1
    fi
fi
for c in /sys/bus/usb/devices/*/power/control; do
    if [ -f "$c" ] && [ "$(cat "$c" 2>/dev/null)" = "auto" ]; then
        echo on > "$c" 2>/dev/null && USB_CHANGED=1
    fi
done
for lt in /sys/bus/usb-serial/devices/*/latency_timer; do
    if [ -f "$lt" ] && [ "$(cat "$lt" 2>/dev/null)" != "1" ]; then
        echo 1 > "$lt" 2>/dev/null && USB_CHANGED=1
    fi
done
if [ "$USB_CHANGED" = "1" ]; then
    echo "usb:linux_autosuspend" >> "$OUT"
fi
chmod 644 "$OUT" 2>/dev/null || true
"#;

#[cfg(target_os = "linux")]
fn optimize_linux(
    target: HostOptimizeTarget,
    ethernet_nic: &str,
    nic_label: Option<&str>,
    elevated: bool,
) -> Result<HostOptimizeOutcome, String> {
    use std::process::{Command, Stdio};
    let iface = if target.includes_ethernet() {
        sanitize_linux_ifname(ethernet_nic).unwrap_or_default()
    } else {
        String::new()
    };
    let target_arg = match target {
        HostOptimizeTarget::Ethernet => "ethernet",
        HostOptimizeTarget::Usb => "usb",
        HostOptimizeTarget::All => "all",
    };
    let dir = std::env::temp_dir().join("rtlink");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建临时目录: {e}"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let script_path = dir.join(format!("host-opt-{pid}-{stamp}.sh"));
    let out_path = dir.join(format!("host-opt-{pid}-{stamp}.out"));
    std::fs::write(&script_path, LINUX_OPTIMIZE_SH)
        .map_err(|e| format!("无法写入优化脚本: {e}"))?;

    let run_res = if elevated || unsafe { libc::geteuid() == 0 } {
        Command::new("sh")
            .arg(&script_path)
            .arg(target_arg)
            .arg(&iface)
            .arg(&out_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    } else if Command::new("sudo")
        .args(["-n", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
    {
        Command::new("sudo")
            .arg("-n")
            .arg("sh")
            .arg(&script_path)
            .arg(target_arg)
            .arg(&iface)
            .arg(&out_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    } else if std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
    {
        Command::new("pkexec")
            .arg("sh")
            .arg(&script_path)
            .arg(target_arg)
            .arg(&iface)
            .arg(&out_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    } else {
        let _ = std::fs::remove_file(&script_path);
        return Err("当前环境需要 root 或 sudo 权限才能修改网卡与 USB 内核电源策略".into());
    };

    let _ = std::fs::remove_file(&script_path);
    match run_res {
        Ok(st) if matches!(st.code(), Some(126 | 127)) => {
            let _ = std::fs::remove_file(&out_path);
            return Ok(HostOptimizeOutcome::Cancelled);
        }
        Ok(_) => {}
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            return Err(format!("启动系统优化命令失败: {e}"));
        }
    }
    let raw = std::fs::read_to_string(&out_path);
    let _ = std::fs::remove_file(&out_path);
    let raw = raw.map_err(|_| "未获取到优化执行结果, 请检查管理员授权".to_owned())?;
    parse_optimization_output(target, nic_label, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_windows_guid_and_linux_ifname_strictly() {
        assert_eq!(
            extract_valid_guid(r"\Device\NPF_{0ecad68b-4dd4-4544-a307-b68e62d45222}"),
            Some("{0ECAD68B-4DD4-4544-A307-B68E62D45222}".to_owned())
        );
        assert_eq!(
            extract_valid_guid("{0ecad68b-4dd4-4544-a307-b68e62d4522z}"),
            None
        );
        assert_eq!(
            extract_valid_guid("{0ecad68b_4dd4_4544_a307_b68e62d45222}"),
            None
        );
        assert_eq!(sanitize_linux_ifname("enp3s0"), Some("enp3s0".to_owned()));
        assert_eq!(sanitize_linux_ifname("eth0.10"), Some("eth0.10".to_owned()));
        assert_eq!(sanitize_linux_ifname("-bad"), None);
        assert_eq!(sanitize_linux_ifname("eth0; rm -rf /"), None);
    }

    #[test]
    fn parses_applied_and_already_optimal_outputs() {
        let applied = parse_optimization_output(
            HostOptimizeTarget::Ethernet,
            Some("以太网 · Realtek 2.5GbE"),
            "\u{feff}OK\nnic:power_saving\nnic:green_ethernet\nplan:pcie_aspm\nplan:usb_selective_suspend\nnic:restarted\n",
        )
        .expect("applied");
        match applied {
            HostOptimizeOutcome::Applied {
                title,
                summary,
                items,
                restarted_nic,
            } => {
                assert_eq!(title, "网卡与 USB 实时配置已优化");
                assert!(restarted_nic);
                assert_eq!(items.len(), 4);
                assert!(summary.contains("[以太网 · Realtek 2.5GbE]"));
                assert!(summary.contains("已自动重启网卡生效"));
            }
            other => panic!("unexpected: {other:?}"),
        }

        let optimal = parse_optimization_output(HostOptimizeTarget::Usb, None, "OK\n")
            .expect("already optimal");
        assert!(matches!(
            optimal,
            HostOptimizeOutcome::AlreadyOptimal { .. }
        ));
    }
}
