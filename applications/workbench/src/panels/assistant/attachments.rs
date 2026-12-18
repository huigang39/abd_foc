//! Attachments only enter the draft through a native user gesture.
use super::*;
use nsh_core::{PasteEvent, access::file_url_path, element::FileDropEvent};

const MAX_FILES: usize = 8;

enum Incoming {
    Path(PathBuf),
    Image(String, Vec<u8>),
}

impl Incoming {
    fn read(self) -> Result<Arc<Attachment>, String> {
        match self {
            Self::Path(path) => data::attach(&path),
            Self::Image(name, bytes) => data::picture(name, bytes),
        }
        .map(Arc::new)
    }
}

fn from_paths(uris: &[String]) -> Result<Vec<Incoming>, String> {
    uris.iter()
        .map(|uri| {
            file_url_path(uri)
                .map(Incoming::Path)
                .ok_or_else(|| "请从本机选择文件".to_owned())
        })
        .collect()
}

fn pasted(event: &PasteEvent) -> Result<Vec<Incoming>, String> {
    // Explorer may offer a file and a bitmap preview of that same file.
    if !event.uris.is_empty() {
        return from_paths(&event.uris);
    }
    if event.files.len() > MAX_FILES {
        return Err(format!("每轮最多 {MAX_FILES} 个附件"));
    }
    if !event.too_large.is_empty() || event.files.iter().any(|f| f.len > data::MAX_PASTE) {
        return Err("图片超过 64 MiB，请裁剪后添加".into());
    }
    Ok(event
        .files
        .iter()
        .map(|f| Incoming::Image(f.name.clone(), f.data.clone()))
        .collect())
}

fn dropped(event: &FileDropEvent) -> Result<Vec<Incoming>, String> {
    if !event.uris.is_empty() {
        return from_paths(&event.uris);
    }
    if event.files.is_empty() {
        return Err("请拖入本机文件，网页图片可以复制后粘贴".into());
    }
    if event.files.len() > MAX_FILES {
        return Err(format!("每轮最多 {MAX_FILES} 个附件"));
    }
    if event.files.iter().any(|f| f.len > data::MAX_PASTE) {
        return Err("图片超过 64 MiB，请裁剪后添加".into());
    }
    Ok(event
        .files
        .iter()
        .map(|f| Incoming::Image(f.name.clone(), f.data.bytes().to_vec()))
        .collect())
}

impl Chat {
    pub(super) fn paste(self, ctx: &StudioCtx, event: &PasteEvent) {
        match pasted(event) {
            Ok(files) if files.is_empty() => {} // Native input inserts regular text.
            Ok(files) => self.import(ctx, Some(files)),
            Err(e) => ctx.push_toast("warning", "未添加附件", e),
        }
    }

    pub(super) fn drop_files(self, ctx: &StudioCtx, event: &FileDropEvent) {
        match dropped(event) {
            Ok(files) => self.import(ctx, Some(files)),
            Err(e) => ctx.push_toast("warning", "未添加附件", e),
        }
    }

    pub(super) fn pick(self, ctx: &StudioCtx) {
        self.import(ctx, None);
    }

    fn import(self, ctx: &StudioCtx, files: Option<Vec<Incoming>>) {
        if self.importing.get_untracked() || self.running.get_untracked() == Some(Task::Ask) {
            ctx.push_toast("warning", "未添加附件", "请等待当前操作完成后再添加");
            return;
        }
        let worker = self.worker.get_untracked();
        let current = self.files.with_untracked(Vec::len);
        let c = ctx.clone();
        self.importing.set(true);
        ctx.spawn_task(async move {
            let read = async move {
                let incoming = match files {
                    Some(files) => files,
                    None => pick_paths(
                        OpenDialog::files()
                            .multiple(true)
                            .title("添加手册、图片或技术资料"),
                    )
                    .await?
                    .unwrap_or_default()
                    .into_iter()
                    .map(Incoming::Path)
                    .collect(),
                };
                if current + incoming.len() > MAX_FILES {
                    return Err(format!("每轮最多 {MAX_FILES} 个附件"));
                }
                blocking(move || {
                    incoming
                        .into_iter()
                        .map(Incoming::read)
                        .collect::<Result<Vec<_>, _>>()
                })
                .await
                .map_err(|_| "读取附件失败")?
            }
            .await;
            // A late file dialog or decoder must not leak attachments to a new chat.
            if !Rc::ptr_eq(&worker, &self.worker.get_untracked()) {
                return;
            }
            self.importing.set(false);
            match read {
                Ok(files) if files.is_empty() => {}
                Ok(files) => {
                    let docs = files.iter().any(|f| !f.image);
                    self.files.update(|pending| pending.extend(files));
                    self.tab.set(if docs { Tab::Files } else { Tab::Chat });
                }
                Err(e) => c.push_toast("warning", "未添加附件", e),
            }
        });
    }

    pub(super) fn remove_file(self, index: usize) {
        if self.running.get_untracked() == Some(Task::Ask) {
            return;
        }
        self.files.update(|files| {
            if index < files.len() {
                files.remove(index);
            }
        });
        if self.files.with_untracked(Vec::is_empty) {
            self.tab.set(Tab::Chat);
        }
        if self.status.get_untracked() == models::TEXT_ONLY {
            self.status.set(String::new());
        }
    }

    // Keep recent thumbnails in this chat only. The local transcript and
    // future resumed sessions get filenames, never the uploaded image bytes.
    pub(super) fn remember_images(self, files: &[Arc<Attachment>]) {
        if files.iter().any(|f| f.image) {
            let row = self.history.with_untracked(Vec::len) - 1;
            self.sent_images.update(|images| {
                images.extend(files.iter().filter(|f| f.image).map(|f| (row, f.clone())));
                images.drain(..images.len().saturating_sub(MAX_FILES));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use nsh_core::PastedFile;

    const PNG: &[u8] = include_bytes!("../../../../../assets/app_icon.png");

    #[test]
    fn clipboard_image_can_be_sent_alone_or_with_a_caption() {
        assert!(!data::can_send("  ", &[]));
        assert!(data::can_send("test", &[]));
        assert!(
            pasted(&PasteEvent::new("file:///x.png"))
                .unwrap()
                .is_empty()
        );
        let mut event = PasteEvent::default();
        event.files.push(PastedFile::image(PNG.to_vec()));
        let image = pasted(&event).unwrap().pop().unwrap().read().unwrap();
        assert!(data::can_send("", std::slice::from_ref(&image)));
        for caption in ["", "这是什么"] {
            let mut manuals = vec![];
            let input = data::input(caption, std::slice::from_ref(&*image), &mut manuals);
            let turn = models::Choice::default().turn("t", input);
            assert!(
                turn["input"][0]["text"]
                    .as_str()
                    .unwrap()
                    .starts_with(caption)
            );
            assert_eq!(
                turn["input"][1],
                json!({"type":"image","url":format!("data:image/png;base64,{}", STANDARD.encode(PNG))})
            );
            assert!(manuals.is_empty());
        }
    }

    #[test]
    fn multiple_clipboard_images_are_ordered_and_mime_is_based_on_the_content() {
        use ::image::{DynamicImage, ImageFormat};
        let mut event = PasteEvent::default();
        for format in [ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Gif] {
            let mut out = std::io::Cursor::new(Vec::new());
            DynamicImage::new_rgb8(10, 6)
                .write_to(&mut out, format)
                .unwrap();
            event
                .files
                .push(PastedFile::new("test.png", "image/png", out.into_inner()));
        }
        let files = pasted(&event)
            .unwrap()
            .into_iter()
            .map(|f| f.read().unwrap())
            .collect::<Vec<_>>();
        assert!(files[0].body.starts_with("data:image/jpeg;base64,"));
        assert!(files[1].body.starts_with("data:image/webp;base64,"));
        assert!(files[2].body.starts_with("data:image/png;base64,"));
        event
            .files
            .resize(MAX_FILES + 1, PastedFile::image(PNG.to_vec()));
        assert!(pasted(&event).is_err());
    }

    #[test]
    fn bitmap_clipboard_is_converted_to_real_png() {
        use ::image::{DynamicImage, ImageFormat, Rgb, RgbImage};
        let pixels = RgbImage::from_fn(3, 2, |x, y| Rgb([x as u8, y as u8, 67]));
        let mut encoded = std::io::Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(pixels.clone())
            .write_to(&mut encoded, ImageFormat::Bmp)
            .unwrap();
        let mut event = PasteEvent::default();
        event.files.push(PastedFile::image(encoded.into_inner()));
        let file = pasted(&event).unwrap().pop().unwrap().read().unwrap();
        assert_eq!(file.name, "image.png");
        let bytes = STANDARD
            .decode(file.body.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        assert_eq!(::image::load_from_memory(&bytes).unwrap().to_rgb8(), pixels);
    }

    #[test]
    fn explorer_and_drop_use_only_native_paths_and_skip_duplicate_bitmap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a b.png");
        std::fs::write(&path, PNG).unwrap();
        let url = format!(
            "file:///{}",
            path.to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/')
                .replace(' ', "%20")
        );
        let mut event = PasteEvent::default();
        event.uris.push(url.clone());
        event.files.push(PastedFile::image(PNG.to_vec()));
        let files = pasted(&event).unwrap();
        assert_eq!(files.len(), 1);
        let file = files.into_iter().next().unwrap().read().unwrap();
        assert_eq!(file.name, "a b.png");
        let mut drop = FileDropEvent::default();
        drop.uris.push(url);
        let from_drop = dropped(&drop).unwrap().pop().unwrap().read().unwrap();
        assert_eq!(file.body, from_drop.body);
        drop.uris.clear();
        drop.links.push("https://example.com/x.png".into());
        assert!(dropped(&drop).is_err());
    }

    #[test]
    fn unsupported_images_and_models_report_failure_before_submission() {
        assert!(data::picture("x.png".into(), PNG[..34].to_vec()).is_err());
        let mut event = PasteEvent::default();
        event
            .too_large
            .push(PastedFile::too_large("x", "image/png", data::MAX_PASTE + 1));
        assert!(pasted(&event).is_err());
        let choice = models::Choice::default();
        for (modalities, accepted) in [
            (json!(["text"]), false),
            (json!(["text", "image"]), true),
            (Value::Null, true),
        ] {
            let model = models::Model::parse(&json!({"model":"test","inputModalities":modalities}))
                .unwrap();
            assert_eq!(choice.accepts_images(&[model]), accepted);
        }
    }
}
