use super::*;
use std::time::{Duration, Instant};
#[allow(clippy::too_many_arguments)]
pub fn make_synced_slider(
    init_v: f64,
    ext_memo: Memo<f64>,
    span_memo: Memo<f64>,
    min: Option<f64>,
    max: Option<f64>,
    default_max: Option<f64>,
    height_px: f32,
    disabled: bool,
    unit_memo: Memo<String>,
    on_commit: impl Fn(f64) + Clone + 'static,
) -> (Signal<f64>, AnyElement) {
    let val_sig = signal(init_v);
    let inter_sig = signal(false);
    let last_ts = Rc::new(RefCell::new(None::<Instant>));
    {
        let ts_sync = Rc::clone(&last_ts);
        effect(move || {
            let ext = ext_memo.get();
            if inter_sig.get_untracked() {
                return;
            }
            if ts_sync
                .borrow()
                .is_some_and(|t| t.elapsed() < Duration::from_millis(350))
            {
                return;
            }
            if (val_sig.get_untracked() - ext).abs() > 1e-6 {
                val_sig.set(ext);
            }
        });
    }
    let ts_chg = last_ts;
    let el = value_slider_box_opts(
        val_sig,
        inter_sig,
        span_memo,
        min,
        max,
        default_max,
        height_px,
        disabled,
        unit_memo,
        move |v| {
            *ts_chg.borrow_mut() = Some(Instant::now());
            on_commit(v);
        },
    );
    (val_sig, el)
}
