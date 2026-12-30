use gimli::{AttributeValue as Attr, Dwarf, EndianSlice, RunTimeEndian};
use object::{Object, ObjectSection, ObjectSymbol, SectionFlags, elf};
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    collections::HashMap,
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerBytes {
    pub hw: u64,
    pub algo: u64,
    pub app: u64,
}

impl LayerBytes {
    pub fn total(self) -> u64 {
        self.hw.saturating_add(self.algo).saturating_add(self.app)
    }

    pub fn from_value(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        Some(Self {
            hw: obj.get("hw")?.as_u64()?,
            algo: obj.get("algo")?.as_u64()?,
            app: obj.get("app")?.as_u64()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Layer {
    Hw = 1,
    Algo = 2,
    App = 3,
}

impl Layer {
    fn code(self) -> u8 {
        self as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SymbolLayer {
    Known(Layer),
    Ambiguous,
}

fn insert_symbol_layer(map: &mut HashMap<String, SymbolLayer>, name: &str, layer: Layer) {
    if name.is_empty() {
        return;
    }
    match map.get_mut(name) {
        None => {
            map.insert(name.to_owned(), SymbolLayer::Known(layer));
        }
        Some(slot) => {
            if *slot != SymbolLayer::Known(layer) {
                *slot = SymbolLayer::Ambiguous;
            }
        }
    }
}

fn lookup_symbol_layer(map: &HashMap<String, SymbolLayer>, name: &str) -> Option<Layer> {
    if let Some(SymbolLayer::Known(layer)) = map.get(name) {
        return Some(*layer);
    }
    let stripped = strip_compiler_suffixes(name);
    if stripped != name
        && let Some(SymbolLayer::Known(layer)) = map.get(stripped)
    {
        return Some(*layer);
    }
    None
}

fn strip_compiler_suffixes(name: &str) -> &str {
    let mut current = name;
    for marker in [
        ".lto_priv.",
        ".constprop.",
        ".part.",
        ".isra.",
        ".cold",
        ".str1.",
        ".str2.",
        ".str4.",
    ] {
        if let Some(idx) = current.find(marker) {
            current = &current[..idx];
        }
    }
    current
}

fn layer_from_path(path: &str) -> Option<Layer> {
    let mut found = None;
    for segment in path.split(['/', '\\']) {
        match segment {
            "s3_algorithms" => found = Some(Layer::Algo),
            "s4_application" => found = Some(Layer::App),
            "s2_hardware" | "s1_boot" => found = Some(Layer::Hw),
            _ => {}
        }
    }
    if found.is_some() {
        return found;
    }
    let lower = path.to_ascii_lowercase();
    if lower.contains("hpm_sdk")
        || lower.contains("hpm-sdk")
        || lower.contains("stm32cube")
        || lower.contains("cmsis")
        || lower.contains("newlib")
        || lower.contains("libgcc")
    {
        return Some(Layer::Hw);
    }
    None
}

fn is_mixed_lto_object(object_name: &str) -> bool {
    let base = object_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(object_name);
    base.contains(".ltrans")
        || base.eq_ignore_ascii_case("realtime.o")
        || base.contains("_lto_realtime_")
}

fn layer_from_object_name(object_name: &str) -> Option<Layer> {
    if is_mixed_lto_object(object_name) {
        return None;
    }
    let base = object_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(object_name)
        .to_ascii_lowercase();
    if base.starts_with("sdk_")
        || base.contains("_hal")
        || base.contains("_cmsis_")
        || base.contains("_startup")
        || base.contains("libm")
        || base.contains("libc")
        || base.contains("libgcc")
        || base.starts_with("c_")
        || base.starts_with("m_")
        || base.starts_with("g_")
        || base.contains(".l(")
        || base.contains(".a(")
        || base.contains("build_identity")
    {
        return Some(Layer::Hw);
    }
    if base.ends_with("_algo.o")
        || base.contains("_algo_")
        || base.contains("_algospill_")
        || base.contains("layer_algo")
        || base.contains("_lto_algo_")
    {
        return Some(Layer::Algo);
    }
    if base.ends_with("_app.o")
        || base.contains("_app_")
        || base.contains("_apphi_")
        || base.contains("layer_app")
        || base.contains("_lto_app_")
        || base.contains("_lto_apphi_")
    {
        return Some(Layer::App);
    }
    if base.ends_with("_hw.o") || base.contains("_hw_") || base.contains("_lto_hw_") {
        return Some(Layer::Hw);
    }
    None
}

fn symbol_from_section_name(sec_name: &str) -> Option<&str> {
    for prefix in [
        ".text.startup.",
        ".text.unlikely.",
        ".text.hot.",
        ".text.",
        ".rodata.",
        ".srodata.",
        ".data.",
        ".sdata.",
        ".fast.",
        ".fast_ram.init.",
    ] {
        if let Some(rest) = sec_name.strip_prefix(prefix) {
            if !rest.is_empty()
                && !rest.starts_with("cst")
                && !rest.starts_with("str1.")
                && !rest.starts_with("CSWTCH.")
            {
                return Some(rest);
            }
        }
    }
    None
}

type R<'a> = EndianSlice<'a, RunTimeEndian>;

struct DieRecord {
    is_subprogram: bool,
    is_variable: bool,
    name: Option<String>,
    linkage_name: Option<String>,
    decl_layer: Option<Layer>,
    origin: Option<usize>,
    ranges: Vec<Range<u64>>,
    var_addr: Option<u64>,
}

struct DwarfAttribution {
    subprogram_ranges: Vec<(Range<u64>, Layer)>,
    line_ranges: Vec<(Range<u64>, Layer)>,
    var_addrs: HashMap<u64, Layer>,
    symbol_layers: HashMap<String, SymbolLayer>,
}

fn static_address(
    dwarf: &Dwarf<R<'_>>,
    unit: &gimli::Unit<R<'_>>,
    value: Attr<R<'_>>,
) -> Option<u64> {
    let Attr::Exprloc(expr) = value else {
        return None;
    };
    let mut ops = expr.operations(unit.encoding());
    let address = match ops.next().ok()?? {
        gimli::Operation::Address { address } => address,
        gimli::Operation::AddressIndex { index } => dwarf.address(unit, index).ok()?,
        _ => return None,
    };
    ops.next().ok()?.is_none().then_some(address)
}

fn resolve_file_layer(
    dwarf: &Dwarf<R<'_>>,
    unit: &gimli::Unit<R<'_>>,
    header: &gimli::LineProgramHeader<R<'_>>,
    file_index: u64,
) -> Option<Layer> {
    let entry = header.file(file_index)?;
    let mut full = String::new();
    if let Some(comp_dir) = &unit.comp_dir {
        let dir = comp_dir.to_string_lossy();
        if !dir.is_empty() {
            full.push_str(&dir);
            full.push('/');
        }
    }
    if let Some(dir_attr) = entry.directory(header)
        && let Ok(dir) = dwarf.attr_string(unit, dir_attr)
    {
        let dir_s = dir.to_string_lossy();
        if !dir_s.is_empty() {
            if dir_s.starts_with('/')
                || dir_s.starts_with('\\')
                || dir_s.as_bytes().get(1) == Some(&b':')
            {
                full.clear();
            }
            full.push_str(&dir_s);
            full.push('/');
        }
    }
    if let Ok(path_name) = dwarf.attr_string(unit, entry.path_name()) {
        let name_s = path_name.to_string_lossy();
        if name_s.starts_with('/')
            || name_s.starts_with('\\')
            || name_s.as_bytes().get(1) == Some(&b':')
        {
            full.clear();
        }
        full.push_str(&name_s);
    }
    layer_from_path(&full)
}

fn extract_dwarf(file: &object::File<'_>) -> DwarfAttribution {
    let mut out = DwarfAttribution {
        subprogram_ranges: Vec::new(),
        line_ranges: Vec::new(),
        var_addrs: HashMap::new(),
        symbol_layers: HashMap::new(),
    };
    let endian = if file.is_little_endian() {
        RunTimeEndian::Little
    } else {
        RunTimeEndian::Big
    };
    let Ok(sections) = gimli::DwarfSections::load(|id| -> Result<_, ()> {
        Ok(file
            .section_by_name(id.name())
            .and_then(|s| s.uncompressed_data().ok())
            .unwrap_or(Cow::Borrowed(&[])))
    }) else {
        return out;
    };
    let dwarf = sections.borrow(|s| EndianSlice::new(s, endian));
    let mut records = HashMap::<usize, DieRecord>::new();
    let mut units = dwarf.units();

    while let Ok(Some(header)) = units.next() {
        let Ok(unit) = dwarf.unit(header) else {
            continue;
        };
        let cu_layer = unit
            .name
            .as_ref()
            .and_then(|n| layer_from_path(&n.to_string_lossy()));

        let mut file_layer_cache = HashMap::<u64, Option<Layer>>::new();
        let line_program = unit.line_program.clone();

        if let Some(program) = line_program.clone() {
            let line_header = program.header().clone();
            let mut rows = program.rows();
            let mut prev: Option<(u64, Option<Layer>)> = None;
            while let Ok(Some((_, row))) = rows.next_row() {
                let addr = row.address();
                if let Some((prev_addr, Some(prev_layer))) = prev
                    && addr > prev_addr
                {
                    out.line_ranges.push((prev_addr..addr, prev_layer));
                }
                if row.end_sequence() {
                    prev = None;
                } else {
                    let idx = row.file_index();
                    let layer = *file_layer_cache
                        .entry(idx)
                        .or_insert_with(|| resolve_file_layer(&dwarf, &unit, &line_header, idx));
                    prev = Some((addr, layer.or(cu_layer)));
                }
            }
        }

        let line_header_ref = line_program.as_ref().map(|p| p.header().clone());
        let mut cursor = unit.entries();
        while let Ok(Some(die)) = cursor.next_dfs() {
            let tag = die.tag();
            let is_subprogram = tag == gimli::DW_TAG_subprogram;
            let is_variable = tag == gimli::DW_TAG_variable;
            if !is_subprogram && !is_variable {
                continue;
            }
            let Some(key) = die.offset().to_debug_info_offset(&unit.header).map(|o| o.0) else {
                continue;
            };
            let mut name = None;
            let mut linkage_name = None;
            let mut decl_file = None;
            let mut origin = None;
            let mut var_addr = None;
            for attr in die.attrs() {
                match attr.name() {
                    gimli::DW_AT_name => {
                        if let Ok(s) = dwarf.attr_string(&unit, attr.value()) {
                            name = Some(s.to_string_lossy().into_owned());
                        }
                    }
                    gimli::DW_AT_linkage_name | gimli::DW_AT_MIPS_linkage_name => {
                        if let Ok(s) = dwarf.attr_string(&unit, attr.value()) {
                            linkage_name = Some(s.to_string_lossy().into_owned());
                        }
                    }
                    gimli::DW_AT_decl_file => {
                        decl_file = match attr.value() {
                            Attr::FileIndex(idx) => Some(idx),
                            other => other.udata_value(),
                        };
                    }
                    gimli::DW_AT_abstract_origin | gimli::DW_AT_specification => {
                        origin = match attr.value() {
                            Attr::UnitRef(o) => o.to_debug_info_offset(&unit.header).map(|x| x.0),
                            Attr::DebugInfoRef(o) => Some(o.0),
                            _ => None,
                        };
                    }
                    gimli::DW_AT_location if is_variable => {
                        var_addr = static_address(&dwarf, &unit, attr.value());
                    }
                    _ => {}
                }
            }

            let decl_layer = decl_file.and_then(|idx| {
                if let Some(lh) = &line_header_ref {
                    *file_layer_cache
                        .entry(idx)
                        .or_insert_with(|| resolve_file_layer(&dwarf, &unit, lh, idx))
                } else {
                    None
                }
            });
            let decl_layer = decl_layer.or(cu_layer);

            let mut ranges = Vec::new();
            if is_subprogram && let Ok(mut iter) = dwarf.die_ranges(&unit, die) {
                while let Ok(Some(r)) = iter.next() {
                    if r.end > r.begin {
                        ranges.push(r.begin..r.end);
                    }
                }
            }

            records.insert(
                key,
                DieRecord {
                    is_subprogram,
                    is_variable,
                    name,
                    linkage_name,
                    decl_layer,
                    origin,
                    ranges,
                    var_addr,
                },
            );
        }
    }

    for rec in records.values() {
        let mut layer = rec.decl_layer;
        let mut name = rec.name.as_deref();
        let mut linkage = rec.linkage_name.as_deref();
        let mut cur_origin = rec.origin;
        for _ in 0..6 {
            let Some(orig_key) = cur_origin else {
                break;
            };
            let Some(orig) = records.get(&orig_key) else {
                break;
            };
            if layer.is_none() {
                layer = orig.decl_layer;
            }
            if name.is_none() {
                name = orig.name.as_deref();
            }
            if linkage.is_none() {
                linkage = orig.linkage_name.as_deref();
            }
            cur_origin = orig.origin;
        }
        let Some(layer) = layer else {
            continue;
        };
        if let Some(n) = name {
            insert_symbol_layer(&mut out.symbol_layers, n, layer);
        }
        if let Some(ln) = linkage {
            insert_symbol_layer(&mut out.symbol_layers, ln, layer);
        }
        if rec.is_subprogram {
            for r in &rec.ranges {
                out.subprogram_ranges.push((r.clone(), layer));
            }
        }
        if rec.is_variable
            && let Some(addr) = rec.var_addr
        {
            out.var_addrs.entry(addr).or_insert(layer);
        }
    }

    out
}

#[derive(Clone, Debug)]
struct MapSpan {
    vma: u64,
    size: u64,
    section_name: String,
    object_name: String,
}

fn hex_u64(token: &str) -> Option<u64> {
    let digits = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))?;
    u64::from_str_radix(digits, 16).ok()
}

fn parse_gnu_ld_map(map: &str) -> Vec<MapSpan> {
    let lines: Vec<&str> = map.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| line.trim() == "Linker script and memory map")
    else {
        return Vec::new();
    };
    let mut result = Vec::new();
    let mut current_sec: Option<(u64, u64)> = None;
    let mut sec_entries: Vec<MapSpan> = Vec::new();

    let flush = |sec: Option<(u64, u64)>, entries: &mut Vec<MapSpan>, out: &mut Vec<MapSpan>| {
        if let Some((_, sec_end)) = sec {
            for i in 0..entries.len() {
                let entry = &entries[i];
                if entry.size == 0 {
                    continue;
                }
                let next_addr = entries.get(i + 1).map_or(sec_end, |e| e.vma);
                if next_addr <= entry.vma {
                    continue;
                }
                let end = entry
                    .vma
                    .saturating_add(entry.size)
                    .min(next_addr)
                    .min(sec_end);
                if end > entry.vma {
                    out.push(MapSpan {
                        vma: entry.vma,
                        size: end - entry.vma,
                        section_name: entry.section_name.clone(),
                        object_name: entry.object_name.clone(),
                    });
                }
            }
        }
        entries.clear();
    };

    let mut i = start + 1;
    while i < lines.len() {
        let line = lines[i];
        if line.starts_with("OUTPUT(") || line.starts_with("Cross Reference Table") {
            break;
        }
        if !line.is_empty() && !line.starts_with(char::is_whitespace) {
            flush(current_sec, &mut sec_entries, &mut result);
            current_sec = None;
            let tokens: Vec<&str> = line.split_whitespace().collect();
            if tokens.len() >= 3
                && let (Some(vma), Some(size)) = (hex_u64(tokens[1]), hex_u64(tokens[2]))
            {
                current_sec = Some((vma, vma.saturating_add(size)));
            } else if tokens.len() == 1
                && i + 1 < lines.len()
                && lines[i + 1].starts_with(char::is_whitespace)
            {
                let next_tokens: Vec<&str> = lines[i + 1].split_whitespace().collect();
                if next_tokens.len() >= 2
                    && let (Some(vma), Some(size)) =
                        (hex_u64(next_tokens[0]), hex_u64(next_tokens[1]))
                {
                    current_sec = Some((vma, vma.saturating_add(size)));
                    i += 1;
                }
            }
            i += 1;
            continue;
        }
        if current_sec.is_some() && line.starts_with(' ') && !line.starts_with("  ") {
            let trimmed = line.trim();
            if trimmed.starts_with("*fill*") {
                let tokens: Vec<&str> = trimmed.split_whitespace().collect();
                if tokens.len() >= 3
                    && let (Some(vma), Some(size)) = (hex_u64(tokens[1]), hex_u64(tokens[2]))
                {
                    sec_entries.push(MapSpan {
                        vma,
                        size,
                        section_name: "*fill*".into(),
                        object_name: String::new(),
                    });
                }
            } else if trimmed.starts_with('.') {
                let tokens: Vec<&str> = trimmed.split_whitespace().collect();
                if tokens.len() >= 4
                    && let (Some(vma), Some(size)) = (hex_u64(tokens[1]), hex_u64(tokens[2]))
                {
                    sec_entries.push(MapSpan {
                        vma,
                        size,
                        section_name: tokens[0].to_owned(),
                        object_name: tokens[3..].join(" "),
                    });
                } else if tokens.len() == 1 && i + 1 < lines.len() {
                    let next_tokens: Vec<&str> = lines[i + 1].split_whitespace().collect();
                    if next_tokens.len() >= 3
                        && let (Some(vma), Some(size)) =
                            (hex_u64(next_tokens[0]), hex_u64(next_tokens[1]))
                    {
                        sec_entries.push(MapSpan {
                            vma,
                            size,
                            section_name: tokens[0].to_owned(),
                            object_name: next_tokens[2..].join(" "),
                        });
                        i += 1;
                    }
                }
            }
        }
        i += 1;
    }
    flush(current_sec, &mut sec_entries, &mut result);
    result
}

fn parse_armlink_map(map: &str) -> Vec<MapSpan> {
    let mut in_map = false;
    let mut in_exec = false;
    let mut out = Vec::new();
    for raw in map.lines() {
        let line = raw.trim();
        if line == "Memory Map of the image" {
            in_map = true;
            continue;
        }
        if !in_map {
            continue;
        }
        if line == "Image component sizes" {
            break;
        }
        if line.starts_with("Execution Region ") {
            in_exec = true;
            continue;
        }
        if !in_exec || !line.starts_with("0x") {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 6 {
            continue;
        }
        let (Some(vma), Some(size)) = (hex_u64(tokens[0]), hex_u64(tokens[1])) else {
            continue;
        };
        if size == 0 {
            continue;
        }
        let object_name = tokens.last().copied().unwrap_or_default().to_owned();
        let section_name = tokens
            .get(tokens.len().saturating_sub(2))
            .copied()
            .unwrap_or_default()
            .to_owned();
        out.push(MapSpan {
            vma,
            size,
            section_name,
            object_name,
        });
    }
    out
}

fn parse_map(map: &str) -> Vec<MapSpan> {
    let gnu = parse_gnu_ld_map(map);
    if !gnu.is_empty() {
        gnu
    } else {
        parse_armlink_map(map)
    }
}

struct FlashSection {
    vma: u64,
    size: u64,
    owners: Vec<u8>,
}

impl FlashSection {
    fn assign(&mut self, addr: u64, len: u64, layer: Layer) {
        if len == 0 {
            return;
        }
        let sec_end = self.vma.saturating_add(self.size);
        let start = addr.max(self.vma);
        let end = addr.saturating_add(len).min(sec_end);
        if start >= end {
            return;
        }
        let lo = (start - self.vma) as usize;
        let hi = (end - self.vma) as usize;
        let code = layer.code();
        for slot in &mut self.owners[lo..hi] {
            if *slot == 0 {
                *slot = code;
            }
        }
    }
}

pub(crate) fn analyze_image_layers(
    elf_bytes: &[u8],
    map_text: Option<&str>,
    flash_base: u64,
    flash_bytes: u64,
    total_used_bytes: u64,
) -> Option<LayerBytes> {
    if total_used_bytes == 0 || flash_bytes == 0 {
        return None;
    }
    let segments = crate::compiler::elf32_load_segments(elf_bytes).ok()?;
    let file = object::File::parse(elf_bytes).ok()?;
    let flash_end = flash_base.saturating_add(flash_bytes);

    let mut sections = Vec::<FlashSection>::new();
    for section in file.sections() {
        let SectionFlags::Elf { sh_flags } = section.flags() else {
            continue;
        };
        if sh_flags & u64::from(elf::SHF_ALLOC) == 0 {
            continue;
        }
        let Some((offset, size)) = section.file_range() else {
            continue;
        };
        if size == 0 || size > flash_bytes {
            continue;
        }
        let Some(section_end) = offset.checked_add(size) else {
            continue;
        };
        let in_flash = segments.iter().any(|seg| {
            let Some(seg_end) = seg.file_offset.checked_add(seg.file_size) else {
                return false;
            };
            if offset < seg.file_offset || section_end > seg_end {
                return false;
            }
            seg.load_address
                .checked_add(offset - seg.file_offset)
                .and_then(|load| Some((load, load.checked_add(size)?)))
                .is_some_and(|(load, load_end)| load >= flash_base && load_end <= flash_end)
        });
        if in_flash {
            sections.push(FlashSection {
                vma: section.address(),
                size,
                owners: vec![0u8; size as usize],
            });
        }
    }
    if sections.is_empty() {
        return None;
    }

    let dwarf = extract_dwarf(&file);
    let map_spans = map_text.map(parse_map).unwrap_or_default();

    let assign_all = |sections: &mut [FlashSection], addr: u64, len: u64, layer: Layer| {
        for sec in sections {
            if addr < sec.vma.saturating_add(sec.size) && addr.saturating_add(len) > sec.vma {
                sec.assign(addr, len, layer);
            }
        }
    };

    for (range, layer) in &dwarf.subprogram_ranges {
        assign_all(&mut sections, range.start, range.end - range.start, *layer);
    }

    let mut elf_symbols = Vec::<(u64, u64, String)>::new();
    for symbol in file.symbols() {
        if symbol.is_undefined() || symbol.size() == 0 {
            continue;
        }
        let addr = symbol.address();
        let size = symbol.size();
        let name = symbol.name().unwrap_or_default();
        if let Some(&layer) = dwarf.var_addrs.get(&addr) {
            assign_all(&mut sections, addr, size, layer);
        }
        if !name.is_empty() && !name.starts_with('$') {
            elf_symbols.push((addr, size, name.to_owned()));
        }
    }

    for (range, layer) in &dwarf.line_ranges {
        assign_all(&mut sections, range.start, range.end - range.start, *layer);
    }

    for (addr, size, name) in &elf_symbols {
        if let Some(layer) = lookup_symbol_layer(&dwarf.symbol_layers, name) {
            assign_all(&mut sections, *addr, *size, layer);
        }
    }

    for span in &map_spans {
        if let Some(sym) = symbol_from_section_name(&span.section_name)
            && let Some(layer) = lookup_symbol_layer(&dwarf.symbol_layers, sym)
        {
            assign_all(&mut sections, span.vma, span.size, layer);
            continue;
        }
        if let Some(layer) = layer_from_object_name(&span.object_name) {
            assign_all(&mut sections, span.vma, span.size, layer);
        }
    }

    let mut hw = 0u64;
    let mut algo = 0u64;
    let mut app = 0u64;
    for sec in &sections {
        for &owner in &sec.owners {
            match owner {
                2 => algo += 1,
                3 => app += 1,
                _ => hw += 1,
            }
        }
    }

    let accounted = hw + algo + app;
    if total_used_bytes >= accounted {
        hw += total_used_bytes - accounted;
    } else {
        let mut excess = accounted - total_used_bytes;
        let cut_hw = hw.min(excess);
        hw -= cut_hw;
        excess -= cut_hw;
        if excess > 0 {
            let cut_app = app.min(excess);
            app -= cut_app;
            excess -= cut_app;
        }
        if excess > 0 {
            algo = algo.saturating_sub(excess);
        }
    }

    Some(LayerBytes { hw, algo, app })
}

fn safe_build_path(out_dir: &Path, name: &str) -> Option<(PathBuf, u64, Option<SystemTime>)> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return None;
    }
    let root = out_dir.canonicalize().ok()?;
    let build = root.join("build").canonicalize().ok()?;
    let path = build.join(name).canonicalize().ok()?;
    if build.parent()? != root || path.parent()? != build {
        return None;
    }
    let meta = path.metadata().ok()?;
    if !meta.is_file() || !(1..=100 * 1024 * 1024).contains(&meta.len()) {
        return None;
    }
    Some((path, meta.len(), meta.modified().ok()))
}

type CacheKey = (PathBuf, u64, Option<SystemTime>, u64, u64, u64);

fn cached_layers(
    out_dir: &Path,
    core: &str,
    flash_base: u64,
    flash_bytes: u64,
    used_bytes: u64,
) -> Option<LayerBytes> {
    static CACHE: OnceLock<Mutex<HashMap<CacheKey, Option<LayerBytes>>>> = OnceLock::new();
    let (elf_path, elf_len, elf_mtime) = safe_build_path(out_dir, &format!("{core}.elf"))?;
    let key = (
        elf_path.clone(),
        elf_len,
        elf_mtime,
        flash_base,
        flash_bytes,
        used_bytes,
    );
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(hit) = guard.get(&key)
    {
        return *hit;
    }
    let elf_bytes = fs::read(&elf_path).ok()?;
    let map_text = safe_build_path(out_dir, &format!("{core}.map"))
        .and_then(|(p, _, _)| fs::read(p).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned());
    let computed = analyze_image_layers(
        &elf_bytes,
        map_text.as_deref(),
        flash_base,
        flash_bytes,
        used_bytes,
    );
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
            guard.clear();
        }
        guard.insert(key, computed);
    }
    computed
}

pub(crate) fn populate_manifest_layers(out_dir: &Path, manifest: &mut Value) {
    if manifest["status"] != "built" || manifest["firmwareReady"] != true {
        return;
    }
    if manifest["flashLayout"]["layers"].is_object() {
        return;
    }
    let layout = manifest["flashLayout"].clone();
    let Some(images) = manifest["images"].as_array_mut() else {
        return;
    };
    for image in images {
        if LayerBytes::from_value(&image["layerBreakdown"]).is_some() {
            continue;
        }
        let Some(core) = image["core"].as_str() else {
            continue;
        };
        let (Some(flash_base), Some(flash_bytes)) = (
            layout[core]["address"].as_u64(),
            layout[core]["maxBytes"].as_u64(),
        ) else {
            continue;
        };
        let flash_end = flash_base.saturating_add(flash_bytes);
        let used_bytes = image["flashRanges"]
            .as_array()
            .and_then(|ranges| {
                ranges
                    .iter()
                    .filter_map(|r| {
                        let a = r["address"].as_u64()?;
                        let b = a.checked_add(r["bytes"].as_u64()?)?;
                        (a >= flash_base && b <= flash_end).then_some(b - flash_base)
                    })
                    .max()
            })
            .or_else(|| image["bytes"].as_u64())
            .unwrap_or(0);
        if used_bytes == 0 {
            continue;
        }
        if let Some(layers) = cached_layers(out_dir, core, flash_base, flash_bytes, used_bytes) {
            image["layerBreakdown"] = json!({
                "hw": layers.hw,
                "algo": layers.algo,
                "app": layers.app,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_and_suffix_classification_matches_slave_layers() {
        assert_eq!(
            layer_from_path(r"D:\repo\projects\YITA\firmware\s2_hardware\board\uart.c"),
            Some(Layer::Hw)
        );
        assert_eq!(
            layer_from_path(r"D:\repo\projects\YITA\firmware\s1_boot\core\boot_handoff.c"),
            Some(Layer::Hw)
        );
        assert_eq!(
            layer_from_path(r"D:\repo\projects\YITA\firmware\s3_algorithms\control_loop\control.c"),
            Some(Layer::Algo)
        );
        assert_eq!(
            layer_from_path(r"D:\repo\projects\YITA\firmware\s4_application\sdo\sdo_catalog.c"),
            Some(Layer::App)
        );
        assert_eq!(
            strip_compiler_suffixes("sdo_catalog_init.constprop.0.str1.4"),
            "sdo_catalog_init"
        );
        assert_eq!(
            strip_compiler_suffixes("calibration_blend.lto_priv.0.lto_priv.0"),
            "calibration_blend"
        );
        assert_eq!(
            symbol_from_section_name(".rodata.sdo_config_value.part.0"),
            Some("sdo_config_value.part.0")
        );
    }

    #[test]
    fn gnu_ld_map_parser_skips_merged_zero_advance_sections() {
        let map = "\
Linker script and memory map

.text           0x8000e000      0x100
 .rodata.main.str1.4
                0x8000e000       0x21 C:\\temp\\cc.ltrans0.ltrans.o
 .rodata.main   0x8000e000       0x18 C:\\temp\\cc.ltrans0.ltrans.o
 .rodata.board_config
                0x8000e018       0x40 C:\\temp\\cc.ltrans3.ltrans.o
 .text.sdk_fn   0x8000e058       0x20 D:\\build\\obj-rv32\\sdk_1.o
";
        let spans = parse_gnu_ld_map(map);
        assert_eq!(spans.len(), 3, "{spans:?}");
        assert_eq!(spans[0].section_name, ".rodata.main");
        assert_eq!(spans[0].size, 0x18);
        assert_eq!(spans[1].section_name, ".rodata.board_config");
        assert_eq!(spans[1].size, 0x40);
        assert_eq!(spans[2].section_name, ".text.sdk_fn");
        assert_eq!(spans[2].size, 0x20);
    }

    #[test]
    fn armlink_map_parser_extracts_execution_region_objects() {
        let map = "\
Memory Map of the image

  Load Region LR_FLASH (Base: 0x08020000, Size: 0x00010000, Max: 0x00080000)

    Execution Region ER_FLASH (Base: 0x08020000, Size: 0x00001000, Max: 0x00020000)

    Exec Addr    Size         Type   Attr      Idx    E Section Name        Object
    0x08020000   0x000001e8   Data   RO            3    RESET               cm7_startup.o
    0x080201e8   0x00000400   Code   RO          120    .text.ctrl          cm7_module_src_algo_x.o

Image component sizes
";
        let spans = parse_armlink_map(map);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert_eq!(spans[0].vma, 0x0802_0000);
        assert_eq!(spans[0].size, 0x1e8);
        assert_eq!(spans[0].object_name, "cm7_startup.o");
        assert_eq!(spans[1].object_name, "cm7_module_src_algo_x.o");
    }

    #[test]
    fn real_yita_elf_if_present_splits_into_three_nonzero_layers() {
        let project_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../projects/YITA_100P_C");
        let manifest_path = project_dir.join("build/manifest.json");
        if !manifest_path.is_file() {
            return;
        }
        let mut manifest: Value =
            serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
        if let Some(images) = manifest["images"].as_array_mut() {
            for img in images {
                if let Some(obj) = img.as_object_mut() {
                    obj.remove("layerBreakdown");
                }
            }
        }
        populate_manifest_layers(&project_dir, &mut manifest);
        let breakdown = LayerBytes::from_value(&manifest["images"][0]["layerBreakdown"])
            .expect("expected layerBreakdown on YITA_100P_C");
        assert!(breakdown.hw > 20_000, "hw too small: {breakdown:?}");
        assert!(breakdown.algo > 40_000, "algo too small: {breakdown:?}");
        assert!(breakdown.app > 60_000, "app too small: {breakdown:?}");
        let used = crate::flash_usage(&manifest)
            .expect("flash usage")
            .regions
            .into_iter()
            .find(|r| r.id == "rv32")
            .expect("rv32 region")
            .used_bytes;
        assert_eq!(breakdown.total(), used, "{breakdown:?} vs {used}");
    }
}
