use super::*;
use ratatui::{Terminal, backend::TestBackend};
#[test]
fn time_window_and_ticks_never_negative() {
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
    }
}

#[test]
fn tui_renders_full_headers_time_axis_canonical_status_and_rgb_colors() {
    let hub = Arc::new(Mutex::new(HubState::history(1000, None)));
    let _readers = crate::input::Sources {
        demo: true,
        ..Default::default()
    }
    .start(&hub)
    .unwrap();
    let mut app = ScopeTuiApp {
        title: "rtscope TUI".into(),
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
        snapshot: None,
        sidebar_open: true,
        side_tab: SideTab::Stats,
        controls: Vec::new(),
        control_table: TableState::default(),
        stats_table: TableState::default(),
        editing_control: false,
        edit_buf: String::new(),
        last_ingested: 1,
        last_data_at: Some(Instant::now()),
        measured_hz: 200.0,
        status_msg: "就绪".into(),
        status_err: false,
        should_quit: false,
        hits: ScopeUiHits::default(),
        drag_pan: None,
        drag_slider: None,
        last_click: None,
    };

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
        assert!(screen.contains("t(s)"), "missing time axis unit:\n{screen}");
        assert!(
            screen.contains("0.00s") || screen.contains("0.0s"),
            "missing 0s tick:\n{screen}"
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

    assert_eq!(SERIES_COLORS[0], Color::LightRed);
    assert_eq!(SERIES_COLORS[1], Color::LightGreen);
    assert_eq!(SERIES_COLORS[2], Color::LightYellow);
}
