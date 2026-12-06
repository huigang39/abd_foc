use crate::gui::{Context, Id, Ui};
#[derive(Clone, Default)]
struct Outline {
    scope: Option<Id>,
    current: Vec<Entry>,
    previous: Vec<Entry>,
    parent: Option<Id>,
    target: Option<Id>,
}
#[derive(Clone)]
struct Entry {
    id: Id,
    parent: Option<Id>,
    title: String,
}
fn key() -> Id {
    Id::new("outline")
}
fn update<R>(ctx: &Context, f: impl FnOnce(&mut Outline) -> R) -> R {
    ctx.data_mut(|d| {
        let mut o = d.get_temp::<Outline>(key()).unwrap_or_default();
        let r = f(&mut o);
        d.insert_temp(key(), o);
        r
    })
}
pub fn rotate_outline(ctx: &Context) {
    update(ctx, |o| {
        o.previous = std::mem::take(&mut o.current);
        o.parent = None;
    });
}
pub fn begin_outline(ctx: &Context, scope: impl std::hash::Hash) {
    let scope = Some(Id::new(scope));
    update(ctx, |o| {
        if o.scope != scope {
            *o = Outline {
                scope,
                ..Default::default()
            };
        }
    });
}
pub fn outline_entry(ui: &Ui, key: impl std::hash::Hash, title: &str) -> Id {
    let id = ui.id().with(("outline", key));
    update(ui.ctx(), |o| {
        if !title.is_empty() && !o.current.iter().any(|e| e.id == id) {
            o.current.push(Entry {
                id,
                parent: o.parent,
                title: title.into(),
            });
        }
    });
    id
}
pub fn outline_children<R>(ui: &mut Ui, parent: Id, body: impl FnOnce(&mut Ui) -> R) -> R {
    let prev = update(ui.ctx(), |o| o.parent.replace(parent));
    let result = body(ui);
    update(ui.ctx(), |o| o.parent = prev);
    result
}
pub fn outline_group<R>(
    ui: &mut Ui,
    key: impl std::hash::Hash,
    title: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = outline_entry(ui, key, title);
    outline_children(ui, id, body)
}
pub fn outline_targeted(ui: &Ui, anchor: Id) -> bool {
    update(ui.ctx(), |o| {
        let mut target = o.target;
        for _ in 0..=o.current.len() + o.previous.len() {
            let Some(id) = target else { return false };
            if id == anchor {
                if o.target == Some(anchor) {
                    o.target = None;
                }
                return true;
            }
            target = o
                .current
                .iter()
                .chain(&o.previous)
                .find(|e| e.id == id)
                .and_then(|e| e.parent);
        }
        false
    })
}
pub fn outline(ui: &mut Ui) {
    draw(ui, false);
}
pub fn outline_menu(ui: &mut Ui) {
    draw(ui, true);
}
fn draw(ui: &mut Ui, menu: bool) {
    let o = ui
        .data(|d| d.get_temp::<Outline>(key()))
        .unwrap_or_default();
    let entries = if o.current.is_empty() {
        o.previous
    } else {
        o.current
    };
    for e in &entries {
        let mut depth = 0;
        let mut parent = e.parent;
        while let Some(id) = parent {
            depth += 1;
            if depth > 8 {
                break;
            }
            parent = entries.iter().find(|e| e.id == id).and_then(|e| e.parent);
        }
        let title = format!("{}{title}", "  ".repeat(depth), title = e.title);
        let clicked = if menu {
            super::menu_item(ui, &title, true)
        } else {
            super::left_button(ui, &title, super::Tone::Ghost).clicked()
        };
        if clicked {
            update(ui.ctx(), |o| o.target = Some(e.id));
        }
    }
}


