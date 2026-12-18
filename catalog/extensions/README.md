# RTStudio 源码库扩展

开发者模式可以修改固件和声明文件。新增功能应随源码库分发，避免依赖上位机源码变动。用 `studio_find`、`studio_read` 对照本库相近实现，使用 `studio_manual` 查阅用户提供的资料。手册缺页、接口不明确时，先列出影响兼容性的缺失信息。所有改动先暂存并用 `studio_check` 检查。用户核对后点击「应用变更」，RTStudio 写回工作目录，通知 RTCode 刷新配置。此操作不会提交 Git、运行构建命令或改写已连接设备。

## 运行时界面

只调整配色、页面列数、卡片顺序或间距时，使用 `catalog/ui.json`。先用 studio_read 读取现有配色和目标页的分组名，使用 studio_edit 做最小修改。保留未涉及的设置。界面描述不接受脚本、菜单命令和设备操作。

- colors 的每个值都是两个 #RRGGBB 字符串，依次用于浅色和深色外观。只使用文件已有的颜色名。更换主色时同步考虑 PRIMARY_HOVER、PRIMARY_FG、PRIMARY_BORDER、BRAND_INK、BRAND_SOFT 和 BRAND_BORDER，保持文字和底色易于区分。故障、警告和操作危险色独立。
- layout 可调整 sidebarWidth（156 到 260）、tocWidth（128 到 240）、columnMinWidth（660 到 1080）、columnMaxWidth（不小于最小宽度且最多 1800）、gap（4 到 32）、pagePadding（4 到 36）、rowPadding（2 到 12）。宽度与间距均按逻辑像素计。
- layout.pages 以配置页 id 为键。columns 设为 1 时单列，设为 2 时宽度足够才分栏。secondColumn 填右列第一张卡片的标题。order 为按阅读顺序排列的标题数组，无标题块用 kind，例如 kpi_grid。未列出的卡片保留原顺序追加，不会丢失字段。查看 `catalog/templates/joint-module.rtstudio.json` 获取现有页面和标题。
- 点击「预览界面」在当前窗口查看暂存效果，切换到配置页也能观察。「还原」撤销预览，「应用变更」把已核对的版本保存到库。外部编辑器保存的界面配置会自动刷新，无法解析时保留上一次有效设置。
- 仅当现有声明无法表达用户需求时，再说明哪些部分需要开发新的原生组件。修改固件 C 文件仍需重新编译固件。

## 配置卡片与算法

每个功能用一个 `catalog/extensions/<id>.json` 文件。下例在配置页「滤波器」增加开关和频率。把这个示例作为格式参考，不要直接把示例文件装进用户的源码库。

```json
{
  "schema": 1,
  "id": "notch",
  "title": "陷波滤波器",
  "page": "algo-filter",
  "fields": [
    {"key":"enable","label":"启用","type":"boolean","default":false},
    {"key":"hz","label":"中心频率","type":"number","unit":"Hz","min":1,"max":200,"default":50},
    {"key":"order","label":"阶数","type":"select","default":2,"options":[{"label":"二阶","value":2},{"label":"四阶","value":4}]}
  ]
}
```

- page 对应 `catalog/templates/joint-module.rtstudio.json` 中配置页的 id。例如 actuator、board、algo-filter、algo-compensator、algo-current。卡片随配置页显示。没有独立设置时用空的 fields 数组。
- id 和 key 使用字母开头的 ASCII 标识符，可包含数字及下划线。生成宏名时会转大写，注意避免重名。number 和 integer 必须给出 min、max。select 的 value 为整数。所有字段都需要 default。选择的值随工程保存在 firmware.extensions 下。
- FOC 生成阶段会输出 `firmware/hardware/board/config/rt_extensions.h`。示例对应 RT_EXT_NOTCH_ENABLE、RT_EXT_NOTCH_HZ、RT_EXT_NOTCH_ORDER。用双引号 include 该文件，在固件 C 代码中读取宏。实现算法初始化、复位、采样周期和调用位置，保证默认关闭时保留原行为。新建的编译单元和头文件在 `codebase/library.json` 登记，path 相对 codebase。参考相邻条目的 moduleId、layer、feature、vendor。请同步添加离线测试。不要编辑旧工程的生成目录。
- 这些是构建时配置。已有的 SDO、PDO、校准和保护语义保持独立。新硬件与算法不得擅自取消故障保护或更改原有型号的编号。

## 传感器

在上述扩展中增加 device 对象。参考 `catalog/project_options.json` 的 devices 数组，复制相近设备的字段结构并逐项按手册核实，特别是接口、资源、引脚、波特率、帧布局、量纲和校验。不要复制原设备的名称和别名。

- category 取 torque 或 encoder，prefix 分别为 torqueSensor 或 motorEncoder。id 使用唯一小写 C 标识符，和源码清单 vendor 一致。title 填写型号，model 对应 parameters 内的 torqueSensorModel 或 motorEncoderModel。aliases 必须包含 model。resources 为数组。
- wireId 为设备通道诊断返回的型号编号，力矩传感器从 5 开始，编码器从 3 开始，最大 255。应避免与现有定义冲突。可提供 reportHz 和 statusBits，后者是包含 mask、text 及可选 faultMask 的对象数组。需要反作用力矩标零模型时设置 reactionTorque 为 true。
- 力矩传感器使用已支持的 RS485 帧收发与 TorqueSensorDriver 接口。在 `codebase/firmware/hardware/board/drivers/torque_sensor` 实现 torque_sensor_driver_<id>，驱动的 model 取同一 wireId。按工程选型编译，不占用已有可运行时切换的 1 到 3 号 SDO 槽。编码器须遵循对应平台已有的板级配置与编码器驱动接口。
- 适配时对照 `applications/firmware/src/generator` 的约束和当前目标平台。新增帧解析、缩放、诊断、丢帧处理和采样测试都要落实到固件端。不要绕开现有生成检查。

## MCU 和平台

同族 MCU 可参考 `catalog/mcus`、`catalog/boards` 增加能力及板级预设。新平台使用 `catalog/platforms/<id>.json` 的 generic 接口，参照 psc3.json，匹配的 MCU 文件提供精确型号、架构、核心、时钟、路由和存储布局。按手册校验内存区、调试地址、启动文件、链接脚本、工具链、SDK、引脚和平台约束。平台源文件放到 codebase，保持与已有通用平台相同的相对路径规则，注册到 library.json。选择对应的 MCU 和板卡后按常规流程构建固件。

现有通用构建后端支持规定接口内的单核 ARM 和 RISC-V。未知指令集、专用多核构建后端、全新的原生交互控件等超出扩展能力时，应明确指出限制。不得用占位实现声称已经完成。
