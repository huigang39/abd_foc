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
