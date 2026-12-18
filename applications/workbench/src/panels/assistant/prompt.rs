//! A decision stays pending until the operator submits an answer or cancels.
use super::*;
use nsh_base::button;
use nsh_core::element::{element_ref, scroll};
use rtstudio_ui::{
    theme::pal,
    widgets::{BtnTone, action_btn, compact_btn, editable_input},
};
use serde::Deserialize;

pub(super) const INSTRUCTIONS: &str = r#"主动和用户一起推进任务。先做必要的只读检查，能查到的信息自己查。需求宽泛、存在几个合理方向、缺少关键条件，或新发现会影响下一步时，立即用 studio_ask 弹窗，把有意义的选择交给用户。不要自行决定用户偏好、只在文字里反问或列完表格就结束。
先用一句话说明发现和选择的影响，优先问最影响下一步的一题，紧密相关的问题可合并为一至三题。根据实际数据给出二至四个有区别的中文选项，说明选完会做什么。有依据时把推荐项排在首位并标「（推荐）」。无合适选项可用空数组，用户始终可自填。
收到回答就沿选定方向继续。出现新的关键分支时可再次提问。已明确、已回答、简单查询或用户要求直接执行的事项不要重复询问。普通提问和设备确认分开，不询问凭据。回答只表达本轮意图，不能授权操作设备、绕过检查或自动写入文件。"#;

pub(super) fn tool() -> Value {
    json!({"type":"function","name":"studio_ask",
    "description":"Proactively ask in an ABD-FOC popup when there are meaningful alternatives, missing preferences, or a new decision after inspection. Wait for the answer and continue the task. Prefer this over asking in plain text. Use 1-3 questions with distinct ids and 2-4 grounded choices each or [] for free text. Never ask for credentials or operation approval.",
    "inputSchema":{"type":"object","additionalProperties":false,"required":["questions"],
    "properties":{"questions":{"type":"array","items":{"type":"object","additionalProperties":false,
        "required":["id","header","question","options"],
        "properties":{"id":{"type":"string"},"header":{"type":"string"},"question":{"type":"string"},
            "options":{"type":"array","items":{"type":"object","additionalProperties":false,
            "required":["label","description"],"properties":{"label":{"type":"string"},"description":{"type":"string"}}}}
        }}}}}})
}

#[derive(Deserialize)]
struct OptionItem {
    label: String,
    #[serde(default)]
    description: String,
}
#[derive(Deserialize)]
struct Question {
    id: String,
    header: String,
    question: String,
    #[serde(default, rename = "isSecret")]
    secret: bool,
    options: Option<Vec<OptionItem>>,
}

pub(super) struct Request {
    questions: Vec<Question>,
    reply: mpsc::Sender<Value>,
}
#[cfg(test)]
impl Request {
    pub(super) fn choose_for_test(self, label: &str) -> Vec<String> {
        let options = self.questions[0].options.as_ref().unwrap();
        let choices = options
            .iter()
            .map(|it| it.label.clone())
            .collect::<Vec<_>>();
        self.reply
            .send(answers(&self.questions, &[label.into()]).unwrap())
            .unwrap();
        choices
    }
}
fn parse(data: &Value) -> Result<Vec<Question>, String> {
    let qs: Vec<Question> =
        serde_json::from_value(data["questions"].clone()).map_err(|_| "问题格式有误")?;
    if qs.is_empty() || qs.len() > 8 {
        return Err("问题数量无效".into());
    }
    let mut ids = std::collections::BTreeSet::new();
    for q in &qs {
        if q.secret {
            return Err("AI 助手不接收密钥或密码".into());
        }
        if q.id.trim().is_empty()
            || !ids.insert(&q.id)
            || q.question.trim().is_empty()
            || q.header.len() > 240
            || q.question.len() > 4096
            || q.options.as_ref().is_some_and(|o| {
                o.len() > 10
                    || o.iter().any(|x| {
                        x.label.trim().is_empty()
                            || x.label.len() > 512
                            || x.description.len() > 2048
                    })
            })
        {
            return Err("问题或选项无效".into());
        }
    }
    Ok(qs)
}

pub(super) fn wait(
    job: &Job,
    data: &Value,
    mut alive: impl FnMut() -> bool,
) -> Result<Value, String> {
    let questions = parse(data)?;
    let (reply, rx) = mpsc::channel();
    job.events
        .send(Event::Question(Request { questions, reply }))
        .map_err(|_| "面板已关闭")?;
    loop {
        if job.cancel.load(Ordering::Relaxed) {
            return Err("已取消选择，本轮修改未应用".into());
        }
        match rx.recv_timeout(Duration::from_millis(180)) {
            Ok(v) => return Ok(v),
            Err(mpsc::RecvTimeoutError::Timeout) if alive() => continue,
            Err(mpsc::RecvTimeoutError::Timeout) => return Err("Codex 已断开，请重试".into()),
            Err(_) => return Err("已取消选择，本轮修改未应用".into()),
        }
    }
}

pub(super) fn response(native: bool, value: Value) -> Value {
    if native {
        value
    } else {
        json!({"success":true,"contentItems":[{"type":"inputText","text":value.to_string()}]})
    }
}

fn answers(qs: &[Question], values: &[String]) -> Option<Value> {
    if qs.len() != values.len() || values.iter().any(|s| s.trim().is_empty()) {
        return None;
    }
    let mut reply = json!({"answers":{}});
    for (q, v) in qs.iter().zip(values) {
        reply["answers"][&q.id] = json!({"answers":[v.trim()]});
    }
    Some(reply)
}

#[derive(Clone, Copy)]
struct Answer {
    option: Signal<String>,
    custom: Signal<String>,
}
impl Answer {
    fn value(self) -> String {
        let free = self.custom.get();
        if free.trim().is_empty() {
            self.option.get()
        } else {
            free.trim().to_string()
        }
    }
}

fn question(q: &Question, a: Answer) -> AnyElement {
    let mut body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_1p5()
        .child(
            text(q.header.clone())
                .text_xs()
                .text_color(pal::brand_ink())
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(q.question.clone())
                .text_sm()
                .text_color(pal::TEXT_PRIMARY),
        );
    for item in q.options.iter().flatten() {
        let label = item.label.clone();
        let note = item.description.clone();
        body = body.child(dynamic(move || {
            let selected = a.custom.get().trim().is_empty() && a.option.get() == label;
            let value = label.clone();
            let mut details = view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .gap_0p5()
                .child(
                    text(label.clone())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                );
            if !note.is_empty() {
                details =
                    details.child(text(note.clone()).text_xs().text_color(pal::TEXT_SECONDARY));
            }
            button()
                .selected(selected)
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .gap_2()
                .rounded_md()
                .px_2p5()
                .py_2()
                .border_1()
                .border_color(if selected {
                    pal::primary_border()
                } else {
                    pal::BORDER
                })
                .bg(if selected {
                    pal::brand_soft()
                } else {
                    pal::card_bg()
                })
                .hover(move |h| {
                    h.bg(if selected {
                        pal::brand_soft()
                    } else {
                        pal::HOVER_SURFACE
                    })
                })
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    a.custom.set(String::new());
                    a.option.set(value.clone());
                })
                .child(
                    view()
                        .w(px(13.))
                        .h(px(13.))
                        .mt_0p5()
                        .rounded_full()
                        .border_1()
                        .border_color(if selected {
                            pal::brand_ink()
                        } else {
                            pal::BORDER_STRONG
                        })
                        .bg(if selected {
                            pal::primary()
                        } else {
                            pal::card_bg()
                        }),
                )
                .child(details)
                .into_element()
        }));
    }
    body.child(
        view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .h(px(32.))
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(pal::control_border())
            .bg(pal::card_bg())
            .child(
                editable_input(a.custom, element_ref())
                    .w_full()
                    .text_xs()
                    .text_color(pal::TEXT_PRIMARY)
                    .bg(AdaptiveColor::TRANSPARENT)
                    .placeholder("自定义回答，填写后优先采用此内容"),
            ),
    )
    .into_element()
}

fn submit(chat: Chat, request: &Rc<Request>, values: &[String]) {
    if !chat
        .question
        .get_untracked()
        .is_some_and(|r| Rc::ptr_eq(&r, request))
    {
        return;
    }
    let Some(value) = answers(&request.questions, values) else {
        return;
    };
    if request.reply.send(value).is_ok() {
        chat.history.update(|h| {
            for (q, v) in request.questions.iter().zip(values) {
                h.push(Message::new("Codex", q.question.clone()));
                h.push(Message::new("我", v.clone()));
            }
        });
        chat.archive.save(chat);
        chat.status.set("继续分析".into());
    }
    chat.question.set(None);
}

// Outside the chat page, so the user can switch workspaces while Codex is running.
// This is intentionally non-modal to keep the motion controls accessible.
pub(crate) fn task_prompt(ctx: &StudioCtx) -> AnyElement {
    let current = ctx.clone();
    let chat = ctx
        .app_owner
        .run(use_context::<Chat>)
        .expect("assistant bound");
    dynamic(move || {
        if let Some(pending) = chat.approval.get() {
            return control::dialog(current.clone(), chat, pending);
        }
        let Some(r) = chat.question.get() else {
            if chat.preview.get().is_some() {
                let c = current.clone();
                return view()
                    .absolute()
                    .top(px(58.))
                    .right(px(16.))
                    .flex()
                    .flex_row()
                    .gap_2()
                    .items_center()
                    .p_2()
                    .rounded_lg()
                    .border_1()
                    .border_color(pal::BRAND_BORDER)
                    .bg(pal::POPOVER_BG)
                    .child(text("界面预览").text_xs().text_color(pal::TEXT_PRIMARY))
                    .child(compact_btn("还原", false, move || chat.preview.set(None)))
                    .child(compact_btn("查看变更", true, move || {
                        chat.tab.set(Tab::Changes);
                        c.active_workspace.set("assistant".into());
                    }))
                    .into_element();
            }
            return view().into_element();
        };
        let collapsed = signal(false);
        let fields = r
            .questions
            .iter()
            .map(|_| Answer {
                option: signal(String::new()),
                custom: signal(String::new()),
            })
            .collect::<Vec<_>>();
        dynamic(move || {
            let anchor = view()
                .absolute()
                .top(px(58.))
                .right(px(16.))
                .app_class("shadow-lg");
            if collapsed.get() {
                return anchor
                    .child(compact_btn("AI 助手 · 等待选择", true, move || {
                        collapsed.set(false)
                    }))
                    .into_element();
            }
            let mut body = view().flex().flex_col().w_full().gap_4().pr_1();
            for (q, draft) in r.questions.iter().zip(&fields) {
                body = body.child(question(q, *draft));
            }
            let req = r.clone();
            let drafts = fields.clone();
            anchor
                .flex()
                .flex_col()
                .w(px(460.))
                .max_w(relative(0.9))
                .max_h(relative(0.80))
                .gap_3()
                .p_3p5()
                .rounded_xl()
                .border_1()
                .border_color(pal::brand_border())
                .bg(pal::POPOVER_BG)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            text("AI 助手 · 请你选择")
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(compact_btn("稍后", false, move || collapsed.set(true))),
                )
                .child(
                    scroll()
                        .w_full()
                        .min_h(px(0.))
                        .max_h(relative(0.56))
                        .child(body),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap_2()
                        .child(
                            text("回答将发送给 Codex")
                                .text_xs()
                                .text_color(pal::TEXT_MUTED),
                        )
                        .child(view().flex_1())
                        .child(action_btn(
                            "取消本轮",
                            None,
                            BtnTone::Outline,
                            false,
                            move || chat.cancel(),
                        ))
                        .child(dynamic(move || {
                            let req = req.clone();
                            let values = drafts.iter().map(|a| a.value()).collect::<Vec<_>>();
                            let disabled = values.iter().any(|s| s.is_empty());
                            action_btn(
                                "确认选择",
                                None,
                                BtnTone::Primary,
                                disabled,
                                move || submit(chat, &req, &values),
                            )
                        })),
                )
                .into_element()
        })
        .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mounted_question_selects_the_pressed_row() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, ViewKind,
            element::Root,
        };
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct PickerProps {}
        #[component]
        fn Picker(_props: PickerProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let a = Answer {
                option: signal(String::new()),
                custom: signal(String::new()),
            };
            view()
                .flex()
                .flex_col()
                .w(px(440.))
                .child(question(&parse(&data()).unwrap()[0], a))
                .child(dynamic(move || text(format!("picked={}", a.value()))))
        }
        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.), px(600.)));
        let root = Root::new::<Picker>(PickerProps::default);
        core.mount_root(&root);
        let initial = core.commit().unwrap();
        assert!(
            initial.items.iter().any(
                |item| matches!(item,MountItem::Text{text,..} if text.text.as_str()=="picked=")
            )
        );
        let next = initial
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create {
                    id,
                    kind: ViewKind::View,
                    ..
                } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .nth(1)
            .unwrap();
        assert!(core.component_event(
            next,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default())
        ));
        let clicked = core.commit().unwrap();
        assert!(
            clicked.items.iter().any(
                |item| matches!(item,MountItem::Text{text,..} if text.text.as_str()=="picked=B")
            )
        );
    }
    fn data() -> Value {
        json!({"questions":[
        {"id":"part","header":"型号","question":"使用哪一款？","options":[{"label":"A","description":"现有型号"},{"label":"B","description":"新增型号"}]},
        {"id":"bus","header":"接口","question":"指定接口","options":null}]})
    }
    #[test]
    fn decisions_require_all_answers_and_keep_question_ids() {
        let qs = parse(&data()).unwrap();
        assert!(answers(&qs, &[]).is_none());
        assert!(answers(&qs, &["A".into(), " ".into()]).is_none());
        let v = answers(&qs, &["B".into(), "自定义接口".into()]).unwrap();
        assert_eq!(
            response(true, v.clone()),
            json!({"answers":{"part":{"answers":["B"]},"bus":{"answers":["自定义接口"]}}})
        );
        assert_eq!(
            serde_json::from_str::<Value>(
                response(false, v.clone())["contentItems"][0]["text"]
                    .as_str()
                    .unwrap()
            )
            .unwrap(),
            v
        );
        let mut bad = data();
        bad["questions"][1]["id"] = json!("part");
        assert!(parse(&bad).is_err());
        bad = data();
        bad["questions"][0]["isSecret"] = json!(true);
        assert!(parse(&bad).is_err());
    }
    #[test]
    fn deferral_and_cancel_never_choose_a_default() {
        for cancel in [false, true] {
            let (events, rx) = mpsc::channel();
            let job = Job {
                events,
                cancel: Arc::new(AtomicBool::new(false)),
            };
            let stop = job.cancel.clone();
            let worker = std::thread::spawn(move || wait(&job, &data(), || true));
            let Event::Question(request) = rx.recv_timeout(Duration::from_secs(3)).unwrap() else {
                panic!()
            };
            std::thread::sleep(Duration::from_millis(230));
            assert!(!worker.is_finished());
            if cancel {
                stop.store(true, Ordering::Relaxed);
            } else {
                request
                    .reply
                    .send(answers(&request.questions, &["A".into(), "UART".into()]).unwrap())
                    .unwrap();
            }
            assert_eq!(worker.join().unwrap().is_err(), cancel);
        }
    }

    #[test]
    #[ignore = "Synthetic question only. Uses ChatGPT quota. No device or project data."]
    fn codex_choice_round_trip() {
        let (events, rx) = mpsc::channel();
        let job = Job {
            events,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let stop = job.cancel.clone();
        let worker = std::thread::spawn(move || {
            let mut s = Session::open(None, &job)?;
            s.ask(&job, "这是交互测试。请只调用一次 studio_ask，询问测试名称，提供 A 和 B 两个选项，等待用户回答。只原样输出收到的答案。", &[], None)
        });
        let mut asked = false;
        let mut received = false;
        while let Ok(event) = rx.recv_timeout(Duration::from_secs(90)) {
            match event {
                Event::Question(req) => {
                    assert!(!asked);
                    asked = true;
                    assert_eq!(req.questions.len(), 1);
                    assert_eq!(req.questions[0].options.as_ref().unwrap().len(), 2);
                    req.reply
                        .send(answers(&req.questions, &["rt_case_1738".to_string()]).unwrap())
                        .unwrap();
                }
                Event::Text(t) => received |= t.contains("rt_case_1738"),
                _ => (),
            }
        }
        stop.store(true, Ordering::Relaxed);
        worker.join().unwrap().unwrap();
        assert!(asked && received);
    }
}
