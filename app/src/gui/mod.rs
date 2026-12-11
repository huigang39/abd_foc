use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

mod controls;
pub use controls::*;
mod layout;
pub use layout::*;
pub mod drag {
    use super::{Id, Rect, Response, Ui, pos2};

    pub fn payload_id() -> Id {
        Id::new("drag-payload")
    }
    pub fn source<T: Clone + Send + Sync + 'static>(ui: &mut Ui, response: &Response, payload: T) {
        let input = ui.native.input();
        let Some((x, y)) = input.pointer else { return };
        let key = response.id.with("drag-start");
        if response.native.pressed() && input.pressed {
            ui.data_mut(|d| d.insert_temp(key, (x, y)));
            ui.native.grab(&response.native);
        }
        if response.native.pressed() && ui.native.input().down {
            if let Some((sx, sy)) = ui.data(|d| d.get_temp::<(f32, f32)>(key))
                && (x - sx).hypot(y - sy) > 4.0
            {
                ui.data_mut(|d| d.insert_temp(payload_id(), payload));
                ui.native.set_cursor(crate::toolkit::CursorIcon::Grabbing);
            }
        } else if response.hovered() {
            ui.native.set_cursor(crate::toolkit::CursorIcon::Grab);
        }
    }
    pub fn take<T: Clone + Send + Sync + 'static>(ui: &mut Ui, area: Rect) -> Option<T> {
        if !ui.native.input().released
            || !ui
                .native
                .pointer()
                .is_some_and(|(x, y)| area.contains(pos2(x, y)))
        {
            return None;
        }
        ui.data_mut(|d| {
            let payload = d.get_temp::<T>(payload_id());
            d.remove::<T>(payload_id());
            payload
        })
    }
}

pub use ecolor::Color32;
pub use emath::{Rect, Vec2, pos2, vec2};
pub use crate::toolkit::Appearance as ThemePreference;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Id(u64);
impl Id {
    pub fn new(value: impl std::hash::Hash) -> Self {
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut hasher);
        Self(hasher.finish())
    }
    pub fn with(self, value: impl std::hash::Hash) -> Self {
        Self::new((self, value))
    }
}

#[derive(Default)]
pub struct Data(
    std::collections::HashMap<(Id, std::any::TypeId), Box<dyn std::any::Any + Send + Sync>>,
);
impl Data {
    pub fn get_temp<T: Clone + Send + Sync + 'static>(&self, id: Id) -> Option<T> {
        self.0
            .get(&(id, std::any::TypeId::of::<T>()))
            .and_then(|v| v.downcast_ref::<T>())
            .cloned()
    }
    pub fn insert_temp<T: Send + Sync + 'static>(&mut self, id: Id, value: T) {
        self.0
            .insert((id, std::any::TypeId::of::<T>()), Box::new(value));
    }
    pub fn remove<T: 'static>(&mut self, id: Id) {
        self.0.remove(&(id, std::any::TypeId::of::<T>()));
    }
}

#[derive(Clone, Default)]
pub struct Context(Arc<State>);

#[derive(Default)]
struct State {
    waker: Mutex<Option<crate::toolkit::Waker>>,
    quit: AtomicBool,
    data: Mutex<Data>,
    theme: Mutex<Option<crate::toolkit::Theme>>,
    tooltips: Mutex<Vec<(crate::toolkit::Response, String)>>,
    clipboard: Mutex<Option<String>>,
}

impl Context {
    pub fn attach(&self, ui: &crate::toolkit::Ui<'_>) {
        *self.0.waker.lock().unwrap() = Some(ui.waker());
        *self.0.theme.lock().unwrap() = Some(ui.theme());
    }
    pub fn request_repaint(&self) {
        if let Some(waker) = self.0.waker.lock().unwrap().as_ref() {
            waker.wake();
        }
    }
    pub fn quit(&self) {
        self.0.quit.store(true, Ordering::Relaxed);
        self.request_repaint();
    }
    pub fn take_quit(&self) -> bool {
        self.0.quit.swap(false, Ordering::Relaxed)
    }
    pub fn tooltip(&self, response: crate::toolkit::Response, text: String) {
        self.0.tooltips.lock().unwrap().push((response, text));
    }
    pub fn copy_text(&self, text: impl Into<String>) {
        *self.0.clipboard.lock().unwrap() = Some(text.into());
    }
    pub fn flush(&self, ui: &mut crate::toolkit::Ui<'_>) {
        for (response, text) in self.0.tooltips.lock().unwrap().drain(..) {
            ui.tooltip(&response, text);
        }
        if let Some(text) = self.0.clipboard.lock().unwrap().take() {
            ui.copy_text(text);
        }
    }
    pub fn data<R>(&self, f: impl FnOnce(&Data) -> R) -> R {
        f(&self.0.data.lock().unwrap())
    }
    pub fn data_mut<R>(&self, f: impl FnOnce(&mut Data) -> R) -> R {
        f(&mut self.0.data.lock().unwrap())
    }
    pub fn theme(&self) -> crate::toolkit::Theme {
        self.0
            .theme
            .lock()
            .unwrap()
            .unwrap_or_else(crate::toolkit::Theme::light)
    }
}

pub struct Ticker {
    tx: Option<std::sync::mpsc::Sender<std::time::Duration>>,
    worker: Option<std::thread::JoinHandle<()>>,
    interval: std::time::Duration,
}
impl Ticker {
    pub fn new(ctx: Context) -> Self {
        use std::{sync::mpsc, time::Duration};
        let (tx, rx) = mpsc::channel();
        let interval = Duration::from_millis(200);
        let worker = std::thread::Builder::new()
            .name("ui-refresh".into())
            .spawn(move || {
                let mut interval = interval;
                loop {
                    match rx.recv_timeout(interval) {
                        Ok(next) => interval = next,
                        Err(mpsc::RecvTimeoutError::Timeout) => ctx.request_repaint(),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .expect("start UI refresh timer");
        Self {
            tx: Some(tx),
            worker: Some(worker),
            interval,
        }
    }
    pub fn set_interval(&mut self, interval: std::time::Duration) {
        if interval != self.interval {
            self.interval = interval;
            if let Some(tx) = &self.tx {
                let _ = tx.send(interval);
            }
        }
    }
}
impl Drop for Ticker {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}


