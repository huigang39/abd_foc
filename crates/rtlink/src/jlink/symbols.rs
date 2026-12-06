use gimli::{AttributeValue as Attr, Dwarf, EndianSlice, RunTimeEndian};
use object::{Object, ObjectSection};
use rtcore::{MemoryVariable, ScalarType};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

const MAX_VARIABLES: usize = 200_000;
type R<'a> = EndianSlice<'a, RunTimeEndian>;

pub struct Symbols {
    pub variables: Vec<Arc<MemoryVariable>>,
    pub omitted: usize,
}
#[derive(Default)]
struct Entry {
    tag: u16,
    name: String,
    ty: Option<usize>,
    size: u64,
    encoding: u8,
    offset: u64,
    count: Option<u64>,
    bitfield: bool,
    children: Vec<usize>,
}

pub fn load(path: &Path) -> Result<Symbols, String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 256 * 1024 * 1024 {
        return Err("符号文件超过 256 MB。".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("无法读取符号文件：{e}"))?;
    let file =
        object::File::parse(bytes.as_slice()).map_err(|e| format!("ELF／AXF 格式无效：{e}"))?;
    if file.format() != object::BinaryFormat::Elf
        || !matches!(
            file.architecture(),
            object::Architecture::Arm | object::Architecture::Riscv32
        )
        || file.kind() != object::ObjectKind::Executable
    {
        return Err("请选择已链接的 32 位 ARM 或 RISC-V ELF／AXF 固件文件。".into());
    }
    let little = file.is_little_endian();
    let endian = if little {
        RunTimeEndian::Little
    } else {
        RunTimeEndian::Big
    };
    let sections = gimli::DwarfSections::load(|id| -> Result<_, String> {
        file.section_by_name(id.name())
            .map(|s| s.uncompressed_data().map_err(|e| e.to_string()))
            .unwrap_or(Ok(std::borrow::Cow::Borrowed(&[])))
    })?;
    let dwarf = sections.borrow(|s| EndianSlice::new(s, endian));
    let mut entries = HashMap::<usize, Entry>::new();
    let mut roots = Vec::new();
    let mut omitted = 0;
    let mut units = dwarf.units();
    while let Some(header) = units.next().map_err(debug_error)? {
        let unit = dwarf.unit(header).map_err(debug_error)?;
        let mut cursor = unit.entries();
        let mut parents = Vec::new();
        while let Some(die) = cursor.next_dfs().map_err(debug_error)? {
            parents.truncate(die.depth().max(0) as usize);
            let key = die
                .offset()
                .to_debug_info_offset(&unit.header)
                .ok_or("不支持分离的类型单元。")?
                .0;
            let mut node = Entry {
                tag: die.tag().0,
                ..Default::default()
            };
            let mut address = None;
            for attr in die.attrs() {
                match attr.name() {
                    gimli::DW_AT_name => {
                        node.name = dwarf
                            .attr_string(&unit, attr.value())
                            .map_err(debug_error)?
                            .to_string_lossy()
                            .into_owned()
                    }
                    gimli::DW_AT_type => {
                        node.ty = match attr.value() {
                            Attr::UnitRef(offset) => {
                                offset.to_debug_info_offset(&unit.header).map(|o| o.0)
                            }
                            Attr::DebugInfoRef(offset) => Some(offset.0),
                            _ => None,
                        }
                    }
                    gimli::DW_AT_byte_size => node.size = attr.udata_value().unwrap_or(0),
                    gimli::DW_AT_encoding => {
                        if let Attr::Encoding(v) = attr.value() {
                            node.encoding = v.0;
                        }
                    }
                    gimli::DW_AT_data_member_location => {
                        node.offset = attr
                            .udata_value()
                            .or_else(|| member_offset(attr.value(), unit.encoding()))
                            .unwrap_or(u64::MAX)
                    }
                    gimli::DW_AT_bit_size
                    | gimli::DW_AT_data_bit_offset
                    | gimli::DW_AT_bit_offset => node.bitfield = true,
                    gimli::DW_AT_count => node.count = attr.udata_value(),
                    gimli::DW_AT_upper_bound => {
                        if node.count.is_none() {
                            node.count = attr.udata_value().and_then(|n| n.checked_add(1));
                        }
                    }
                    gimli::DW_AT_location => address = static_address(&dwarf, &unit, attr.value()),
                    _ => {}
                }
            }
            if node.tag == gimli::DW_TAG_variable.0 && !node.name.is_empty() {
                if let (Some(address), Some(ty)) = (address, node.ty) {
                    roots.push((node.name.clone(), address, ty));
                } else {
                    omitted += 1;
                }
            }
            if let Some(parent) = parents.last().and_then(|k| entries.get_mut(k)) {
                parent.children.push(key);
            }
            parents.push(key);
            entries.insert(key, node);
            if entries.len() > 2_000_000 {
                return Err("符号文件的调试信息过大。".into());
            }
        }
    }
    if entries.is_empty() {
        return Err("文件没有 DWARF 调试信息。请开启调试信息（-g）后重新编译。".into());
    }
    let fingerprint = Sha256::digest(&bytes);
    let image = image_identity(path, &format!("{fingerprint:x}"));
    let mut parser = Flatten {
        entries: &entries,
        fingerprint: &fingerprint,
        little,
        variables: Vec::new(),
        seen: HashSet::new(),
        omitted,
        image,
    };
    for (name, address, ty) in roots {
        let before = parser.variables.len();
        parser.expand(&name, address, ty, 0);
        if before == parser.variables.len() {
            parser.omitted += 1;
        }
    }
    parser
        .variables
        .sort_by(|a, b| a.name.cmp(&b.name).then(a.address.cmp(&b.address)));
    Ok(Symbols {
        variables: parser.variables,
        omitted: parser.omitted,
    })
}
fn debug_error(e: gimli::Error) -> String {
    format!("调试信息解析失败：{e}")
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
fn member_offset(value: Attr<R<'_>>, encoding: gimli::Encoding) -> Option<u64> {
    let Attr::Exprloc(expr) = value else {
        return None;
    };
    let mut ops = expr.operations(encoding);
    let gimli::Operation::PlusConstant { value } = ops.next().ok()?? else {
        return None;
    };
    ops.next().ok()?.is_none().then_some(value)
}
struct Flatten<'a> {
    entries: &'a HashMap<usize, Entry>,
    fingerprint: &'a [u8],
    little: bool,
    variables: Vec<Arc<MemoryVariable>>,
    seen: HashSet<(String, u64)>,
    omitted: usize,
    image: Option<rtcore::memory::MemoryImage>,
}
impl Flatten<'_> {
    fn size(&self, ty: usize, depth: usize) -> Option<u64> {
        if depth > 24 {
            return None;
        }
        let e = self.entries.get(&ty)?;
        if e.size > 0 {
            Some(e.size)
        } else {
            self.size(e.ty?, depth + 1)
        }
    }
    fn expand(&mut self, name: &str, address: u64, ty: usize, depth: usize) {
        if depth > 24 || self.variables.len() >= MAX_VARIABLES {
            self.omitted += 1;
            return;
        }
        let Some(e) = self.entries.get(&ty) else {
            return;
        };
        match gimli::DwTag(e.tag) {
            gimli::DW_TAG_typedef
            | gimli::DW_TAG_const_type
            | gimli::DW_TAG_volatile_type
            | gimli::DW_TAG_restrict_type
            | gimli::DW_TAG_atomic_type => {
                if let Some(ty) = e.ty {
                    self.expand(name, address, ty, depth + 1);
                }
            }
            gimli::DW_TAG_structure_type | gimli::DW_TAG_union_type | gimli::DW_TAG_class_type => {
                for child in &e.children {
                    let Some(m) = self.entries.get(child) else {
                        continue;
                    };
                    if m.tag != gimli::DW_TAG_member.0 || m.bitfield {
                        continue;
                    }
                    if let (Some(ty), Some(at)) = (m.ty, address.checked_add(m.offset)) {
                        let name = if m.name.is_empty() {
                            name.to_owned()
                        } else {
                            format!("{name}.{}", m.name)
                        };
                        self.expand(&name, at, ty, depth + 1);
                    }
                }
            }
            gimli::DW_TAG_array_type => {
                let Some(ty) = e.ty else {
                    return;
                };
                let Some(size) = self.size(ty, 0) else {
                    return;
                };
                let dimensions: Vec<_> = e
                    .children
                    .iter()
                    .filter_map(|key| self.entries.get(key))
                    .filter(|e| e.tag == gimli::DW_TAG_subrange_type.0)
                    .filter_map(|e| e.count)
                    .collect();
                let Some(count) = dimensions.iter().try_fold(1_u64, |n, c| n.checked_mul(*c))
                else {
                    return;
                };
                if dimensions.is_empty() || count > 4096 {
                    self.omitted += 1;
                    return;
                }
                for index in 0..count {
                    let mut remainder = index;
                    let mut indices = Vec::new();
                    for dim in dimensions.iter().rev() {
                        if *dim == 0 {
                            return;
                        }
                        indices.push(remainder % dim);
                        remainder /= dim;
                    }
                    let suffix: String = indices.iter().rev().map(|i| format!("[{i}]")).collect();
                    if let Some(at) = index
                        .checked_mul(size)
                        .and_then(|offset| address.checked_add(offset))
                    {
                        self.expand(&format!("{name}{suffix}"), at, ty, depth + 1);
                    }
                }
            }
            gimli::DW_TAG_base_type
            | gimli::DW_TAG_enumeration_type
            | gimli::DW_TAG_pointer_type => {
                if e.tag == gimli::DW_TAG_enumeration_type.0
                    && let Some(ty) = e.ty
                {
                    self.expand(name, address, ty, depth + 1);
                    return;
                }
                let encoding = if e.tag == gimli::DW_TAG_pointer_type.0 {
                    gimli::DW_ATE_unsigned.0
                } else {
                    e.encoding
                };
                let scalar = match (encoding, e.size) {
                    (x, 1) if x == gimli::DW_ATE_boolean.0 => ScalarType::Bool,
                    (x, 1) if x == gimli::DW_ATE_signed.0 || x == gimli::DW_ATE_signed_char.0 => {
                        ScalarType::I8
                    }
                    (x, 1)
                        if x == gimli::DW_ATE_unsigned.0 || x == gimli::DW_ATE_unsigned_char.0 =>
                    {
                        ScalarType::U8
                    }
                    (x, 2) if x == gimli::DW_ATE_signed.0 => ScalarType::I16,
                    (x, 2) if x == gimli::DW_ATE_unsigned.0 => ScalarType::U16,
                    (x, 4) if x == gimli::DW_ATE_signed.0 => ScalarType::I32,
                    (x, 4) if x == gimli::DW_ATE_unsigned.0 => ScalarType::U32,
                    (x, 8) if x == gimli::DW_ATE_signed.0 => ScalarType::I64,
                    (x, 8) if x == gimli::DW_ATE_unsigned.0 => ScalarType::U64,
                    (x, 4) if x == gimli::DW_ATE_float.0 => ScalarType::F32,
                    (x, 8) if x == gimli::DW_ATE_float.0 => ScalarType::F64,
                    _ => return,
                };
                let Ok(address32) = u32::try_from(address) else {
                    return;
                };
                if address32 == 0
                    || address32.checked_add(scalar.size() as u32).is_none()
                    || !self.seen.insert((name.to_owned(), address))
                {
                    return;
                }
                let mut hash = Sha256::new();
                hash.update(self.fingerprint);
                hash.update(name);
                hash.update(address.to_le_bytes());
                let id = u64::from_le_bytes(hash.finalize()[..8].try_into().unwrap());
                self.variables.push(Arc::new(MemoryVariable {
                    id,
                    name: name.to_owned(),
                    address: address32,
                    scalar,
                    little_endian: self.little,
                    image: self.image.clone(),
                }));
            }
            _ => {}
        }
    }
}

fn image_identity(path: &Path, digest: &str) -> Option<rtcore::memory::MemoryImage> {
    let parent = path.parent()?;
    for candidate in [
        parent.join("manifest.json"),
        parent.join("reports/manifest.json"),
    ] {
        let Some(manifest) = std::fs::read(candidate)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        else {
            continue;
        };
        let Some(artifact) = manifest["artifacts"].as_array().and_then(|artifacts| {
            artifacts
                .iter()
                .find(|artifact| artifact["kind"] == "elf" && artifact["sha256"] == digest)
        }) else {
            continue;
        };
        let core = match artifact["core"].as_str()? {
            "cm7" => 0,
            "cm4" => 1,
            _ => continue,
        };
        let hex = manifest["identity"]["buildId"].as_str()?;
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let mut build = [0; 32];
        for (i, byte) in build.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
        }
        return Some(rtcore::memory::MemoryImage { build, core });
    }
    None
}
