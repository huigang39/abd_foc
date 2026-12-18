# 安装与组件更新

## ABD-FOC 公开版

公开版使用独立的 [ABD-FOC-Releases](https://github.com/huigang39/ABD-FOC-Releases/releases)。RTStudio、RTCode、RTLink、RTScope 和配置目录按整套版本切换。设备固件需手动更新。「帮助 → 组件管理」支持分别在线安装公开源码库、STM32H7 和 HPM5E 固件构建所需的 SDK 文件，并保留本地 ZIP 和目录导入。直接导入的目录需保留在原位置。PSC3 需另行获取匹配的板级支持包，EtherCAT SSC 需在官网申请。

### 打包与验证

使用 PowerShell 7、Windows x64 Rust 工具链和 Inno Setup。将发布者的签名密钥 `ABD-FOC-Releases.pk8` 和开发者密码校验文件 `developer.verifier` 保存在当前用户目录的 `.abd-foc-release` 下（兼容旧路径 `.rtstudio-release/RTStudio-Releases.pk8` 与 `.rtstudio-release/developer.verifier`），另做安全备份。开发者密码只用于本机界面访问控制。校验文件为 16 字节随机盐与 32 字节 PBKDF2-HMAC-SHA256 结果拼接后做 Base64 编码，使用 600000 次迭代。构建机可通过 `RTSTUDIO_VERIFIER_FILE` 指定校验文件。签名私钥须与首版内置公钥配对。

```powershell
./scripts/packaging/package_public.ps1 -Version 0.2.6
python tests/rtstudio/release_upgrade.py --stable 0.2.5 --candidate 0.2.6 --reinstall
python tests/rtstudio/release_upgrade.py --stable 0.2.5 --candidate 0.2.6
```

检查 `dist/RTStudio/v<版本>` 的安装包、更新 ZIP、三个组件 ZIP、`app-update.json`、`components.json` 和 `SHA256SUMS.txt`。用这八个文件在发布仓库创建草稿，核对远端 SHA-256 后发布。每个正式版均需包含两份签名清单。安装包名为 `ABD-FOC-<版本>-windows-x64-setup.exe`，应用更新包名为 `ABD-FOC-<版本>-windows-x64.zip`。发布前核对签名清单的 `archive`、GitHub 附件文件名和 `SHA256SUMS.txt` 一致。

`public_components.py` 按 `codebase/library.json` 的文件清单打包源码库，核对审核过的源码摘要，并按上游提交和 Git 对象校验厂商文件。需要 Git、Python、gh 和 curl。发布前核实脚本中的摘要、提交及许可范围，并用生成的组件包实际编译工程。发布后执行 `python tests/rtstudio/release_components.py <payload目录> --online` 测试在线安装。各版本使用不同标签，预发布版本标记为 prerelease。安装程序提供 SHA-256 校验，更新清单使用 Ed25519 签名。每次启动切换前，程序会核对已暂存文件，启动后检查三个服务。失败时保留上个可用版本并暂停自动更新。

### macOS 打包

在 Apple Silicon 或 Intel macOS 上使用原生 Rust 工具链与系统工具（`sips`、`iconutil`、`codesign`、`ditto`、`hdiutil`）打包：

```bash
./scripts/packaging/package_macos.sh --version 0.2.16
```

输出位于 `dist/ABD-FOC/v<版本>`，包含 `ABD-FOC-<版本>-macos-<arch>.dmg`、`ABD-FOC-<版本>-macos-<arch>.zip` 与 `SHA256SUMS-macos-<arch>.txt`。未配置 Apple Developer ID 证书时使用 ad-hoc 签名，首次打开可在访达中右键「打开」或执行 `xattr -cr /Applications/ABD-FOC.app`。

### 升级和回退

v0.2.6 起，组件管理中的版本下拉框列出当前安装、保留在本机的版本和签名清单提供的在线版本。选择本机版本后点击「切换版本」，切换前会验证组件目录。旧版本记录来自本机的 `build-paths.json`，直接导入的目录仍需保留。当前编译器要求源码库至少为 2.8.0，首次电角度零位校准的修复需要 2.8.1。

从 v0.2.4 及更早版本升级至 v0.2.5 时，请先退出旧版，运行新版安装程序覆盖安装一次。旧更新器使用固定的 ZIP 名称，无法下载新名称的文件。新版仍能读取早期签名清单和原名离线包。安装程序保留已选安装目录，在创建 ABD-FOC 入口后清理指向同一程序且不带命令行参数的旧默认快捷方式。

稳定版默认在成功启动后检查更新，两次自动检查至少间隔 12 小时。后台下载完成后，下次启动才切换。「组件管理」支持检查新版、暂停、取消切换、离线更新及切回上一版。离线更新选择与 ZIP 同目录的 `app-update.json`。回退后需手动恢复自动更新。工程、用户设置和设备数据独立于程序目录。工程首次变更保存前会按运行版本保留原文件在工程同级的 `.rtstudio-backups`。

在线验证使用隔离用户目录。以下命令示范下一个版本的验证方式。使用 v0.2.5 或更高版本作为起点，将示例中的目标版本替换为实际发布的最新正式版。

```powershell
python tests/rtstudio/release_upgrade.py --online --stable 0.2.5 --candidate 0.2.6
python tests/rtstudio/release_upgrade.py --background --stable 0.2.5 --candidate 0.2.6
```

## 内部全量安装

`package_windows.ps1` 默认输出完整的 x64 安装 EXE、单独的 App 更新 EXE、源码库和四个 SDK ZIP、SHA-256 校验文件及两份清单。完整安装程序已包含这些组件，安装电脑只需拿到 `*-setup.exe`。构建前准备已缓存的 Cargo 依赖、J-Link、带有效签名的 Npcap 安装程序、Arm 与 RISC-V 工具链、各平台 SDK 和 Inno Setup 6.5 或更高版本。缺少简体中文语言文件时可通过 `-ChineseLanguageFile` 指定。

```powershell
./scripts/packaging/package_windows.ps1 -NpcapInstallerPath $npcap -EthercatSscDirectory $ssc -ChineseLanguageFile $isl
```

`-Portable` 生成精简 ZIP，配合 `-IncludeBuildEnvironment` 可另生成带 GCC 的离线版。两种 ZIP 均可通过 **帮助 → 组件管理** 导入独立组件。

## 安装时的文件选择

默认安装覆盖 STM32H7、HPM5E 和 PSC3 的固件构建。三套编译器、C 和汇编所需的文件、调试工具、所有平台 SDK、EtherCAT SSC 和源码库都会安装。C++、Fortran、离线手册等附加文件保留在同一个 EXE 里，选中 **附加工具链文件** 即可安装。之后需要补装时，重新运行完整安装程序并勾选该项即可。覆盖安装时，取消勾选不会删除已安装的文件。

`installer_toolchains.ps1` 用原始工具链清单生成两组文件，每种安装选择都有对应的 `runtime/build-files.json` 和校验值。可选组在安装包末尾使用单独的压缩流，跳过它无需解压。工具链以外的组件仍使用相同的 ZIP 包。只更新 RTStudio 和三个命令行工具 时，使用 `*-app-update.exe` 可以跳过编译器、驱动、源码库和 SDK。

完整安装包覆盖安装时，先将安装目录下的旧 `codebase` 改名为 `codebase-backup-年月日-时分秒`，再写入新版源码，避免已迁移的文件混入新版清单。备份失败会停止安装，安装过程中取消或出错时会尝试还原旧目录。仅更新 App 不会移动源码库。通过组件管理导入的用户级源码库仍优先生效。

## 发布更新

| 文件 | 作用 |
| --- | --- |
| `latest.json` | 完整安装程序的版本、地址、大小和 SHA-256 |
| `components.json` | 各组件的独立版本、地址、大小和 SHA-256 |
| `*-app-update.exe` | RTStudio、三个命令行工具、目录模板和配套资源，安装到原目录 |
| `ABD-FOC-Codebase-*.zip` | 源码库，根目录包含 `library.json` |
| `ABD-FOC-SDK-*.zip` | 每个压缩包对应一个 SDK 或 EtherCAT SSC |

安装目录的 `update-source.json` 指定清单地址。默认从本仓库 GitHub Releases 读取 `components.json`。自建发布服务可用 `-UpdateUrl` 指定 `latest.json`，组件清单位于同一目录。下载地址必须是与组件清单同源的 HTTPS 地址，重定向也需使用 HTTPS。先确认组件文件可以下载，再发布清单。脚本只在本机生成文件。对外发布前应确认各第三方组件的分发授权，尤其是 [Npcap](https://npcap.com/#licensing)、J-Link、Arm Compiler 6 和 EtherCAT SSC。构建记录 `*.exe.json` 含本机路径，无需对外发布。

只更新一个组件时，可将上一版的 `components.json` 作为基础，并指定这次发布的版本和资源目录。保留旧版文件的下载地址，以便清单继续引用未变化的组件。

```powershell
./scripts/packaging/package_components.ps1 -Components hpm5e -Version 1.12.2 -HpmSdkDirectory $hpm -PreviousManifest $previous -DownloadBaseUrl $releaseDirectory -OutputDirectory dist/hpm-update
```

`-Components` 接受 `codebase`、`stm32h7`、`hpm5e`、`psc3` 或 `ethercat-ssc`。不传发布地址时仅生成本地 ZIP 和校验文件。

## 验证

在仓库根目录运行以下测试。工具链测试检查默认与可选文件的分组、压缩流边界和清单校验值。覆盖安装测试通过 Inno Setup 在临时目录中验证首次安装、旧源码备份和模拟中断时的恢复。若 ISCC.exe 不在 PATH 中，给测试脚本传入 `--iscc` 指定编译器路径。组件测试使用隔离的本地用户目录，检查空安装、导入平台前后的工程选择、跨平台切换、重启及异常包回退。

```powershell
./tests/rtstudio/installer_toolchains.ps1
python tests/rtstudio/installer_upgrade.py
python tests/rtstudio/component_import.py target/package-build/x86_64-pc-windows-msvc/release/rtcode.exe dist
```
