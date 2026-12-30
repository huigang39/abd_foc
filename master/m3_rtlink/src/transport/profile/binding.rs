use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedBinding {
    Memory {
        address: u32,
        scalar: ScalarType,
        little_endian: bool,
    },
    BusObject {
        index: u16,
        subindex: u8,
        scalar: ScalarType,
    },
}

impl ObjectEntry {
    pub fn key(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.name)
    }

    pub fn display_name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }

    pub fn effective_address(&self) -> Option<&str> {
        self.binding
            .as_ref()
            .and_then(|b| b.address.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.address.as_deref().filter(|s| !s.trim().is_empty()))
    }

    pub fn effective_symbol(&self) -> Option<&str> {
        self.binding
            .as_ref()
            .and_then(|b| b.symbol.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.symbol.as_deref().filter(|s| !s.trim().is_empty()))
    }

    pub fn effective_mailbox_offset(&self) -> Option<u32> {
        self.binding.as_ref().and_then(|b| b.mailbox_offset)
    }

    pub fn effective_index(&self) -> Option<&str> {
        self.binding
            .as_ref()
            .and_then(|b| b.index.as_deref())
            .filter(|s| !s.trim().is_empty())
            .or_else(|| self.index.as_deref().filter(|s| !s.trim().is_empty()))
    }

    pub fn binding_summary(&self) -> String {
        if let Some(idx) = self.effective_index()
            && let Some(sym) = self.effective_symbol()
        {
            format!("{idx} · {sym}")
        } else if let Some(idx) = self.effective_index() {
            idx.to_owned()
        } else if let Some(sym) = self.effective_symbol() {
            sym.to_owned()
        } else if let Some(addr) = self.effective_address() {
            addr.to_owned()
        } else {
            "-".to_owned()
        }
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim();
        self.key().eq_ignore_ascii_case(q)
            || self.name.eq_ignore_ascii_case(q)
            || self
                .label
                .as_deref()
                .is_some_and(|l| l.eq_ignore_ascii_case(q))
            || self
                .effective_symbol()
                .is_some_and(|s| s.eq_ignore_ascii_case(q))
            || self
                .effective_index()
                .is_some_and(|idx| idx.eq_ignore_ascii_case(q))
    }

    pub fn scalar_type(&self) -> Result<ScalarType, String> {
        ScalarType::from_name(&self.data_type)
            .ok_or_else(|| format!("对象\"{}\"的类型\"{}\"不支持", self.key(), self.data_type))
    }

    fn raw_bit_pattern(&self, raw_val: f64) -> u64 {
        let r = raw_val.round();
        match self.scalar_type() {
            Ok(ScalarType::U8) => (r.clamp(0.0, f64::from(u8::MAX)) as u64) & 0xFF,
            Ok(ScalarType::I8) => {
                ((r.clamp(f64::from(i8::MIN), f64::from(i8::MAX)) as i8) as u8) as u64
            }
            Ok(ScalarType::U16) => (r.clamp(0.0, f64::from(u16::MAX)) as u64) & 0xFFFF,
            Ok(ScalarType::I16) => {
                ((r.clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16) as u16) as u64
            }
            Ok(ScalarType::U32) => (r.clamp(0.0, f64::from(u32::MAX)) as u64) & 0xFFFF_FFFF,
            Ok(ScalarType::I32) => {
                ((r.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32) as u32) as u64
            }
            Ok(ScalarType::U64) => {
                if r < 0.0 {
                    (r as i64) as u64
                } else {
                    r as u64
                }
            }
            Ok(ScalarType::I64) => (r as i64) as u64,
            _ => {
                if r < 0.0 {
                    (r as i64) as u64
                } else {
                    r as u64
                }
            }
        }
    }

    pub fn raw_to_physical(&self, raw_val: f64) -> f64 {
        let extracted = if self
            .binding
            .as_ref()
            .is_some_and(|b| b.bit_shift.is_some() || b.bit_mask.is_some())
            && raw_val.is_finite()
        {
            let b = self.binding.as_ref().unwrap();
            let mut u = self.raw_bit_pattern(raw_val);
            if let Some(sh) = b.bit_shift {
                u >>= sh.min(63);
            }
            if let Some(mask) = b.bit_mask {
                u &= mask;
            }
            u as f64
        } else {
            raw_val
        };
        let sc = if self.scale == 0.0 { 1.0 } else { self.scale };
        extracted * sc + self.offset
    }

    pub fn decode_from_slice(&self, slice: &[u8]) -> Option<f64> {
        let scalar = self.scalar_type().ok()?;
        let sz = scalar.size();
        if slice.len() < sz {
            return None;
        }
        let raw = scalar.decode(&slice[..sz], self.little_endian)?;
        let phys = self.raw_to_physical(raw);
        phys.is_finite().then_some(phys)
    }

    pub fn physical_to_raw(&self, physical: f64) -> f64 {
        let sc = if self.scale == 0.0 { 1.0 } else { self.scale };
        (physical - self.offset) / sc
    }

    pub fn clean_physical_float(&self, physical: f64) -> f64 {
        if !physical.is_finite() || physical == 0.0 {
            return 0.0;
        }
        let unscaled = (self.scale - 1.0).abs() < 1e-9 && self.offset.abs() < 1e-9;
        match self.scalar_type() {
            Ok(ScalarType::F32) if unscaled => (physical as f32)
                .to_string()
                .parse::<f64>()
                .unwrap_or(physical),
            Ok(ScalarType::F32) => format!("{physical:.6e}").parse::<f64>().unwrap_or(physical),
            Ok(ScalarType::F64) if unscaled => physical,
            _ => format!("{physical:.11e}")
                .parse::<f64>()
                .unwrap_or(physical),
        }
    }

    pub fn format_value(&self, physical: f64) -> Value {
        if !physical.is_finite() {
            return Value::Null;
        }
        if self.data_type.eq_ignore_ascii_case("bool") {
            return json!(physical != 0.0);
        }
        if self.format.as_deref() == Some("hex") {
            let width = self.scalar_type().map(|s| s.size() * 2).unwrap_or(8);
            let u = self.raw_bit_pattern(physical);
            return json!(format!("0x{u:0width$X}"));
        }
        if (self.scale - 1.0).abs() < 1e-9 && self.offset.abs() < 1e-9 {
            match self.scalar_type() {
                Ok(ScalarType::U8 | ScalarType::U16 | ScalarType::U32 | ScalarType::U64) => {
                    let r = physical.round();
                    return if r >= 0.0 {
                        json!(r as u64)
                    } else {
                        json!(r as i64)
                    };
                }
                Ok(ScalarType::I8 | ScalarType::I16 | ScalarType::I32 | ScalarType::I64) => {
                    return json!(physical.round() as i64);
                }
                _ => {}
            }
        }
        json!(self.clean_physical_float(physical))
    }

    pub fn enum_text(&self, physical: f64) -> Option<String> {
        if self.enum_labels.is_empty() || !physical.is_finite() {
            return None;
        }
        let key_int = format!("{}", physical.round() as i64);
        self.enum_labels.get(&key_int).cloned()
    }

    pub fn parse_input_value(&self, raw_input: &str) -> Result<f64, String> {
        let trimmed = raw_input.trim();
        if !self.enum_labels.is_empty() {
            for (k, label) in &self.enum_labels {
                if (k.eq_ignore_ascii_case(trimmed) || label.eq_ignore_ascii_case(trimmed))
                    && let Ok(v) = k.parse::<f64>()
                {
                    return self.validate_bounds(v);
                }
            }
        }
        let val = match trimmed.to_ascii_lowercase().as_str() {
            "true" | "on" | "yes" => 1.0,
            "false" | "off" | "no" => 0.0,
            _ => {
                let cleaned = rt_shared::strip_number_separators(trimmed);
                if let Some(hex) = cleaned
                    .strip_prefix("0x")
                    .or_else(|| cleaned.strip_prefix("0X"))
                {
                    u64::from_str_radix(hex, 16)
                        .map(|v| v as f64)
                        .map_err(|_| format!("对象\"{}\"的输入值\"{raw_input}\"无效", self.key()))?
                } else {
                    cleaned
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| {
                            format!("对象\"{}\"的输入值\"{raw_input}\"不是有效数值", self.key())
                        })?
                }
            }
        };
        self.validate_bounds(val)
    }

    pub(super) fn validate_bounds(&self, val: f64) -> Result<f64, String> {
        if let Some(min) = self.min {
            let eps = (min.abs() * 1e-12).max(1e-15);
            if self.exclusive_min {
                if val <= min {
                    return Err(format!(
                        "对象\"{}\"输入值 {val} 必须大于下限 {min}",
                        self.key()
                    ));
                }
            } else if val < min - eps {
                return Err(format!("对象\"{}\"输入值 {val} 小于下限 {min}", self.key()));
            }
        }
        if let Some(max) = self.max {
            let eps = (max.abs() * 1e-12).max(1e-15);
            if val > max + eps {
                return Err(format!("对象\"{}\"输入值 {val} 大于上限 {max}", self.key()));
            }
        }
        Ok(val)
    }

    fn resolve_memory_with_mailbox(
        &self,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
        mailbox_base: Option<u32>,
    ) -> Result<Option<ResolvedBinding>, String> {
        let explicit_scalar = ScalarType::from_name(&self.data_type);
        if let Some(addr_raw) = self.effective_address() {
            let address = parse_hex_or_u32(addr_raw, "内存地址")?;
            let scalar = self.scalar_type()?;
            return Ok(Some(ResolvedBinding::Memory {
                address,
                scalar,
                little_endian: self.little_endian,
            }));
        }
        if let Some(sym) = self.effective_symbol() {
            if let Some(vars) = loaded_symbols {
                if let Some(found) = vars
                    .iter()
                    .find(|v| v.name == sym)
                    .or_else(|| vars.iter().find(|v| v.name.ends_with(&format!(".{sym}"))))
                {
                    return Ok(Some(ResolvedBinding::Memory {
                        address: found.address,
                        scalar: explicit_scalar.unwrap_or(found.scalar),
                        little_endian: found.little_endian,
                    }));
                } else if self.effective_mailbox_offset().is_none() || mailbox_base.is_none() {
                    return Err(format!("在 ELF 中未找到符号\"{sym}\""));
                }
            } else if self.effective_mailbox_offset().is_none() || mailbox_base.is_none() {
                return Err(format!(
                    "对象\"{}\"绑定了符号\"{sym}\", 请通过 --elf 或 profile.connection.elf 提供 ELF 文件",
                    self.key()
                ));
            }
        }
        if let (Some(base), Some(off)) = (mailbox_base, self.effective_mailbox_offset()) {
            let scalar = self.scalar_type()?;
            return Ok(Some(ResolvedBinding::Memory {
                address: base.wrapping_add(off),
                scalar,
                little_endian: self.little_endian,
            }));
        }
        Ok(None)
    }

    fn resolve_bus(&self) -> Result<Option<ResolvedBinding>, String> {
        if let Some(idx_raw) = self.effective_index() {
            let (index, subindex) = parse_object_index(idx_raw)?;
            let scalar = self.scalar_type()?;
            return Ok(Some(ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            }));
        }
        Ok(None)
    }

    pub fn resolve(
        &self,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
    ) -> Result<ResolvedBinding, String> {
        self.resolve_for_transport(None, loaded_symbols)
    }

    pub fn resolve_for_transport(
        &self,
        transport: Option<TransportKind>,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
    ) -> Result<ResolvedBinding, String> {
        self.resolve_for_transport_with_mailbox(transport, loaded_symbols, None)
    }

    pub fn resolve_for_transport_with_mailbox(
        &self,
        transport: Option<TransportKind>,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
        mailbox_base: Option<u32>,
    ) -> Result<ResolvedBinding, String> {
        match transport {
            Some(TransportKind::Ethernet) => {
                if let Some(bus) = self.resolve_bus()? {
                    return Ok(bus);
                }
                Err(format!(
                    "对象\"{}\"未定义总线对象索引 (index: \"0xINDEX:0xSUB\")",
                    self.key()
                ))
            }
            Some(TransportKind::Debugger) => {
                if let Some(mem) = self.resolve_memory_with_mailbox(loaded_symbols, mailbox_base)? {
                    return Ok(mem);
                }
                Err(format!(
                    "对象\"{}\"未定义调试器内存地址, ELF 符号或邮箱偏移 (address / symbol / mailboxOffset)",
                    self.key()
                ))
            }
            _ => {
                if let Some(mem) = self.resolve_memory_with_mailbox(loaded_symbols, mailbox_base)? {
                    return Ok(mem);
                }
                if let Some(bus) = self.resolve_bus()? {
                    return Ok(bus);
                }
                Err(format!(
                    "对象\"{}\"缺少 address, symbol, mailboxOffset 或 index 绑定定义",
                    self.key()
                ))
            }
        }
    }

    fn adhoc_entry(name: String, group: &str, data_type: &str) -> Self {
        Self {
            id: Some(name.clone()),
            name,
            label: None,
            layer: None,
            group: Some(group.to_owned()),
            section: None,
            address: None,
            symbol: None,
            index: None,
            binding: None,
            data_type: data_type.to_owned(),
            little_endian: default_little_endian(),
            scale: default_scale(),
            offset: 0.0,
            min: None,
            exclusive_min: false,
            max: None,
            unit: None,
            writable: default_writable(),
            default_value: None,
            format: None,
            enum_labels: BTreeMap::new(),
            hz: None,
            mode: None,
            signal: None,
            hidden: false,
        }
    }

    pub fn from_symbol(var: &MemoryVariable, group: &str, writable: bool) -> Self {
        Self {
            address: Some(format!("0x{:08X}", var.address)),
            symbol: Some(var.name.clone()),
            little_endian: var.little_endian,
            writable,
            ..Self::adhoc_entry(var.name.clone(), group, var.scalar.label())
        }
    }

    fn adhoc_index(alias: Option<String>, index: String, data_type: &str) -> Result<Self, String> {
        parse_object_index(&index)?;
        ScalarType::from_name(data_type)
            .ok_or_else(|| format!("不支持的对象类型\"{data_type}\""))?;
        let name = alias.unwrap_or_else(|| index.clone());
        Ok(Self {
            index: Some(index),
            ..Self::adhoc_entry(name, "CoE", data_type)
        })
    }

    pub fn parse_adhoc(
        raw: &str,
        transport: Option<TransportKind>,
        loaded_symbols: Option<&[Arc<MemoryVariable>]>,
    ) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("SDO/PDO 对象标识不能为空".into());
        }
        let (alias_opt, rhs) = match trimmed.split_once('=') {
            Some((a, b)) if !a.trim().is_empty() && !b.trim().is_empty() => {
                (Some(a.trim().to_owned()), b.trim())
            }
            _ => (None, trimmed),
        };
        let clean = rhs
            .strip_prefix("sdo:")
            .or_else(|| rhs.strip_prefix("mem:"))
            .unwrap_or(rhs)
            .trim();
        let parts: Vec<&str> = clean.split(':').map(str::trim).collect();

        if clean.starts_with("0x") || clean.starts_with("0X") {
            if parts.len() == 1 {
                if transport == Some(TransportKind::Ethernet) {
                    return Self::adhoc_index(alias_opt, format!("{clean}:0x00"), "u32");
                }
                parse_hex_or_u32(clean, "内存地址")?;
                let name = alias_opt.unwrap_or_else(|| clean.to_owned());
                return Ok(Self {
                    address: Some(clean.to_owned()),
                    ..Self::adhoc_entry(name, "RAM", "f32")
                });
            }
            if ScalarType::from_name(parts[1]).is_some() {
                let name = alias_opt.unwrap_or_else(|| parts[0].to_owned());
                let little_endian = !parts
                    .get(2)
                    .is_some_and(|e| e.eq_ignore_ascii_case("be") || e.eq_ignore_ascii_case("big"));
                return Ok(Self {
                    address: Some(parts[0].to_owned()),
                    little_endian,
                    ..Self::adhoc_entry(name, "RAM", parts[1])
                });
            }
            if parse_hex_or_u32(parts[1], "SubIndex").is_ok() {
                let index = format!("{}:{}", parts[0], parts[1]);
                let data_type = parts
                    .get(2)
                    .copied()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("u32");
                return Self::adhoc_index(alias_opt, index, data_type);
            }
        }

        let (sym_name, explicit_ty) =
            if parts.len() == 2 && ScalarType::from_name(parts[1]).is_some() {
                (parts[0], Some(parts[1]))
            } else {
                (clean, None)
            };
        if let Some(vars) = loaded_symbols
            && let Some(found) = vars.iter().find(|v| v.name == sym_name).or_else(|| {
                let suffix = format!(".{sym_name}");
                vars.iter().find(|v| v.name.ends_with(&suffix))
            })
        {
            let mut entry = Self::from_symbol(found, "ELF", true);
            if let Some(alias) = alias_opt {
                entry.id = Some(alias.clone());
                entry.name = alias;
            }
            if let Some(ty) = explicit_ty {
                entry.data_type = ty.to_owned();
            }
            return Ok(entry);
        }

        let name = alias_opt.unwrap_or_else(|| sym_name.to_owned());
        Ok(Self {
            symbol: Some(sym_name.to_owned()),
            ..Self::adhoc_entry(name, "ELF", explicit_ty.unwrap_or("f32"))
        })
    }
}
