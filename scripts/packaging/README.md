# Windows 安装与组件更新

## 首次安装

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
