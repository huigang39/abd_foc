use super::*;

pub(super) fn initialize(args: &[String]) -> Result<AppState, String> {
    let explicit_ecat_nic = find_option(args, "--interface")
        .filter(|s| !s.eq_ignore_ascii_case("swd") && !s.eq_ignore_ascii_case("jtag"));
    let active_jlink = crate::tool::session_share::find_jlink_session(explicit_jlink_probe(args)?)
        .ok()
        .flatten();
    let active_ecat = find_ethercat_session_any(explicit_ecat_nic.as_deref())
        .ok()
        .flatten();
    let profile = if let Some(explicit) = find_option(args, "--profile") {
        DeviceProfile::discover_optional(Some(&explicit))?
    } else if let Some(found) = DeviceProfile::discover_optional(None)? {
        Some(found)
    } else if let Some(prof_p) = active_jlink
        .as_ref()
        .and_then(|s| s.extras.profile.as_deref())
        .or_else(|| {
            active_ecat
                .as_ref()
                .and_then(|s| s.extras.profile.as_deref())
        })
    {
        DeviceProfile::discover_optional(Some(prof_p))?
    } else {
        None
    };
    let transport = if let Some(raw) = find_option(args, "--transport") {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ethercat" => Some(TransportKind::Ethercat),
            "jlink" | "j-link" => Some(TransportKind::Jlink),
            "canfd" | "can-fd" => Some(TransportKind::CanFd),
            _ => None,
        }
    } else if explicit_ecat_nic.is_some() {
        Some(TransportKind::Ethercat)
    } else if let Some(tr) = profile.as_ref().and_then(DeviceProfile::default_transport) {
        Some(tr)
    } else if active_ecat.is_some() && active_jlink.is_none() {
        Some(TransportKind::Ethercat)
    } else {
        None
    };
    let probe = explicit_jlink_probe(args)?
        .or_else(|| active_jlink.as_ref().and_then(|s| s.identity.probe))
        .or_else(|| profile.as_ref().and_then(|p| p.connection.probe));
    let device = find_option(args, "--device")
        .or_else(|| active_jlink.as_ref().map(|s| s.identity.device.clone()))
        .or_else(|| profile.as_ref().and_then(|p| p.connection.device.clone()));
    let interface = match find_option(args, "--interface") {
        Some(raw) if raw.eq_ignore_ascii_case("swd") || raw.eq_ignore_ascii_case("jtag") => {
            DebugInterface::parse(&raw)?
        }
        _ => profile
            .as_ref()
            .and_then(|p| p.connection.interface)
            .unwrap_or(DebugInterface::Swd),
    };
    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => profile
            .as_ref()
            .and_then(|p| p.connection.speed_khz)
            .unwrap_or(4_000),
    };
    let ethercat_interface = explicit_ecat_nic
        .or_else(|| active_ecat.as_ref().and_then(extract_ethercat_interface))
        .or_else(|| {
            profile
                .as_ref()
                .and_then(|p| p.connection.ethercat_interface.clone())
        });
    let slave = match find_option(args, "--slave") {
        Some(raw) => parse_u16(&raw, "--slave")?,
        None => active_ecat
            .as_ref()
            .and_then(extract_ethercat_slave)
            .or_else(|| profile.as_ref().and_then(|p| p.connection.slave))
            .unwrap_or(1),
    };
    let poll_hz = match find_option(args, "--hz") {
        Some(raw) => parse_f64(&raw, "--hz")?.clamp(1.0, 200.0),
        None => 20.0,
    };

    let elf_path = match &profile {
        Some(p) => p.resolved_elf(find_option(args, "--elf").as_deref()),
        None => find_option(args, "--elf").map(PathBuf::from),
    }
    .or_else(|| {
        active_jlink
            .as_ref()
            .and_then(|s| s.extras.elf.as_deref())
            .map(PathBuf::from)
    });
    let loaded_symbols = if let Some(path) = &elf_path {
        symbols::load(path)?.variables
    } else {
        Vec::new()
    };
    let mailbox_base = profile
        .as_ref()
        .and_then(DeviceProfile::mailbox_base_address);

    let mut watches = Vec::new();
    if let Some(p) = &profile {
        for mut e in p.pdo.txpdo.clone() {
            e.writable = false;
            if e.group.is_none() {
                e.group = Some("TxPDO".into());
            }
            let binding = e
                .resolve_for_transport_with_mailbox(transport, Some(&loaded_symbols), mailbox_base)
                .ok();
            watches.push(WatchItem::new(e, binding, false));
        }
        for mut e in p.pdo.rxpdo.clone() {
            if e.group.is_none() {
                e.group = Some("RxPDO".into());
            }
            let binding = e
                .resolve_for_transport_with_mailbox(transport, Some(&loaded_symbols), mailbox_base)
                .ok();
            watches.push(WatchItem::new(e, binding, false));
        }
        for mut e in p.sdo.clone() {
            if e.group.is_none() {
                e.group = Some("SDO".into());
            }
            let binding = e
                .resolve_for_transport_with_mailbox(transport, Some(&loaded_symbols), mailbox_base)
                .ok();
            watches.push(WatchItem::new(e, binding, false));
        }
    }
    for sym in collect_options(args, "--watch") {
        let (entry, binding) =
            make_entry_from_spec(&sym, transport, &loaded_symbols, mailbox_base)?;
        watches.push(WatchItem::new(entry, binding, true));
    }
    for var_spec in collect_options(args, "--var") {
        let (entry, binding) =
            make_entry_from_spec(&var_spec, transport, &loaded_symbols, mailbox_base)?;
        watches.push(WatchItem::new(entry, binding, true));
    }

    let start_paused = has_flag(args, "--paused") || watches.is_empty();
    let mut app = AppState {
        tab: if watches.is_empty() && !loaded_symbols.is_empty() {
            TabKind::Symbols
        } else if watches.is_empty() {
            TabKind::Discover
        } else {
            TabKind::Monitor
        },
        input_mode: InputMode::Normal,
        input_buf: String::new(),
        profile_name: profile.map(|p| p.name).unwrap_or_default(),
        mailbox_base,
        transport,
        probe,
        device,
        interface,
        speed_khz,
        ethercat_interface,
        slave,
        elf_path,
        symbols: loaded_symbols,
        symbol_query: String::new(),
        filtered_symbols: Vec::new(),
        symbol_table: TableState::default(),
        watches,
        watch_table: TableState::default(),
        discover_probes: Vec::new(),
        discover_sessions: Vec::new(),
        discover_adapters: Vec::new(),
        discover_focus: if active_jlink.is_some() || active_ecat.is_some() {
            DiscoverFocus::Sessions
        } else if transport == Some(TransportKind::Ethercat) {
            DiscoverFocus::Adapters
        } else {
            DiscoverFocus::Probes
        },
        session_table: TableState::default(),
        discover_table: TableState::default(),
        adapter_table: TableState::default(),
        shared_session: if transport != Some(TransportKind::Ethercat) {
            active_jlink
        } else {
            None
        },
        ecat_share_host: None,
        shared_ethercat: if transport == Some(TransportKind::Ethercat) {
            active_ecat
        } else {
            None
        },
        master: None,
        paused: start_paused,
        poll_hz,
        actual_hz: 0.0,
        poll_count: 0,
        last_ok_at: None,
        status_msg: "就绪".into(),
        status_err: false,
        hits: RtlinkHitMap::default(),
        last_click: None,
        should_quit: false,
    };
    if !app.watches.is_empty() {
        app.watch_table.select(Some(0));
    }
    app.rebuild_symbol_filter();
    app.refresh_discovery();

    Ok(app)
}
