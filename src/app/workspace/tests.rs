use super::*;
use egui::{Event, PointerButton, Rect, Vec2, pos2};

struct Preview;

#[test]
fn appearance_upgrade_preserves_custom_layouts_and_keeps_logs_optional() {
    let mut legacy = DockState::new(vec![Pane::Scope]);
    legacy
        .main_surface_mut()
        .split_left(NodeIndex::root(), 0.27, vec![Pane::Control]);
    let mut layouts = Layouts {
        appearance_version: 0,
        jlink: legacy.clone(),
        ethercat: legacy,
        ..Default::default()
    };
    let Node::Horizontal(split) = &mut layouts.ethercat.main_surface_mut()[NodeIndex::root()]
    else {
        panic!("expected split")
    };
    split.fraction = 0.4;
    let customized = serde_json::to_value(&layouts).unwrap()["ethercat"].clone();
    layouts.upgrade_appearance();
    assert!(layouts.jlink.find_tab(&Pane::Logs).is_none());
    assert_eq!(
        serde_json::to_value(&layouts).unwrap()["ethercat"],
        customized
    );
    // Opening logs explicitly is preserved on the next launch.
    open(&mut layouts.jlink, Pane::Logs);
    let before = serde_json::to_value(&layouts).unwrap();
    let mut reloaded: Layouts = serde_json::from_value(before.clone()).unwrap();
    reloaded.upgrade_appearance();
    assert_eq!(serde_json::to_value(&reloaded).unwrap(), before);
}

#[test]
fn initial_log_pane_is_closed_without_removing_custom_log_layouts() {
    let mut dock = Layouts::default().jlink;
    if let Node::Horizontal(split) = &mut dock.main_surface_mut()[NodeIndex::root()] {
        split.fraction = 0.26; // Layout saved by appearance version 1.
    }
    let scope = dock.find_tab(&Pane::Scope).unwrap().1;
    dock.main_surface_mut()
        .split_below(scope, 0.78, vec![Pane::Logs]);
    let mut layouts = Layouts {
        appearance_version: 1,
        jlink: dock.clone(),
        ethercat: dock,
        ..Default::default()
    };
    if let Node::Horizontal(split) = &mut layouts.ethercat.main_surface_mut()[NodeIndex::root()] {
        split.fraction = 0.4;
    }
    layouts.upgrade_appearance();
    assert!(layouts.jlink.find_tab(&Pane::Logs).is_none());
    assert!(layouts.ethercat.find_tab(&Pane::Logs).is_some());
}

#[test]
fn wider_scope_upgrades_only_the_previous_default_split() {
    let mut layouts = Layouts {
        appearance_version: 3,
        ..Default::default()
    };
    if let Node::Horizontal(split) = &mut layouts.jlink.main_surface_mut()[NodeIndex::root()] {
        split.fraction = 0.26;
    }
    if let Node::Horizontal(split) = &mut layouts.ethercat.main_surface_mut()[NodeIndex::root()] {
        split.fraction = 0.35;
    }
    let custom = serde_json::to_value(&layouts.ethercat).unwrap();
    layouts.upgrade_appearance();
    assert!(
        matches!(&layouts.jlink.main_surface()[NodeIndex::root()], Node::Horizontal(split) if (split.fraction - 0.22).abs() < 0.0001)
    );
    assert_eq!(serde_json::to_value(&layouts.ethercat).unwrap(), custom);
    let saved = serde_json::to_value(&layouts).unwrap();
    layouts.upgrade_appearance();
    assert_eq!(serde_json::to_value(&layouts).unwrap(), saved);
}

#[test]
fn ethercat_legacy_layout_upgrades_to_control_and_resizable_scope() {
    let mut layouts = Layouts {
        ethercat: DockState::new(vec![Pane::Ethercat]),
        ..Default::default()
    };
    layouts.upgrade_ethercat();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut layouts.ethercat, vec![]);
    }
    assert!(
        pane_rect(&layouts.ethercat, Pane::Scope).width()
            > pane_rect(&layouts.ethercat, Pane::Control).width()
    );
    let saved = serde_json::to_value(&layouts).unwrap();
    layouts.upgrade_ethercat();
    assert_eq!(saved, serde_json::to_value(&layouts).unwrap());
    open(&mut layouts.ethercat, Pane::Ethercat);
    open(&mut layouts.ethercat, Pane::Scope);
    assert!(layouts.ethercat.find_tab(&Pane::Control).is_some());
}
#[test]
fn configuration_outline_is_visible_on_the_right_and_v2_tabs_migrate_once() {
    let mut dock = DockState::new(vec![Pane::Configuration]);
    dock.main_surface_mut().split_left(
        NodeIndex::root(),
        0.31,
        vec![Pane::Navigation, Pane::Outline],
    );
    let mut layouts = Layouts {
        appearance_version: 2,
        configuration: dock,
        ..Default::default()
    };
    let runtime_before = serde_json::to_value(&layouts).unwrap()["jlink"].clone();
    layouts.upgrade_appearance();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        frame(&ctx, &mut layouts.configuration, vec![]);
    }
    let navigation = pane_rect(&layouts.configuration, Pane::Navigation);
    let configuration = pane_rect(&layouts.configuration, Pane::Configuration);
    let outline = pane_rect(&layouts.configuration, Pane::Outline);
    assert!(navigation.right() < configuration.left());
    assert!(configuration.right() < outline.left());
    assert!(configuration.width() > outline.width());
    assert_eq!(
        layouts
            .configuration
            .iter_all_tabs()
            .filter(|(_, p)| **p == Pane::Outline)
            .count(),
        1
    );
    assert_eq!(
        serde_json::to_value(&layouts).unwrap()["jlink"],
        runtime_before
    );
    let saved = serde_json::to_value(&layouts).unwrap();
    layouts.upgrade_appearance();
    assert_eq!(serde_json::to_value(&layouts).unwrap(), saved);
    let location = layouts.configuration.find_tab(&Pane::Outline).unwrap();
    layouts.configuration.remove_tab(location);
    open(&mut layouts.configuration, Pane::Outline);
    for _ in 0..3 {
        frame(&ctx, &mut layouts.configuration, vec![]);
    }
    assert!(
        pane_rect(&layouts.configuration, Pane::Configuration).right()
            < pane_rect(&layouts.configuration, Pane::Outline).left()
    );
}

impl TabViewer for Preview {
    type Tab = Pane;
    fn title(&mut self, pane: &mut Pane) -> egui::WidgetText {
        pane.title().into()
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut Pane) {
        ui.label("Preview");
    }
}
fn frame(ctx: &egui::Context, dock: &mut DockState<Pane>, events: Vec<Event>) {
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                pos2(0.0, 0.0),
                Vec2::new(1280.0, 800.0),
            )),
            events,
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                dock_area(dock, ui).show_inside(ui, &mut Preview);
            });
        },
    );
}
fn pane_rect(dock: &DockState<Pane>, pane: Pane) -> Rect {
    let (surface, node, _) = dock.find_tab(&pane).unwrap();
    dock[surface][node].rect().unwrap()
}
fn pointer(pos: egui::Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}
#[test]
fn layout_is_stable_on_click_and_gutter_resizes_only_when_dragged() {
    let ctx = egui::Context::default();
    let mut dock = Layouts::default().jlink;
    for _ in 0..3 {
        frame(&ctx, &mut dock, vec![]);
    }
    let before = pane_rect(&dock, Pane::Control);
    assert!(before.width() < pane_rect(&dock, Pane::Scope).width());
    let interior = before.center();
    frame(
        &ctx,
        &mut dock,
        vec![Event::PointerMoved(interior), pointer(interior, true)],
    );
    frame(&ctx, &mut dock, vec![pointer(interior, false)]);
    for _ in 0..10 {
        frame(&ctx, &mut dock, vec![]);
    }
    assert_eq!(pane_rect(&dock, Pane::Control), before);
    let gutter = pos2(before.right() + 4.0, before.center().y);
    frame(&ctx, &mut dock, vec![Event::PointerMoved(gutter)]);
    frame(&ctx, &mut dock, vec![pointer(gutter, true)]);
    let moved = gutter + Vec2::new(90.0, 0.0);
    frame(&ctx, &mut dock, vec![Event::PointerMoved(moved)]);
    frame(&ctx, &mut dock, vec![pointer(moved, false)]);
    frame(&ctx, &mut dock, vec![]);
    assert!(pane_rect(&dock, Pane::Control).width() > before.width() + 50.0);
}
#[test]
fn floating_closed_and_reopened_panes_roundtrip_without_duplicates() {
    let mut layouts = Layouts::default();
    let source = layouts.jlink.find_tab(&Pane::Scope).unwrap();
    layouts.jlink.detach_tab(
        source,
        Rect::from_min_size(pos2(80.0, 90.0), Vec2::new(600.0, 400.0)),
    );
    open(&mut layouts.jlink, Pane::Logs);
    open(&mut layouts.jlink, Pane::Logs);
    let config = serde_json::to_value(&layouts).unwrap()["configuration"].clone();
    let bytes = serde_json::to_vec(&layouts).unwrap();
    let mut restored: Layouts = serde_json::from_slice(&bytes).unwrap();
    assert!(!restored.jlink.find_tab(&Pane::Scope).unwrap().0.is_main());
    assert_eq!(
        restored
            .jlink
            .iter_all_tabs()
            .filter(|(_, p)| **p == Pane::Logs)
            .count(),
        1
    );
    let location = restored.jlink.find_tab(&Pane::Control).unwrap();
    restored.jlink.remove_tab(location);
    open(&mut restored.jlink, Pane::Control);
    assert!(restored.jlink.find_tab(&Pane::Control).is_some());
    assert_eq!(
        serde_json::to_value(&restored).unwrap()["configuration"],
        config
    );
}

#[test]
fn floating_geometry_survives_a_fresh_context() {
    let mut layouts = Layouts::default();
    let source = layouts.jlink.find_tab(&Pane::Scope).unwrap();
    let surface = layouts.jlink.detach_tab(
        source,
        Rect::from_min_size(pos2(120.0, 100.0), Vec2::new(600.0, 400.0)),
    );
    let ctx = egui::Context::default();
    for _ in 0..4 {
        frame(&ctx, &mut layouts.jlink, vec![]);
    }
    let initial = layouts.jlink.get_window_state(surface).unwrap().rect();
    assert!(initial.is_finite());
    let corner = initial.max - Vec2::splat(1.0);
    frame(&ctx, &mut layouts.jlink, vec![Event::PointerMoved(corner)]);
    frame(&ctx, &mut layouts.jlink, vec![pointer(corner, true)]);
    let moved = corner + Vec2::new(80.0, 50.0);
    frame(&ctx, &mut layouts.jlink, vec![Event::PointerMoved(moved)]);
    frame(&ctx, &mut layouts.jlink, vec![pointer(moved, false)]);
    frame(&ctx, &mut layouts.jlink, vec![]);
    let before = layouts.jlink.get_window_state(surface).unwrap().rect();
    assert!(before.width() > initial.width() + 60.0);
    assert!(before.height() > initial.height() + 30.0);
    let bytes = serde_json::to_vec(&layouts).unwrap();
    let mut restored: Layouts = serde_json::from_slice(&bytes).unwrap();
    let fresh = egui::Context::default();
    for _ in 0..4 {
        frame(&fresh, &mut restored.jlink, vec![]);
    }
    let after = restored.jlink.get_window_state(surface).unwrap().rect();
    assert!(
        (after.min - before.min).length() < 2.0,
        "{before:?} -> {after:?}"
    );
    assert!(
        (after.size() - before.size()).length() < 2.0,
        "{before:?} -> {after:?}"
    );
}
