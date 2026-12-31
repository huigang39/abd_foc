use crate::transport::ethercat::process::{DataType, Entry, Layout, number, parse_hex};
use roxmltree::{Document, Node};
use std::{collections::HashMap, io::Read, path::Path};

const MAX_ESI_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeviceIdentity {
    pub vendor: u32,
    pub product: u32,
    pub revision: Option<u32>,
}
impl DeviceIdentity {
    pub fn matches(&self, vendor: u32, product: u32, revision: u32) -> bool {
        self.vendor == vendor
            && self.product == product
            && self.revision.is_none_or(|r| r == revision)
    }
}
#[derive(Clone, Debug)]
pub struct Object {
    pub index: u16,
    pub subindex: u8,
    pub name: String,
    pub data_type: DataType,
    pub bits: usize,
    pub writable: bool,
}
#[derive(Clone, Debug)]
pub struct Pdo {
    pub index: u16,
    pub name: String,
    pub default: bool,
    pub entries: Vec<Entry>,
}
#[derive(Clone, Debug)]
pub struct InitCommand {
    pub transition: String,
    pub index: u16,
    pub subindex: u8,
    pub data: Vec<u8>,
}
#[derive(Clone, Debug)]
pub struct DeviceDescription {
    pub identity: DeviceIdentity,
    pub name: String,
    pub coe: bool,
    pub foe: bool,
    pub dc: bool,
    pub rx: Vec<Pdo>,
    pub tx: Vec<Pdo>,
    pub objects: Vec<Object>,
    pub init_commands: Vec<InitCommand>,
    pub startup_error: Option<String>,
}
impl DeviceDescription {
    pub fn layout(&self, output: bool) -> Result<Layout, String> {
        let mut layout = Layout::default();
        for pdo in (if output { &self.rx } else { &self.tx })
            .iter()
            .filter(|p| p.default)
        {
            for entry in &pdo.entries {
                layout.append(entry.clone())?;
            }
        }
        Ok(layout)
    }
    pub fn entry(&self, output: bool, index: u16, subindex: u8, bits: usize) -> Option<&Entry> {
        (if output { &self.rx } else { &self.tx })
            .iter()
            .flat_map(|p| &p.entries)
            .find(|e| e.index == index && e.subindex == subindex && e.bit_length == bits)
    }
}
#[derive(Clone, Debug, Default)]
pub struct Esi {
    pub devices: Vec<DeviceDescription>,
}
fn child<'a, 'b>(node: Node<'a, 'b>, tag: &str) -> Option<Node<'a, 'b>> {
    node.children().find(|n| n.has_tag_name(tag))
}
fn text<'a, 'b>(node: Node<'a, 'b>, tag: &str) -> &'a str {
    child(node, tag).and_then(|n| n.text()).unwrap_or("").trim()
}
fn value(node: Node<'_, '_>, tag: &str) -> Result<u64, String> {
    number(text(node, tag)).ok_or_else(|| format!("ESI 的 {tag} 数值无效"))
}
fn name(node: Node<'_, '_>) -> String {
    text(node, "Name").to_owned()
}
fn pdos(device: Node<'_, '_>, tag: &str) -> Result<Vec<Pdo>, String> {
    device
        .children()
        .filter(|n| n.has_tag_name(tag))
        .map(|p| {
            let mut entries = Vec::new();
            for e in p.children().filter(|n| n.has_tag_name("Entry")) {
                let index = u16::try_from(value(e, "Index")?).map_err(|_| "PDO 索引超出范围")?;
                let bits = usize::try_from(value(e, "BitLen")?).map_err(|_| "PDO 位宽超出范围")?;
                if bits == 0 || bits > 65535 {
                    return Err("PDO 位宽必须为 1~65535".into());
                }
                let subindex = if index == 0 {
                    0
                } else {
                    u8::try_from(value(e, "SubIndex")?).map_err(|_| "PDO 子索引超出范围")?
                };
                entries.push(Entry {
                    index,
                    subindex,
                    name: if name(e).is_empty() {
                        format!("{index:04X}:{subindex:02X}")
                    } else {
                        name(e)
                    },
                    bit_offset: 0,
                    bit_length: bits,
                    data_type: DataType::from_esi(text(e, "DataType")),
                });
            }
            Ok(Pdo {
                index: u16::try_from(value(p, "Index")?).map_err(|_| "PDO 索引超出范围")?,
                name: name(p),
                default: p.attribute("Sm").and_then(number).is_some()
                    || p.attribute("Mandatory") == Some("1"),
                entries,
            })
        })
        .collect()
}
impl Esi {
    pub fn read(path: &Path) -> Result<Self, String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|e| format!("无法读取 ESI\n\n详情:\n{}: {e}", path.display()))?
            .take(MAX_ESI_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("无法读取 ESI\n\n详情:\n{e}"))?;
        Self::from_bytes(&bytes)
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_ESI_BYTES {
            return Err("ESI 文件超过 8 MiB".into());
        }
        let utf16 = if bytes.starts_with(&[0xff, 0xfe]) {
            Some(true)
        } else if bytes.starts_with(&[0xfe, 0xff]) {
            Some(false)
        } else {
            None
        };
        if let Some(little) = utf16 {
            if !bytes.len().is_multiple_of(2) {
                return Err("ESI 的 UTF-16 编码不完整".into());
            }
            let words: Vec<_> = bytes[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| {
                    if little {
                        u16::from_le_bytes([b[0], b[1]])
                    } else {
                        u16::from_be_bytes([b[0], b[1]])
                    }
                })
                .collect();
            let xml = String::from_utf16(&words).map_err(|_| "ESI 的 UTF-16 编码无效")?;
            Self::parse(&xml)
        } else {
            Self::parse(
                std::str::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
                    .map_err(|_| "请将 ESI 保存为 UTF-8 或带 BOM 的 UTF-16")?,
            )
        }
    }
    pub fn parse(xml: &str) -> Result<Self, String> {
        if xml.len() > MAX_ESI_BYTES {
            return Err("ESI 文件超过 8 MiB".into());
        }
        let doc = Document::parse(xml)
            .map_err(|e| format!("ESI XML 无法解析 (第 {} 行)", e.pos().row))?;
        let root = doc.root_element();
        if !root.has_tag_name("EtherCATInfo") {
            return Err("请选择 EtherCAT ESI XML 文件".into());
        }
        let vendor = child(root, "Vendor").ok_or("ESI 缺少厂商信息")?;
        let vendor = u32::try_from(value(vendor, "Id")?).map_err(|_| "ESI 厂商编号无效")?;
        let mut devices = Vec::new();
        for device in root.descendants().filter(|n| n.has_tag_name("Device")) {
            let ty = child(device, "Type").ok_or("ESI 缺少设备型号")?;
            let product = ty
                .attribute("ProductCode")
                .and_then(number)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or("ESI 产品编号无效")?;
            let revision = ty
                .attribute("RevisionNo")
                .map(|v| {
                    number(v)
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or("ESI 版本编号无效")
                })
                .transpose()?;
            let mailbox = child(device, "Mailbox");
            let coe = mailbox.is_some_and(|m| child(m, "CoE").is_some());
            let foe = mailbox.is_some_and(|m| child(m, "FoE").is_some());
            let mut init_commands = Vec::new();
            let mut startup_error = None;
            if let Some(coe) = mailbox.and_then(|m| child(m, "CoE")) {
                for cmd in coe.descendants().filter(|n| n.has_tag_name("InitCmd")) {
                    if child(cmd, "Data").is_none()
                        || cmd
                            .descendants()
                            .any(|n| n.has_tag_name("Validate") || n.has_tag_name("DataMask"))
                    {
                        startup_error = Some("此 ESI 包含校验型启动命令, 需要设备专用适配".into());
                        continue;
                    }
                    if [
                        cmd.attribute("CompleteAccess").unwrap_or(""),
                        text(cmd, "CompleteAccess"),
                        cmd.attribute("AdaptAutomatically").unwrap_or(""),
                        text(cmd, "AdaptAutomatically"),
                    ]
                    .iter()
                    .any(|v| matches!(*v, "1" | "true"))
                    {
                        startup_error =
                            Some("此 ESI 的启动命令需要 Complete Access 或自动参数适配".into());
                        continue;
                    }
                    let transitions: Vec<_> = cmd
                        .children()
                        .filter(|n| n.has_tag_name("Transition"))
                        .filter_map(|n| n.text())
                        .collect();
                    if transitions.is_empty()
                        || transitions
                            .iter()
                            .any(|t| !matches!(t.trim(), "IP" | "PS" | "SO"))
                    {
                        startup_error = Some("此 ESI 的状态切换命令需要设备专用适配".into());
                        continue;
                    }
                    for transition in transitions {
                        init_commands.push(InitCommand {
                            transition: transition.trim().into(),
                            index: u16::try_from(value(cmd, "Index")?)
                                .map_err(|_| "启动命令索引无效")?,
                            subindex: u8::try_from(value(cmd, "SubIndex")?)
                                .map_err(|_| "启动命令子索引无效")?,
                            data: parse_hex(text(cmd, "Data"))?,
                        });
                    }
                    if init_commands.len() > 256 {
                        return Err("ESI 启动命令过多".into());
                    }
                }
            }
            if mailbox.is_some_and(|m| {
                child(m, "SoE").is_some_and(|s| s.descendants().any(|n| n.has_tag_name("InitCmd")))
            }) {
                startup_error = Some("此设备需要 SoE 启动命令, 当前仅支持 CoE 配置".into());
            }
            let objects = parse_dictionary_objects(device)?;
            devices.push(DeviceDescription {
                identity: DeviceIdentity {
                    vendor,
                    product,
                    revision,
                },
                name: if name(device).is_empty() {
                    ty.text().unwrap_or("EtherCAT").into()
                } else {
                    name(device)
                },
                coe,
                foe,
                dc: child(device, "Dc").is_some(),
                rx: pdos(device, "RxPdo")?,
                tx: pdos(device, "TxPdo")?,
                objects,
                init_commands,
                startup_error,
            });
            let description = devices.last_mut().unwrap();
            if vendor == 0x46494946 && product == 0x41434341 {
                let half = |index, subindex, bits| {
                    subindex == 0
                        && bits == 16
                        && matches!(
                            index,
                            0x2004
                                | 0x2006
                                | 0x2008
                                | 0x200a
                                | 0x2014
                                | 0x2016
                                | 0x2018
                                | 0x201a
                                | 0x201c
                                | 0x201e
                                | 0x202a
                                | 0x202c
                                | 0x202e
                                | 0x2400
                                | 0x2402
                        )
                };
                for entry in description
                    .rx
                    .iter_mut()
                    .chain(&mut description.tx)
                    .flat_map(|pdo| &mut pdo.entries)
                {
                    if half(entry.index, entry.subindex, entry.bit_length) {
                        entry.data_type = DataType::Real16;
                    }
                }
                for object in &mut description.objects {
                    if half(object.index, object.subindex, object.bits) {
                        object.data_type = DataType::Real16;
                    }
                }
            }
            if devices.len() > 1024 {
                return Err("ESI 中的设备型号过多".into());
            }
        }
        if devices.is_empty() {
            return Err("ESI 中没有设备型号".into());
        }
        Ok(Self { devices })
    }
    pub fn matching(&self, vendor: u32, product: u32, revision: u32) -> Option<&DeviceDescription> {
        self.devices
            .iter()
            .find(|d| d.identity.matches(vendor, product, revision))
    }
}

fn parse_dictionary_objects(device: Node<'_, '_>) -> Result<Vec<Object>, String> {
    let mut types = HashMap::new();
    for ty in device.descendants().filter(|n| n.has_tag_name("DataType")) {
        if let Some(name) = child(ty, "Name").and_then(|n| n.text()) {
            types.entry(name).or_insert(ty);
        }
    }

    let mut out = Vec::new();
    for object in device.descendants().filter(|n| {
        n.has_tag_name("Object") && n.parent().is_some_and(|p| p.has_tag_name("Objects"))
    }) {
        let index = u16::try_from(value(object, "Index")?).map_err(|_| "SDO 索引无效")?;
        let type_name = text(object, "Type");
        let name = text(object, "Name");
        if let Some(ty) = types.get(type_name) {
            let before = out.len();
            for item in ty.children().filter(|n| n.has_tag_name("SubItem")) {
                let Some(subindex) =
                    number(text(item, "SubIdx")).and_then(|v| u8::try_from(v).ok())
                else {
                    continue;
                };
                if let Some(field) = parse_dictionary_field(item, index, subindex, Some(name)) {
                    out.push(field);
                }
            }
            if out.len() != before {
                continue;
            }
        }
        if let Some(field) = parse_dictionary_field(object, index, 0, None) {
            out.push(field);
        }
    }
    Ok(out)
}

fn parse_dictionary_field(
    node: Node<'_, '_>,
    index: u16,
    subindex: u8,
    parent: Option<&str>,
) -> Option<Object> {
    let bits = number(text(node, "BitSize")).filter(|v| (1..=65535).contains(v))?;
    let name = text(node, "Name");
    Some(Object {
        index,
        subindex,
        bits: bits as usize,
        name: match parent {
            Some(parent) => format!("{parent} · {name}"),
            None => name.to_owned(),
        },
        data_type: DataType::from_esi(text(node, "Type")),
        writable: child(node, "Flags").is_some_and(|f| text(f, "Access").contains('w')),
    })
}

#[test]
fn type_resolution_preserves_document_order_and_device_boundaries() {
    let xml = r#"<EtherCATInfo><Vendor><Id>1</Id></Vendor>
      <Device><Type ProductCode="2"/>
        <Objects>
          <Object><Index>1</Index><Name>A</Name><Type> T </Type></Object>
          <Object><Index>2</Index><Name>B</Name><Type>T</Type></Object>
          <Object><Index>3</Index><Name>C</Name><Type>UINT</Type><BitSize>16</BitSize></Object>
        </Objects>
        <DataType><Name>T</Name>
          <SubItem><SubIdx>256</SubIdx><BitSize>16</BitSize></SubItem>
          <SubItem><SubIdx>1</SubIdx><Name>x</Name><Type>INT</Type><BitSize>16</BitSize>
            <Flags><Access>rw</Access></Flags></SubItem>
        </DataType>
        <DataType><Name>T</Name>
          <SubItem><SubIdx>2</SubIdx><BitSize>8</BitSize></SubItem>
        </DataType>
        <DataType><Name>UINT</Name>
          <SubItem><SubIdx>1</SubIdx><BitSize>0</BitSize></SubItem>
        </DataType>
      </Device>
      <Device><Type ProductCode="3"/>
        <Objects><Object><Index>1</Index><Name>D</Name><Type>T</Type><BitSize>8</BitSize></Object></Objects>
      </Device>
    </EtherCATInfo>"#;
    let esi = Esi::parse(xml).unwrap();
    let first = &esi.devices[0].objects;
    assert_eq!(first.len(), 3);
    assert_eq!(first[0].name, "A · x");
    assert_eq!(first[1].name, "B · x");
    assert_eq!(first[1].index, 2);
    assert_eq!(first[1].subindex, 1);
    assert_eq!(first[1].data_type, DataType::Signed);
    assert!(first[1].writable);
    assert_eq!(first[2].data_type, DataType::Unsigned);
    let second = &esi.devices[1].objects[0];
    assert_eq!(second.name, "D");
    assert!(!second.writable);
    assert_eq!(second.subindex, 0);
}

#[test]
#[ignore = "timing harness, run with --ignored --nocapture"]
fn perf_esi_dictionary() {
    use std::fmt::Write;

    let mut xml = String::from(
        r#"<EtherCATInfo><Vendor><Id>1</Id></Vendor>
        <Device><Type ProductCode="2"/><Dictionary><Objects>"#,
    );
    for index in 0x2000..0x2c00 {
        write!(xml, "<Object><Index>{index}</Index><Type>UINT</Type><Name>obj{index}</Name><BitSize>16</BitSize></Object>").unwrap();
    }
    xml.push_str("</Objects></Dictionary></Device></EtherCATInfo>");
    let start = std::time::Instant::now();
    let parsed = Esi::parse(std::hint::black_box(&xml)).unwrap();
    eprintln!("3072 ESI objects in {:?}", start.elapsed());
    assert_eq!(parsed.devices[0].objects.len(), 3072);
}
