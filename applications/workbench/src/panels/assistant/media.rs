//! Reply content. A model-supplied path or URL never selects a local file to read.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use nsh_base::text_view::CodeBlock;
use nsh_core::{
    ResizeMode,
    desktop::WindowPosition,
    element::{desktop, image, pick_save_path, set_clipboard_image},
    file_dialog::{FileFilter, SaveDialog},
    platform::clipboard::{image_mime, image_size},
};
use rtstudio_ui::{theme::pal, widgets::compact_btn};

pub(super) const INSTRUCTIONS: &str = "对话能显示图片和代码。只有用户明确要求生成图片时才使用可用的图片生成工具，不要把图片编码或本机文件路径贴进正文。实测波形必须来自录波或示波器，禁止用生成图片替代。示例代码使用带语言的 Markdown 代码块，有文件名时写在语言后面，例如 c title=\"motor.c\"。";

pub(super) fn show_code(
    job: &Job,
    edits: &source::Edits,
    root: &Path,
    args: &Value,
) -> Result<String, String> {
    let paths = args["paths"]
        .as_array()
        .filter(|p| (1..=8).contains(&p.len()))
        .ok_or("请选择 1 至 8 个源码文件")?;
    let mut blocks = Vec::new();
    let mut details = Vec::new();
    let mut total = 0;
    let staged_paths = edits.paths();
    for path in paths {
        let name = path.as_str().ok_or("源码路径无效")?;
        let raw = edits.read(root, name)?;
        total += raw.len();
        if total > 2 * 1024 * 1024 {
            return Err("一次最多显示 2 MiB 源码，请分组查看".into());
        }
        let staged = staged_paths.iter().any(|p| p == name);
        details.push(json!({"path":name,"lines":raw.lines().count(),"staged":staged}));
        let ext = name.rsplit('.').next().unwrap_or("txt");
        let lang = match ext {
            "h" => "c",
            "hpp" => "cpp",
            _ => ext,
        };
        let mut block = CodeBlock::new(Some(lang.into()), raw);
        block.meta = Some(if staged {
            format!("{name}（暂存）")
        } else {
            name.to_owned()
        });
        blocks.push(block);
    }
    let data = serde_json::to_string(&blocks).map_err(|e| e.to_string())?;
    job.events
        .send(Event::Display("源码", data))
        .map_err(|_| "面板已关闭")?;
    Ok(json!({"displayed":details}).to_string())
}

pub(super) const MAX_IMAGE_BYTES: usize = 9 * 1024 * 1024;

pub(super) fn valid_dimensions(w: u32, h: u32) -> bool {
    (1..=8192).contains(&w)
        && (1..=8192).contains(&h)
        && u64::from(w) * u64::from(h) <= 16 * 1024 * 1024
}

fn normalize(input: &str) -> Option<String> {
    let s = input.trim();
    let raw = if s.starts_with("data:") {
        let (header, raw) = s.split_once(',')?;
        if !header.starts_with("data:image/") || !header.ends_with(";base64") {
            return None;
        }
        raw
    } else {
        s
    };
    if raw.len() > MAX_IMAGE_BYTES / 3 * 4 {
        return None;
    }
    let bytes = STANDARD.decode(raw).ok()?;
    let mime = image_mime(&bytes)?;
    let (w, h) = image_size(&bytes)?;
    if !matches!(
        mime,
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    ) || !valid_dimensions(w, h)
    {
        return None;
    }
    Some(format!("data:{mime};base64,{raw}"))
}

pub(super) fn receive(job: &Job, raw: Option<&str>) {
    if let Some(data) = raw.and_then(normalize) {
        let _ = job.events.send(Event::Display("图片", data));
    } else {
        unavailable(job)
    }
}
pub(super) fn unavailable(job: &Job) {
    let _ = job.events.send(Event::Display(
        "提示",
        "未能取得可显示的图片，请检查生成结果或图片格式。".into(),
    ));
}

async fn save_image(src: SharedString) -> Result<bool, String> {
    let (prefix, payload) = src.split_once(',').ok_or("图片格式无效")?;
    let ext = match prefix {
        "data:image/jpeg;base64" => "jpg",
        "data:image/png;base64" => "png",
        "data:image/gif;base64" => "gif",
        "data:image/webp;base64" => "webp",
        _ => return Err("不支持该图片格式".into()),
    };
    let filter = FileFilter::new(ext.to_uppercase(), [ext]);
    let dialog = SaveDialog::new()
        .title("图片另存为")
        .file_name(format!("ABD-FOC.{ext}"))
        .filter(filter.clone());
    let Some(path) = pick_save_path(dialog).await? else {
        return Ok(false);
    };
    if !filter.matches(&path) {
        return Err(format!("请保留 .{ext} 扩展名"));
    }
    let bytes = STANDARD.decode(payload).map_err(|_| "图片数据无效")?;
    blocking(move || std::fs::write(path, bytes))
        .await
        .map_err(|_| "保存任务已停止")?
        .map_err(|e| e.to_string())?;
    Ok(true)
}

fn enlarge(src: SharedString) {
    let _ = desktop::open_window(
        desktop::window()
            .title("图片查看 · ABD-FOC")
            .default_size(Size::new(px(1060.), px(760.)))
            .default_position(WindowPosition::Center)
            .restore_bounds(false)
            .content(move || {
                let copy = src.clone();
                let save = src.clone();
                let note = signal(String::new());
                view()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(pal::app_bg())
                    .font_family(pal::FONT_UI)
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .p_2()
                            .child(dynamic(move || {
                                text(note.get())
                                    .text_xs()
                                    .flex_1()
                                    .text_color(pal::TEXT_SECONDARY)
                            }))
                            .child(compact_btn("复制图片", false, move || {
                                set_clipboard_image(copy.to_string())
                            }))
                            .child(compact_btn("另存为", false, move || {
                                let save = save.clone();
                                spawn(async move {
                                    note.set(match save_image(save).await {
                                        Ok(true) => "图片已保存".into(),
                                        Ok(false) => String::new(),
                                        Err(reason) => format!("保存失败，{reason}"),
                                    });
                                });
                            })),
                    )
                    .child(
                        image(src.clone())
                            .w_full()
                            .flex_1()
                            .min_h(px(0.))
                            .object_fit(ResizeMode::Contain),
                    )
            }),
    );
}

pub(super) fn picture(src: &str, alt: &str) -> AnyElement {
    // Use the same validation on archived content. Never hand paths, SVG or
    // remote resources to the image loader, even inside Markdown.
    let Some(uri) = src
        .starts_with("data:image/")
        .then(|| normalize(src))
        .flatten()
    else {
        let label = if alt.is_empty() { "图片" } else { alt };
        if src.starts_with("https://") || src.starts_with("http://") {
            return text(format!("{} · 点击打开外部图片", label))
                .text_color(pal::ACCENT_BLUE)
                .text_sm()
                .into_element();
        }
        return text(format!("{label} · 无法预览"))
            .text_xs()
            .text_color(pal::TEXT_MUTED)
            .into_element();
    };
    let failed = signal(false);
    dynamic(move || {
        if failed.get() {
            return text("图片解码失败")
                .text_xs()
                .text_color(pal::DANGER)
                .into_element();
        }
        view()
            .w_full()
            .h(px(290.))
            .rounded_md()
            .overflow_hidden()
            .cursor(Cursor::Pointer)
            .bg(pal::card_subtle())
            .child(
                image(uri.clone())
                    .size_full()
                    .object_fit(ResizeMode::Contain)
                    .on_error(move |_: &str| failed.set(true)),
            )
            .into_element()
    })
    .into_element()
}

pub(super) fn open(src: &str) {
    if src.starts_with("http://") || src.starts_with("https://") {
        let url = src.to_owned();
        spawn(async move {
            let _ = open_url(url).await;
        });
    } else if src.starts_with("data:image/")
        && let Some(uri) = normalize(src)
    {
        enlarge(uri.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_bounded_raster_content_is_resolved_as_a_picture() {
        let icon = include_bytes!("../../../../../assets/app_icon.png");
        let encoded = STANDARD.encode(icon);
        let url = format!("data:image/png;base64,{encoded}");
        assert_eq!(normalize(&encoded).as_ref(), Some(&url));
        assert_eq!(normalize(&url).as_ref(), Some(&url));
        for s in [
            "file:///c:/temp/1.png",
            "https://example.com/test.png",
            "data:image/svg+xml;base64,PHN2Zz4=",
            "abcde",
        ] {
            assert!(normalize(s).is_none());
        }
        let mut oversize = icon.to_vec();
        oversize[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(normalize(&STANDARD.encode(oversize)).is_none());
    }
}
