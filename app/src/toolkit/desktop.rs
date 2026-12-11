use crate::toolkit::{Ui, input::TextInput, model::*};
use gpui::{
    App as GpuiApp, Application, Bounds, Context, Entity, FocusHandle, TitlebarOptions,
    Window as GpuiWindow, WindowBounds, WindowOptions, prelude::*, px, size,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

pub type Error = anyhow::Error;
pub struct Window;
impl Window {
    pub const MAIN: Self = Self;
}
pub trait App {
    fn ui(&mut self, ui: &mut Ui<'_>);
    fn close_requested(&mut self, _: Window) -> bool {
        true
    }
}
pub struct Options {
    title: String,
    width: f32,
    height: f32,
    min_width: f32,
    min_height: f32,
    themes: (Theme, Theme),
}
impl Options {
    pub fn new(title: impl ToString) -> Self {
        Self {
            title: title.to_string(),
            width: 1298.,
            height: 823.,
            min_width: 1060.,
            min_height: 720.,
            themes: (Theme::light(), Theme::dark()),
        }
    }
    pub fn size(mut self, w: u32, h: u32) -> Self {
        self.width = w as f32;
        self.height = h as f32;
        self
    }
    pub fn min_size(mut self, w: u32, h: u32) -> Self {
        self.min_width = w as f32;
        self.min_height = h as f32;
        self
    }
    pub fn themes(mut self, light: Theme, dark: Theme) -> Self {
        self.themes = (light, dark);
        self
    }
}
struct Desktop<T: App + 'static> {
    app: T,
    state: Rc<RefCell<State>>,
    inputs: HashMap<u64, Entity<TextInput>>,
    focus: FocusHandle,
    refresh_task: Option<gpui::Task<()>>,
}
pub fn run<T: App + 'static>(options: Options, app: T) -> Result<(), Error> {
    Application::new()
        .with_assets(crate::toolkit::icons::Assets)
        .run(move |cx: &mut GpuiApp| {
            crate::toolkit::paint::load_fonts(cx);
            crate::toolkit::input::init(cx);
            let bounds = Bounds::centered(None, size(px(options.width), px(options.height)), cx);
            let handle = cx
                .open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        window_min_size: Some(size(px(options.min_width), px(options.min_height))),
                        titlebar: Some(TitlebarOptions {
                            title: Some(options.title.into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |window, cx| {
                        let mut state = State::new(options.themes.0);
                        state.themes = options.themes;
                        let view = cx.new(|cx| Desktop {
                            app,
                            state: Rc::new(RefCell::new(state)),
                            inputs: HashMap::new(),
                            focus: cx.focus_handle(),
                            refresh_task: None,
                        });
                        let close = view.downgrade();
                        window.on_window_should_close(cx, move |_, cx| {
                            close
                                .update(cx, |view, cx| {
                                    let allow = view.app.close_requested(Window);
                                    cx.notify();
                                    if allow {
                                        cx.quit();
                                    }
                                    allow
                                })
                                .unwrap_or(true)
                        });
                        view.update(cx, |desktop, cx| {
                            cx.observe_window_activation(window, |view, window, cx| {
                                if !window.is_window_active() {
                                    view.state.borrow_mut().cancel_pointer();
                                    cx.notify();
                                }
                            })
                            .detach();
                            let waker = desktop.state.borrow().waker.clone();
                            desktop.refresh_task = Some(cx.spawn(async move |view, cx| {
                                loop {
                                    waker.wait().await;
                                    if view.update(cx, |_, cx| cx.notify()).is_err() {
                                        break;
                                    }
                                }
                            }));
                        });
                        window.focus(&view.read(cx).focus);
                        view
                    },
                )
                .expect("create GPUI workbench");
            handle
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            cx.activate(true);
        });
    Ok(())
}
impl<T: App + 'static> Render for Desktop<T> {
    fn render(&mut self, window: &mut GpuiWindow, cx: &mut Context<Self>) -> impl IntoElement {
        {
            let mut state = self.state.borrow_mut();
            let bounds = window.viewport_size();
            state.size = (bounds.width.into(), bounds.height.into());
            state.system_dark = matches!(
                window.appearance(),
                gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
            );
            state.now = Instant::now();
            state.begin();
            self.app.ui(&mut Ui::root(&mut state));
            if let Some(text) = state.clipboard.take() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            }
            if state.fullscreen != window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            if state.quit {
                cx.quit();
            }
        }
        self.state.borrow_mut().root_focus = Some(self.focus.clone());
        let root = crate::toolkit::render::scene(&self.state, &mut self.inputs, window, cx)
            .track_focus(&self.focus);
        self.state.borrow_mut().end();
        let scroll = self.state.clone();
        let keys = self.state.clone();
        root.on_scroll_wheel(move |e, w, _| {
            let mut state = scroll.borrow_mut();
            state.input.scroll = e.delta.pixel_delta(px(20.)).y.into();
            w.refresh();
        })
        .on_key_down(move |e, w, _| {
            let mut state = keys.borrow_mut();
            state.input.control = e.keystroke.modifiers.control;
            state.input.shift = e.keystroke.modifiers.shift;
            if let Some(k) = key(&e.keystroke.key) {
                state.input.keys.insert(k);
                if e.is_held {
                    state.input.repeated.insert(k);
                }
            }
            if e.keystroke.key == "escape" {
                state.open_popups.clear();
                state.dialogs.clear();
            }
            w.refresh();
        })
    }
}
pub(crate) fn key(key: &str) -> Option<Key> {
    Some(match key {
        "enter" => Key::Enter,
        "escape" => Key::Escape,
        "f11" => Key::F11,
        "space" => Key::Space,
        "down" => Key::Down,
        "up" => Key::Up,
        "left" => Key::Left,
        "right" => Key::Right,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "home" => Key::Home,
        "end" => Key::End,
        s if s.chars().count() == 1 => Key::Character(s.chars().next()?),
        _ => return None,
    })
}
