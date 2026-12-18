//! A slash selection sets the focus of the conversation. It does not run a
//! command, send a turn, or bypass the normal workbench approval path.
use super::*;
use nsh_base::button;
use nsh_core::element::ElementRef;
use rtstudio_ui::theme::{icon_svg, pal};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Intent {
    Debug,
    Hardware,
    Algorithm,
    Application,
    Data,
}
use Intent::*;

const ITEMS: [Intent; 5] = [Debug, Hardware, Algorithm, Application, Data];

pub(super) fn legacy_task(text: &str) -> Option<(&str, &str)> {
    let (name, body) = text.strip_prefix('「')?.split_once('」')?;
    ITEMS
        .iter()
        .any(|item| item.name() == name)
        .then_some((name, body))
}

impl Intent {
    pub fn name(self) -> &'static str {
        match self {
            Debug => "运行调试",
            Hardware => "硬件开发",
            Algorithm => "算法开发",
            Application => "应用开发",
            Data => "查看数据",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Debug => "关节试转、点动、波形运动和运行测试",
            Hardware => "适配 MCU、驱动板、执行器和传感器",
            Algorithm => "开发控制环、观测器、滤波和补偿算法",
            Application => "开发通信、调度、状态机和故障处理功能",
            Data => "查看实时和历史波形、日志与采样数据",
        }
    }
    fn aliases(self) -> &'static str {
        match self {
            Debug => "debug run motion jog 速度 位置 电流 正反转 试验",
            Hardware => "hardware sensor driver 编码器 平台 接口",
            Algorithm => "algorithm control lugre 辨识 校准",
            Application => "application app 通讯 业务 协议",
            Data => "data history scope plot fft log sqlite 录波 示波器 统计 频谱",
        }
    }
    pub fn developer(self) -> bool {
        matches!(self, Hardware | Algorithm | Application)
    }
    pub fn placeholder(self) -> &'static str {
        match self {
            Debug => "描述关节要怎样运动、持续多久，以及要测试什么",
            Hardware => "描述要适配的芯片、板卡或传感器，可以附上手册",
            Algorithm => "描述要添加或改进的算法、输入输出和验证目标",
            Application => "描述源码库要新增的应用功能、接口和运行逻辑",
            Data => "描述要查看的波形或日志，可指定设备、通道和时间段",
        }
    }
    pub fn prompt(self, request: &str) -> String {
        let focus = match self {
            Debug => {
                "先读当前状态。试转方式不明确时用 studio_ask 让用户选择点动、持续指令或波形，补齐方向、速度、时长等必要条件。不能自行启动。写入和每个设备动作都逐次确认，结果以反馈和采样为准。"
            }
            Hardware => {
                "适配固件源码库，从 codebase/firmware/hardware、平台和板卡定义入手。按资料核对芯片、引脚、接口、单位和时序。存在多种接法或型号时，用 studio_ask 让用户选择实际硬件。"
            }
            Algorithm => {
                "适配固件源码库，从 codebase/firmware/algorithms 入手。核对采样周期、状态、输入输出、单位、参数和测试。目标或方案有取舍时，用 studio_ask 让用户选择优先指标和验收条件。"
            }
            Application => {
                "适配固件源码库，从 codebase/firmware/application 入手。核对任务调度、状态转换、通信接口和异常处理。行为或兼容范围有分歧时，用 studio_ask 让用户选择。"
            }
            Data => {
                "只读和展示，不发送运动、校准、写入或烧录指令。泛看历史数据时用 studio_history 的 browse 让用户选录波并绘图。已有选择时直接沿用。明确的波形用 plot，实时波形和日志可用浮窗。排查方向不明确时先查实际数据，再用 studio_ask 让用户选重点。"
            }
        };
        let integration = if self.developer() {
            "需要修改时同步检查源码注册、选型、配置界面和测试，暂存供用户审阅。"
        } else {
            ""
        };
        format!(
            "当前任务为「{}」。{focus}{integration}\n具体需求如下\n{request}",
            self.name()
        )
    }
}

fn matches_for(text: &str) -> Option<Vec<Intent>> {
    let term = text.strip_prefix(['/', '／'])?;
    if term.contains(char::is_whitespace) || term.contains(['/', '\\']) {
        return None;
    }
    let term = term.to_lowercase();
    let mut items: Vec<_> = ITEMS
        .into_iter()
        .filter(|item| {
            item.name().contains(&term)
                || item.description().to_lowercase().contains(&term)
                || item.aliases().contains(&term)
        })
        .collect();
    items.sort_by_key(|item| !item.name().starts_with(&term));
    Some(items)
}

fn inline(text: &str) -> Option<(Intent, &str)> {
    let (key, request) = text
        .strip_prefix(['/', '／'])?
        .split_once(char::is_whitespace)?;
    Some((
        ITEMS.into_iter().find(|item| item.name() == key)?,
        request.trim_start(),
    ))
}

#[derive(Clone, Copy)]
pub(super) struct Menu {
    chat: Chat,
    field: ElementRef,
    selected: Signal<usize>,
    dismissed: Signal<bool>,
    pub focused: Signal<bool>,
}

impl Menu {
    pub fn new(chat: Chat, field: ElementRef) -> Self {
        let menu = Self {
            chat,
            field,
            selected: signal(0),
            dismissed: signal(false),
            focused: signal(false),
        };
        effect(move || {
            chat.draft.get();
            menu.selected.set(0);
            menu.dismissed.set(false);
        });
        effect(move || {
            if !menu.focused.get()
                || menu.dismissed.get()
                || matches_for(&chat.draft.get()).is_none()
            {
                return;
            }
            let keys = KeyOptions {
                when: nsh_core::keymap::When::Always,
                over_focused: nsh_core::keymap::OverFocused::Always,
                for_focus: true,
                repeat: true,
                ..Default::default()
            };
            for (key, step) in [("up", -1), ("down", 1)] {
                on_key_with(key, keys, move |_| menu.step(step));
            }
            on_key_with("escape", keys, move |_| menu.dismissed.set(true));
        });
        menu
    }
    fn step(self, step: isize) {
        let Some(items) = matches_for(&self.chat.draft.get_untracked()) else {
            return;
        };
        if items.is_empty() {
            return;
        }
        self.selected
            .update(|s| *s = (*s as isize + step).rem_euclid(items.len() as isize) as usize);
    }
    pub fn submit(self, ctx: &StudioCtx, value: &str) {
        if !self.dismissed.get_untracked() {
            if let Some(items) = matches_for(value) {
                if let Some(&item) = items.get(self.selected.get_untracked()).or(items.first()) {
                    self.choose(ctx, item, "");
                }
                return;
            }
            if let Some((item, request)) = inline(value) {
                if !self.choose(ctx, item, request) || request.is_empty() {
                    return;
                }
                self.chat.launch(Task::Ask);
                return;
            }
        }
        self.chat.draft.set(value.into());
        self.chat.launch(Task::Ask);
    }
    fn choose(self, ctx: &StudioCtx, item: Intent, draft: &str) -> bool {
        let chat = self.chat;
        if chat.busy.get_untracked() {
            ctx.push_toast("warning", "请等待当前操作完成", "完成后可切换任务");
            return false;
        }
        if chat.dev.get_untracked() != item.developer() {
            if chat.review.get_untracked().is_some() {
                chat.tab.set(Tab::Changes);
                ctx.push_toast("warning", "有待审阅的源码变更", "请先处理变更再切换模式");
                return false;
            }
            if item.developer() {
                chat.unlock.set(Some(Rc::new(developer::Request::Task(
                    item,
                    draft.to_owned(),
                ))));
                return false;
            }
            // Never bring developer content, attachments or tool access back into user mode.
            chat.reset();
            chat.dev.set(false);
        }
        chat.intent.set(Some(item));
        chat.draft.set(draft.to_owned());
        chat.tab.set(Tab::Chat);
        self.field.focus();
        let end = draft.encode_utf16().count() as u32;
        self.field.set_selection(end, end);
        true
    }
    pub fn render(self, ctx: StudioCtx) -> AnyElement {
        dynamic(move || {
            let Some(items) = matches_for(&self.chat.draft.get()).filter(|_| !self.dismissed.get())
            else {
                let Some(item) = self.chat.intent.get() else {
                    return view().into_element();
                };
                return view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(
                        button()
                            .flex()
                            .flex_row()
                            .items_center()
                            .px_2()
                            .h(px(24.))
                            .gap_2()
                            .rounded(px(6.))
                            .bg(pal::primary())
                            .cursor(Cursor::Pointer)
                            .child(
                                text(item.name())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(pal::primary_fg()),
                            )
                            .child(icon_svg("close", 12.).text_color(pal::primary_fg()))
                            .on_press(move || {
                                self.chat.intent.set(None);
                                self.field.focus();
                            }),
                    )
                    .into_element();
            };
            let index = self.selected.get().min(items.len().saturating_sub(1));
            let hint = if items.is_empty() {
                "未找到匹配的任务，Esc 关闭"
            } else {
                "选择任务     ↑ ↓ 选择    Enter 使用    Esc 关闭"
            };
            let mut list = view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1()
                .pb_2()
                .border_b_1()
                .border_color(pal::BORDER)
                .on_wheel(move |e: &WheelEvent| {
                    let (_, dy) = e.delta.xy();
                    if dy.abs() > 0.15 {
                        self.step(if dy > 0. { 1 } else { -1 });
                    }
                })
                .child(text(hint).px_2().text_xs().text_color(pal::TEXT_MUTED));
            for (i, item) in items.into_iter().enumerate() {
                let selected = i == index;
                let c = ctx.clone();
                let color = if selected {
                    pal::primary_fg()
                } else {
                    pal::TEXT_SECONDARY
                };
                let mode = if item.developer() {
                    "开发者模式"
                } else {
                    "用户模式"
                };
                list = list.child(
                    button()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .h(px(30.))
                        .px_2()
                        .gap_2()
                        .rounded(px(6.))
                        .cursor(Cursor::Pointer)
                        .bg(if selected {
                            pal::primary()
                        } else {
                            AdaptiveColor::TRANSPARENT
                        })
                        .when(!selected, |b| b.hover(|h| h.bg(pal::HOVER_SURFACE)))
                        .on_press(move || {
                            self.choose(&c, item, "");
                        })
                        .child(
                            text(format!("/{}", item.name()))
                                .w(px(110.))
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if selected { color } else { pal::TEXT_PRIMARY }),
                        )
                        .child(
                            text(item.description())
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .text_xs()
                                .text_color(color),
                        )
                        .child(text(mode).text_xs().text_color(color)),
                );
            }
            list.into_element()
        })
        .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_tasks_select_the_matching_mode_and_source_area() {
        let menu = matches_for("/").unwrap();
        assert_eq!(menu, ITEMS);
        assert_eq!(
            ITEMS.map(Intent::name),
            ["运行调试", "硬件开发", "算法开发", "应用开发", "查看数据"]
        );
        assert_eq!(
            ITEMS.map(Intent::developer),
            [false, true, true, true, false]
        );
        for (item, folder) in [
            (Hardware, "hardware"),
            (Algorithm, "algorithms"),
            (Application, "application"),
        ] {
            assert!(
                item.prompt("测试")
                    .contains(&format!("codebase/firmware/{folder}"))
            );
        }
        assert_eq!(matches_for("／硬件").unwrap(), [Hardware]);
        assert_eq!(matches_for("/日志").unwrap(), [Data]);
        assert_eq!(matches_for("/调试").unwrap(), [Debug]);
        assert_eq!(
            inline("/查看数据  查看昨天的波形"),
            Some((Data, "查看昨天的波形"))
        );
        assert_eq!(inline("/运行调试 "), Some((Debug, "")));
        assert!(matches_for("/tmp/a").is_none());
        assert!(matches_for("速度 1 rad/s").is_none());
        assert!(inline("/烧录 1").is_none());
    }
}
