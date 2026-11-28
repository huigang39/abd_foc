use crate::ethercat::process::{DataType, Entry, Layout, number, parse_hex};
use roxmltree::{Document, Node};
use std::{io::Read, path::Path};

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
    number(text(node, tag)).ok_or_else(|| format!("ESI 的 {tag} 数值无效。"))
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
                let index = u16::try_from(value(e, "Index")?).map_err(|_| "PDO 索引超出范围。")?;
                let bits =
                    usize::try_from(value(e, "BitLen")?).map_err(|_| "PDO 位宽超出范围。")?;
                if bits == 0 || bits > 65535 {
                    return Err("PDO 位宽必须为 1～65535。".into());
                }
                let subindex = if index == 0 {
                    0
                } else {
                    u8::try_from(value(e, "SubIndex")?).map_err(|_| "PDO 子索引超出范围。")?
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
                index: u16::try_from(value(p, "Index")?).map_err(|_| "PDO 索引超出范围。")?,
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
            .map_err(|e| format!("无法读取 ESI。\n\n技术详情：\n{}：{e}", path.display()))?
            .take(MAX_ESI_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("无法读取 ESI。\n\n技术详情：\n{e}"))?;
        Self::from_bytes(&bytes)
    }
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_ESI_BYTES {
            return Err("ESI 文件超过 8 MiB。".into());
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
                return Err("ESI 的 UTF-16 编码不完整。".into());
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
            let xml = String::from_utf16(&words).map_err(|_| "ESI 的 UTF-16 编码无效。")?;
            Self::parse(&xml)
        } else {
            Self::parse(
                std::str::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
                    .map_err(|_| "请将 ESI 保存为 UTF-8 或带 BOM 的 UTF-16。")?,
            )
        }
    }
    pub fn parse(xml: &str) -> Result<Self, String> {
        if xml.len() > MAX_ESI_BYTES {
            return Err("ESI 文件超过 8 MiB。".into());
        }
        let doc = Document::parse(xml)
            .map_err(|e| format!("ESI XML 无法解析（第 {} 行）。", e.pos().row))?;
        let root = doc.root_element();
        if !root.has_tag_name("EtherCATInfo") {
            return Err("请选择 EtherCAT ESI XML 文件。".into());
        }
        let vendor = child(root, "Vendor").ok_or("ESI 缺少厂商信息。")?;
        let vendor = u32::try_from(value(vendor, "Id")?).map_err(|_| "ESI 厂商编号无效。")?;
        let mut devices = Vec::new();
        for device in root.descendants().filter(|n| n.has_tag_name("Device")) {
            let ty = child(device, "Type").ok_or("ESI 缺少设备型号。")?;
            let product = ty
                .attribute("ProductCode")
                .and_then(number)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or("ESI 产品编号无效。")?;
            let revision = ty
                .attribute("RevisionNo")
                .map(|v| {
                    number(v)
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or("ESI 版本编号无效。")
                })
                .transpose()?;
            let mailbox = child(device, "Mailbox");
            let coe = mailbox.is_some_and(|m| child(m, "CoE").is_some());
            let foe = mailbox.is_some_and(|m| child(m, "FoE").is_some());
            let mut objects = Vec::new();
            let mut init_commands = Vec::new();
            let mut startup_error = None;
            if let Some(coe) = mailbox.and_then(|m| child(m, "CoE")) {
                for cmd in coe.descendants().filter(|n| n.has_tag_name("InitCmd")) {
                    if child(cmd, "Data").is_none()
                        || cmd
                            .descendants()
                            .any(|n| n.has_tag_name("Validate") || n.has_tag_name("DataMask"))
                    {
                        startup_error =
                            Some("此 ESI 包含校验型启动命令，需要设备专用适配。".into());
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
                            Some("此 ESI 的启动命令需要 Complete Access 或自动参数适配。".into());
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
                        startup_error = Some("此 ESI 的状态切换命令需要设备专用适配。".into());
                        continue;
                    }
                    for transition in transitions {
                        init_commands.push(InitCommand {
                            transition: transition.trim().into(),
                            index: u16::try_from(value(cmd, "Index")?)
                                .map_err(|_| "启动命令索引无效。")?,
                            subindex: u8::try_from(value(cmd, "SubIndex")?)
                                .map_err(|_| "启动命令子索引无效。")?,
                            data: parse_hex(text(cmd, "Data"))?,
                        });
                    }
                    if init_commands.len() > 256 {
                        return Err("ESI 启动命令过多。".into());
                    }
                }
            }
            if mailbox.is_some_and(|m| {
                child(m, "SoE").is_some_and(|s| s.descendants().any(|n| n.has_tag_name("InitCmd")))
            }) {
                startup_error = Some("此设备需要 SoE 启动命令，当前仅支持 CoE 配置。".into());
            }
            for object in device.descendants().filter(|n| {
                n.has_tag_name("Object") && n.parent().is_some_and(|p| p.has_tag_name("Objects"))
            }) {
                let index = u16::try_from(value(object, "Index")?).map_err(|_| "SDO 索引无效。")?;
                let flags = child(object, "Flags");
                let writable = flags.is_some_and(|f| text(f, "Access").contains('w'));
                let bits = number(text(object, "BitSize")).unwrap_or(0) as usize;
                let complex = device.descendants().find(|n| {
                    n.has_tag_name("DataType")
                        && child(*n, "Name")
                            .is_some_and(|name| name.text() == Some(text(object, "Type")))
                });
                let mut subitems = false;
                if let Some(ty) = complex {
                    for item in ty.children().filter(|n| n.has_tag_name("SubItem")) {
                        let Some(subindex) =
                            number(text(item, "SubIdx")).and_then(|n| u8::try_from(n).ok())
                        else {
                            continue;
                        };
                        let Some(bits) =
                            number(text(item, "BitSize")).filter(|b| *b > 0 && *b <= 65535)
                        else {
                            continue;
                        };
                        subitems = true;
                        let access = child(item, "Flags")
                            .map(|f| text(f, "Access"))
                            .unwrap_or("");
                        objects.push(Object {
                            index,
                            subindex,
                            name: format!("{} · {}", name(object), name(item)),
                            data_type: DataType::from_esi(text(item, "Type")),
                            bits: bits as usize,
                            writable: access.contains('w'),
                        });
                    }
                }
                if !subitems && bits > 0 && bits <= 65535 {
                    objects.push(Object {
                        index,
                        subindex: 0,
                        name: name(object),
                        data_type: DataType::from_esi(text(object, "Type")),
                        bits,
                        writable,
                    });
                }
            }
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
            if devices.len() > 1024 {
                return Err("ESI 中的设备型号过多。".into());
            }
        }
        if devices.is_empty() {
            return Err("ESI 中没有设备型号。".into());
        }
        Ok(Self { devices })
    }
    pub fn matching(&self, vendor: u32, product: u32, revision: u32) -> Option<&DeviceDescription> {
        self.devices
            .iter()
            .find(|d| d.identity.matches(vendor, product, revision))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r##"<EtherCATInfo><Vendor><Id>#x1234</Id></Vendor><Descriptions><Devices>
    <Device><Type ProductCode="#x5678" RevisionNo="1">IO</Type><Name>IO box</Name><Mailbox><CoE/><FoE/></Mailbox>
    <RxPdo Sm="2"><Index>#x1600</Index><Entry><Index>#x7000</Index><SubIndex>1</SubIndex><BitLen>1</BitLen><Name>Output</Name><DataType>BOOL</DataType></Entry><Entry><Index>0</Index><BitLen>7</BitLen></Entry></RxPdo>
    <RxPdo><Index>#x1601</Index><Entry><Index>#x7010</Index><SubIndex>1</SubIndex><BitLen>16</BitLen></Entry></RxPdo>
    </Device></Devices></Descriptions></EtherCATInfo>"##;
    #[test]
    fn imports_vendor_identity_and_preserves_padding_and_optional_mappings() {
        let esi = Esi::parse(XML).unwrap();
        let d = esi.matching(0x1234, 0x5678, 1).unwrap();
        assert!(d.foe && d.coe);
        assert!(esi.matching(0x1234, 0x5678, 2).is_none());
        let layout = d.layout(true).unwrap();
        assert_eq!(layout.bits, 8);
        assert_eq!(layout.entries[1].index, 0);
        assert_eq!(d.rx.len(), 2);
    }
    #[test]
    fn rejects_non_esi_and_external_entities() {
        assert!(Esi::parse("<html/>").is_err());
        assert!(Esi::parse(r#"<!DOCTYPE x [<!ENTITY leak SYSTEM "file:///secret">]><EtherCATInfo>&leak;</EtherCATInfo>"#).is_err());
    }
    #[test]
    fn reads_both_utf16_orders_and_utf8_bom() {
        let expected = Esi::parse(XML).unwrap().devices[0].identity;
        for little in [true, false] {
            let mut bytes = if little {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            };
            for word in XML.encode_utf16() {
                bytes.extend(if little {
                    word.to_le_bytes()
                } else {
                    word.to_be_bytes()
                });
            }
            assert_eq!(
                Esi::from_bytes(&bytes).unwrap().devices[0].identity,
                expected
            );
            bytes.pop();
            assert!(Esi::from_bytes(&bytes).is_err());
        }
        let mut bytes = vec![0xef, 0xbb, 0xbf];
        bytes.extend(XML.as_bytes());
        assert_eq!(
            Esi::from_bytes(&bytes).unwrap().devices[0].identity,
            expected
        );
    }
    #[test]
    fn startup_writes_are_decoded_but_unsupported_commands_are_not_silently_ignored() {
        let cmd = r##"<CoE><InitCmd><Transition>PS</Transition><Index>#x8000</Index><SubIndex>1</SubIndex><Data>01 02</Data></InitCmd></CoE>"##;
        let esi = Esi::parse(&XML.replace("<CoE/>", cmd)).unwrap();
        let d = &esi.devices[0];
        assert_eq!(d.init_commands[0].data, [1, 2]);
        assert!(d.startup_error.is_none());
        let unsupported = cmd.replace("<InitCmd>", "<InitCmd CompleteAccess=\"true\">");
        let esi = Esi::parse(&XML.replace("<CoE/>", &unsupported)).unwrap();
        assert!(esi.devices[0].startup_error.is_some());
        assert!(esi.devices[0].init_commands.is_empty());
    }
    #[test]
    fn expands_dictionary_record_subindices() {
        let dictionary = r##"<Profile><Dictionary><DataTypes><DataType><Name>Settings</Name><SubItem><SubIdx>1</SubIdx><Name>Gain</Name><Type>REAL</Type><BitSize>32</BitSize><Flags><Access>rw</Access></Flags></SubItem></DataType></DataTypes><Objects><Object><Index>#x8000</Index><Name>Loop</Name><Type>Settings</Type><BitSize>32</BitSize></Object></Objects></Dictionary></Profile>"##;
        let d = Esi::parse(&XML.replace("</Device>", &format!("{dictionary}</Device>")))
            .unwrap()
            .devices
            .remove(0);
        assert_eq!(d.objects.len(), 1);
        assert_eq!(d.objects[0].subindex, 1);
        assert_eq!(d.objects[0].data_type, DataType::Real32);
        assert!(d.objects[0].writable);
    }
}
