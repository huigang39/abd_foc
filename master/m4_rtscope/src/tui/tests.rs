use super::*;
use ratatui::{Terminal, backend::TestBackend};

fn make_test_app(zh: bool, hub: Arc<Mutex<HubState>>) -> ScopeTuiApp {
    ScopeTuiApp {
        zh,
        title: if zh {
            "rtscope 终端示波器".into()
        } else {
            "rtscope TUI".into()
        },
        hub,
        link: ControlLink::default(),
        pages: Vec::new(),
        active_page: 0,
        next_page_seq: 2,
        page_scroll: 0,
        follow_active_page: true,
        auto_populated: false,
        window_s: 3.0,
        follow: true,
        paused: false,
        pan_end_s: None,
        ring: PyramidRing::new(1000, false),
        channels_cache: Arc::from([]),
        synced_ingested: 0,
        synced_revision: 0,
        synced_clear_seq: 0,
        frozen_snapshot: None,
        sidebar_open: true,
        side_tab: SideTab::Stats,
        controls: Vec::new(),
        control_table: TableState::default(),
        stats_table: TableState::default(),
        editing_control: false,
        edit_buf: String::new(),
        last_ingested: 1,
        rate_base_idx: 1,
        rate_check_at: Instant::now(),
        last_data_at: Some(Instant::now()),
        measured_hz: 200.0,
        status_msg: if zh { "就绪".into() } else { "Ready".into() },
        status_err: false,
        should_quit: false,
        hits: ScopeUiHits::default(),
        drag_pan: None,
        drag_slider: None,
        last_click: None,
    }
}

#[test]
fn time_window_and_ticks_never_negative_and_use_unit_spacing() {
    let (t0, t1) = clamp_time_window(-2.8, 3.0);
    assert_eq!(t0, 0.0);
    assert!((t1 - 3.0).abs() < 1e-9);

    let (step, ticks) = compute_time_ticks(0.0, 3.0, 80);
    assert!(step > 0.0);
    assert!(!ticks.is_empty());
    for tk in &ticks {
        assert!(*tk >= 0.0);
        let lbl = format_time_label(*tk, step);
        assert!(!lbl.starts_with('-'));
        assert!(lbl.ends_with(" s"), "expected spaced unit in {lbl}");
    }
}

#[test]
fn clear_buffer_resets_rate_base_index_so_measured_hz_recovers() {
    let hub = Arc::new(Mutex::new(HubState::history(1000, Some(100.0))));
    {
        let mut g = hub.lock().unwrap();
        for _ in 0..500 {
            g.ingest_line("iq=1.5");
        }
    }
    let mut app = make_test_app(false, Arc::clone(&hub));
    app.rate_base_idx = 500;
    app.last_ingested = 500;
    app.clear_buffer();
    assert_eq!(app.rate_base_idx, 0);
    assert_eq!(app.last_ingested, 0);
    {
        let mut g = hub.lock().unwrap();
        for _ in 0..80 {
            g.ingest_line("iq=2.0");
        }
    }
    app.rate_check_at = Instant::now() - Duration::from_millis(500);
    app.refresh_measured_rate();
    assert!(
        app.measured_hz > 100.0,
        "measured_hz stuck at {}",
        app.measured_hz
    );
}

#[test]
fn tui_renders_full_headers_time_axis_canonical_status_and_bilingual_parity() {
    let hub = Arc::new(Mutex::new(HubState::history(1000, None)));
    let _readers = crate::input::Sources {
        demo: true,
        ..Default::default()
    }
    .start(&hub)
    .unwrap();
    let mut app = make_test_app(true, Arc::clone(&hub));

    for width in [88u16, 120u16] {
        let backend = TestBackend::new(width, 26);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_scope_ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let mut screen = String::new();
        for y in 0..buf.area.height {
            let mut x = 0u16;
            while x < buf.area.width {
                let sym = buf[(x, y)].symbol();
                screen.push_str(sym);
                let adv = cell_width(sym).max(1) as u16;
                x = x.saturating_add(adv);
            }
            screen.push('\n');
        }
        assert!(
            screen.contains("| 在线 |"),
            "missing canonical online status:\n{screen}"
        );
        assert!(
            screen.contains("3.00 s"),
            "missing spaced 3.00 s window:\n{screen}"
        );
        assert!(
            !screen.contains("待机"),
            "must never contain standby:\n{screen}"
        );
        assert!(
            !screen.contains("保持跟随"),
            "must not contain keep-follow:\n{screen}"
        );
        assert!(
            screen.contains("最大值"),
            "max header truncated at width {width}:\n{screen}"
        );
        assert!(
            screen.contains("最小值"),
            "min header truncated at width {width}:\n{screen}"
        );
        assert!(
            screen.contains("平均值"),
            "mean header truncated at width {width}:\n{screen}"
        );
        assert!(
            screen.contains("有效值"),
            "rms header truncated at width {width}:\n{screen}"
        );
        assert!(
            screen.contains("t (s)"),
            "missing time axis unit:\n{screen}"
        );
        assert!(
            screen.contains("0.00 s") || screen.contains("0.0 s"),
            "missing 0 s tick:\n{screen}"
        );
        assert!(screen.contains("示波器 1"), "missing page tab:\n{screen}");
        assert!(
            screen.contains("[+示波器]"),
            "missing add page button:\n{screen}"
        );
        assert!(
            screen.contains("[+子示波器]"),
            "missing add panel button:\n{screen}"
        );
        assert!(
            !screen.contains("[-子示波器]"),
            "redundant delete panel button must not exist:\n{screen}"
        );
        assert!(
            screen.contains("[×]"),
            "missing per-panel close button:\n{screen}"
        );
    }

    app.add_new_panel();
    assert_eq!(app.current_page().panels.len(), 2);
    app.remove_active_panel();
    assert_eq!(app.current_page().panels.len(), 1);
    app.remove_active_panel();
    assert_eq!(app.current_page().panels.len(), 0);
    app.add_new_page();
    assert_eq!(app.pages.len(), 2);
    assert_eq!(app.active_page, 1);
    app.remove_page_at(1);
    assert_eq!(app.pages.len(), 1);

    for _ in 0..24 {
        app.add_new_page();
    }
    assert_eq!(app.pages.len(), 25);
    for width in [88u16, 140u16] {
        let backend = TestBackend::new(width, 26);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw_scope_ui(f, &mut app)).unwrap();
        let buf = terminal.backend().buffer();
        let mut row0 = String::new();
        let mut x0 = 0u16;
        while x0 < buf.area.width {
            let sym = buf[(x0, 0)].symbol();
            row0.push_str(sym);
            x0 = x0.saturating_add(cell_width(sym).max(1) as u16);
        }
        let mut row1 = String::new();
        let mut x = 0u16;
        while x < buf.area.width {
            let sym = buf[(x, 1)].symbol();
            row1.push_str(sym);
            x = x.saturating_add(cell_width(sym).max(1) as u16);
        }
        assert!(
            row0.contains("[+示波器]"),
            "add page missing in top bar at width {width}: {row0}"
        );
        assert!(
            row0.contains("[+子示波器]"),
            "add panel missing in top bar at width {width}: {row0}"
        );
        assert!(
            !row1.contains("[+示波器]"),
            "add page should not be in page tabs row: {row1}"
        );
        assert!(
            row1.contains("示波器 25"),
            "active page 25 not visible at width {width}: {row1}"
        );
        assert!(
            row1.contains("‹"),
            "left overflow arrow missing at width {width}: {row1}"
        );
    }

    let mut en_app = make_test_app(false, Arc::clone(&hub));
    let backend = TestBackend::new(120, 26);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| draw_scope_ui(f, &mut en_app)).unwrap();
    let buf = terminal.backend().buffer();
    let mut en_screen = String::new();
    for y in 0..buf.area.height {
        let mut x = 0u16;
        while x < buf.area.width {
            let sym = buf[(x, y)].symbol();
            en_screen.push_str(sym);
            x = x.saturating_add(cell_width(sym).max(1) as u16);
        }
        en_screen.push('\n');
    }
    assert!(en_screen.contains("| Online |"));
    assert!(en_screen.contains("Scope 1"));
    assert!(en_screen.contains("[+Scope]"));
    assert!(en_screen.contains("[+Panel]"));
    assert!(en_screen.contains("3.00 s"));

    assert_eq!(SERIES_COLORS[0], Color::LightRed);
    assert_eq!(SERIES_COLORS[1], Color::LightGreen);
    assert_eq!(SERIES_COLORS[2], Color::LightYellow);
}
