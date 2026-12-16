use super::{array, text, write, write_json};
use regex::Regex;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
const DEVICE_GROUP: &str = "ABD-FOC";

pub(crate) fn device_name(project: &Value) -> Result<String, String> {
    let name = project["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .ok_or("缺少 EtherCAT 工程名")?;
    let stem = crate::rtscope_profile::safe_stem_name(name);
    if stem.len() > u8::MAX as usize || stem.encode_utf16().count() + 4 > 255 {
        return Err("EtherCAT 设备名称超过 SII 或文件名长度限制".into());
    }
    Ok(stem)
}

pub(crate) fn artifact_paths(root: &Path, name: &str) -> [(&'static str, PathBuf); 3] {
    let build = root.join("build");
    [
        ("xml", build.join(format!("{name}.xml"))),
        ("sii", build.join(format!("{name}.sii"))),
        ("json", build.join("reports/ethercat_protocol.json")),
    ]
}

fn c_name(name: &str) -> String {
    use std::fmt::Write;

    let mut literal = String::from("\"");
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-') {
            literal.push(byte as char);
        } else {
            write!(&mut literal, "\\{byte:03o}").unwrap();
        }
    }
    literal.push('"');
    literal
}

pub fn protocol() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("schemas/ethercat_protocol.json"))
            .expect("built-in EtherCAT schema")
    })
}
fn number(value: &Value) -> u32 {
    value.as_u64().unwrap_or(0) as u32
}
fn info(kind: &str) -> (u8, &'static str, &'static str, u8) {
    match kind {
        "u8" => (8, "UNSIGNED8", "USINT", 5),
        "i8" => (8, "INTEGER8", "SINT", 2),
        "u16" => (16, "UNSIGNED16", "UINT", 6),
        "u32" => (32, "UNSIGNED32", "UDINT", 7),
        "f32" => (32, "REAL32", "REAL", 8),
        _ => unreachable!("built-in schema"),
    }
}
fn input_address(p: &Value) -> u32 {
    0x1100 + (number(&p["rxBytes"]) * 3).div_ceil(128) * 128
}
fn word(value: u32) -> Vec<u8> {
    (value as u16).to_le_bytes().to_vec()
}
fn category(data: &mut [u8], offset: &mut usize, id: u32, mut bytes: Vec<u8>) {
    if !bytes.len().is_multiple_of(2) {
        bytes.push(0);
    }
    let mut output = word(id);
    output.extend(word((bytes.len() / 2) as u32));
    output.extend(bytes);
    data[*offset..*offset + output.len()].copy_from_slice(&output);
    *offset += output.len();
}
#[cfg(test)]
fn sii() -> Vec<u8> {
    sii_for(protocol(), DEVICE_GROUP)
}
fn sii_for(p: &Value, name: &str) -> Vec<u8> {
    let mut data = vec![255u8; 2048];
    data[..128].fill(0);
    data[..14].copy_from_slice(&[0x82, 2, 4, 0x44, 5, 0, 0xff, 0, 0, 0, 0x40, 0xc0, 0, 0]);
    let mut crc = 255u8;
    for byte in &data[..14] {
        crc ^= byte;
        for _ in 0..8 {
            crc = crc.wrapping_shl(1) ^ if crc & 128 != 0 { 7 } else { 0 };
        }
    }
    data[14] = crc;
    for (offset, key) in [(16, "vendorId"), (20, "productCode"), (24, "revision")] {
        data[offset..offset + 4].copy_from_slice(&number(&p[key]).to_le_bytes());
    }
    for (offset, value) in [
        (48, 0x1000),
        (50, 128),
        (52, 0x1080),
        (54, 128),
        (56, 4),
        (124, 15),
        (126, 1),
    ] {
        data[offset..offset + 2].copy_from_slice(&(value as u16).to_le_bytes());
    }
    let mut offset = 128;
    let mut strings = vec![2];
    for value in [DEVICE_GROUP, name] {
        strings.push(value.len() as u8);
        strings.extend(value.as_bytes());
    }
    category(&mut data, &mut offset, 10, strings);
    let mut general = vec![0; 32];
    general[0] = 1;
    general[2] = 2;
    general[3] = 2;
    general[5] = 3;
    general[12] = 0x11;
    category(&mut data, &mut offset, 30, general);
    category(&mut data, &mut offset, 40, vec![1, 2, 3, 0]);
    let mut sm = Vec::new();
    for (address, length, control, kind) in [
        (0x1000, 128, 0x26, 1),
        (0x1080, 128, 0x22, 2),
        (0x1100, number(&p["rxBytes"]), 0x64, 3),
        (input_address(p), number(&p["txBytes"]), 0x20, 4),
    ] {
        sm.extend(word(address));
        sm.extend(word(length));
        sm.extend([control, 0, 1, kind]);
    }
    category(&mut data, &mut offset, 41, sm);
    for (id, index, sm, key) in [(50, 0x1a00, 3, "tx"), (51, 0x1600, 2, "rx")] {
        let entries = array(&p[key]);
        let mut bytes = word(index);
        bytes.extend([entries.len() as u8, sm, 0, 0, 0, 0]);
        for row in entries {
            let (bits, _, _, datatype) = info(text(&row[2]));
            bytes.extend(word(number(&row[0])));
            bytes.extend([0, 0, datatype, bits, 0, 0]);
        }
        category(&mut data, &mut offset, id, bytes);
    }
    data[offset..offset + 2].copy_from_slice(&[255, 255]);
    data
}
fn esi_for(p: &Value, name: &str) -> String {
    let pdo = |tag: &str, index: u32, sm: u8, key: &str| {
        let mut result = format!(
            "<{tag} Fixed=\"1\" Mandatory=\"1\" Sm=\"{sm}\"><Index>#x{index:X}</Index><Name>{tag}</Name>"
        );
        for row in array(&p[key]) {
            let (bits, _, datatype, _) = info(text(&row[2]));
            result.push_str(&format!("<Entry><Index>#x{:X}</Index><SubIndex>0</SubIndex><BitLen>{bits}</BitLen><Name>{}</Name><DataType>{datatype}</DataType></Entry>",number(&row[0]),text(&row[1])));
        }
        result.push_str(&format!("</{tag}>"));
        result
    };
    let config = sii_for(p, name)[..14]
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<String>();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<EtherCATInfo Version=\"1.6\"><Vendor><Id>#x{:X}</Id><Name>FFTAI</Name></Vendor><Descriptions><Groups><Group><Type>{DEVICE_GROUP}</Type><Name>{DEVICE_GROUP}</Name></Group></Groups><Devices><Device Physics=\"YY\"><Type ProductCode=\"#x{:X}\" RevisionNo=\"#x{:X}\">{name}</Type><Name>{name}</Name><GroupType>{DEVICE_GROUP}</GroupType><Profile><ProfileNo>402</ProfileNo></Profile><Fmmu>Outputs</Fmmu><Fmmu>Inputs</Fmmu><Fmmu>MBoxState</Fmmu><Sm DefaultSize=\"128\" StartAddress=\"#x1000\" ControlByte=\"#x26\" Enable=\"1\">MBoxOut</Sm><Sm DefaultSize=\"128\" StartAddress=\"#x1080\" ControlByte=\"#x22\" Enable=\"1\">MBoxIn</Sm><Sm DefaultSize=\"{}\" StartAddress=\"#x1100\" ControlByte=\"#x64\" Enable=\"1\">Outputs</Sm><Sm DefaultSize=\"{}\" StartAddress=\"#x{:X}\" ControlByte=\"#x20\" Enable=\"1\">Inputs</Sm>{}{}<Mailbox DataLinkLayer=\"1\"><CoE SdoInfo=\"1\" PdoAssign=\"0\" PdoConfig=\"0\" CompleteAccess=\"0\"/></Mailbox><Eeprom><ByteSize>2048</ByteSize><ConfigData>{config}</ConfigData></Eeprom></Device></Devices></Descriptions></EtherCATInfo>\n",
        number(&p["vendorId"]),
        number(&p["productCode"]),
        number(&p["revision"]),
        number(&p["rxBytes"]),
        number(&p["txBytes"]),
        input_address(p),
        pdo("RxPdo", 0x1600, 2, "rx"),
        pdo("TxPdo", 0x1a00, 3, "tx")
    )
}
fn replace(source: String, pattern: &str, replacement: &str) -> Result<String, String> {
    Ok(Regex::new(pattern)
        .map_err(|e| e.to_string())?
        .replace_all(&source, replacement)
        .into_owned())
}
fn dictionary_object(
    index: u32,
    kind: &str,
    flags: &str,
    descriptor: &str,
    name: &str,
    data: &str,
) -> (u32, String) {
    (
        index,
        format!(
            "    {{\n        NULL,\n        NULL,\n        0x{index:04x},\n        {{{kind}, {flags}}},\n        {descriptor},\n        (const unsigned char *)\"{name}\\0\\xff\",\n        {data},\n        NULL,\n        NULL,\n        0\n    }}"
        ),
    )
}

pub fn generate(root: &Path, ssc: &Path, build_id: &str, project: &Value) -> Result<(), String> {
    let device = device_name(project)?;
    if build_id.len() != 64 || !build_id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("构建摘要必须是 SHA-256".into());
    }
    let digest = (0..64)
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&build_id[index..index + 2], 16)
                .unwrap()
                .to_string()
        })
        .collect::<Vec<_>>()
        .chunks(16)
        .map(|row| row.join(", "))
        .collect::<Vec<_>>()
        .join(",\n    ");
    let vendor = root.join("firmware/application/communication/ethercat/vendor/ssc");
    std::fs::create_dir_all(&vendor).map_err(|e| e.to_string())?;
    let bootstrap_case = Regex::new(r"case INIT_2_BOOT\s*:").unwrap();
    for name in [
        "ecat_def.h",
        "applInterface.h",
        "esc.h",
        "ecatslv.h",
        "ecatappl.h",
        "coeappl.h",
        "objdef.h",
        "sdoserv.h",
        "mailbox.h",
        "ecatcoe.h",
        "ecatfoe.h",
        "foeappl.h",
        "bootmode.h",
        "ecatslv.c",
        "ecatappl.c",
        "coeappl.c",
        "objdef.c",
        "sdoserv.c",
        "mailbox.c",
        "ecatcoe.c",
    ] {
        let mut source = std::fs::read_to_string(ssc.join(name))
            .map_err(|e| format!("{name}: {e}"))?
            .replace("\"FSANeo.h\"", "\"ethercat_application.h\"")
            .replace("\"lan9253_ssc_port.h\"", "\"ethercat_ssc_port.h\"");
        if name == "ecatslv.c"
            && let Some(start) = bootstrap_case.find(&source)
            && let Some(tail) = source[start.end()..].find("case INIT_2_PREOP")
        {
            source.replace_range(start.start()..start.end()+tail,"case INIT_2_BOOT: case BOOT_2_INIT: result = ALSTATUSCODE_BOOTNOTSUPP; break;\n        ");
        }
        if name == "coeappl.c" {
            source = replace(
                source,
                r"\|\s*SYNCTYPE_(?:DCSYNC0SUPP|DCSYNC1SUPP|SUBCYCLESUPP)\b",
                "",
            )?;
        }
        if name == "mailbox.c" {
            for (pattern, replacement) in [
                (r"(?m)^\s*u16FoeMaxSendBlockSize\s*=.*;\r?$", ""),
                (r"\bFOE_Init\(\);", ""),
                (
                    r"(?s)case MBX_TYPE_FOE:.*?break;",
                    "case MBX_TYPE_FOE: result = MBXERR_UNSUPPORTEDPROTOCOL; break;",
                ),
                (
                    r"else\s+if\s*\(\s*u8MailboxSendReqStored & FOE_SERVICE\s*\)\s*\{[^}]*\}",
                    "",
                ),
            ] {
                source = replace(source, pattern, replacement)?;
            }
        }
        if name == "ecat_def.h" {
            for (key, value) in [
                ("DC_SUPPORTED", "0".into()),
                ("FOE_SUPPORTED", "0".into()),
                ("BOOTSTRAPMODE_SUPPORTED", "0".into()),
                ("COMPLETE_ACCESS_SUPPORTED", "0".into()),
                ("ESC_SM_WD_SUPPORTED", "1".into()),
                ("DEVICE_NAME", c_name(&device)),
                ("DEVICE_NAME_LEN", device.len().to_string()),
                (
                    "PRODUCT_CODE",
                    format!("0x{:X}", number(&protocol()["productCode"])),
                ),
                (
                    "REVISION_NUMBER",
                    number(&protocol()["revision"]).to_string(),
                ),
                ("PD_CYCLE_TIME", "1000000".into()),
                (
                    "MAX_PD_INPUT_SIZE",
                    number(&protocol()["txBytes"]).to_string(),
                ),
                (
                    "MAX_PD_OUTPUT_SIZE",
                    number(&protocol()["rxBytes"]).to_string(),
                ),
            ] {
                source = replace(
                    source,
                    &format!(r"(#define\s+{key}\s+)[^\r\n]+"),
                    &format!("${{1}}{value}"),
                )?;
            }
        }
        write(&vendor.join(name), source)?;
    }
    let mut entries: Vec<(&Value, &str)> = array(&protocol()["rx"])
        .iter()
        .map(|row| (row, "rx"))
        .chain(array(&protocol()["tx"]).iter().map(|row| (row, "tx")))
        .collect();
    entries.sort_by_key(|(row, _)| number(&row[0]));
    let mut source = format!(
        "#include \"ethercat_application.h\"\n#include \"ethercat_protocol.h\"\n\nEthercatCommand ethercat_rx_command;\nEthercatFeedback ethercat_tx_feedback;\n\nstatic uint32_t protocol_magic = ABD_PROTOCOL_MAGIC;\n\nstatic const uint8_t build_digest[32] = {{\n    {digest}\n}};\n\n"
    );
    let mut objects = Vec::<(u32, String)>::new();
    for (row, dir) in entries {
        let idx = number(&row[0]);
        let name = text(&row[1]);
        let member = row.get(3).and_then(Value::as_str).unwrap_or(name);
        let (bits, kind, _, _) = info(text(&row[2]));
        let key = format!("od_{idx:x}");
        let (access, storage) = if dir == "rx" {
            ("WRITE | OBJACCESS_RXPDOMAPPING", "ethercat_rx_command")
        } else {
            (" | OBJACCESS_TXPDOMAPPING", "ethercat_tx_feedback")
        };
        source.push_str(&format!(
            "static const TSDOINFOENTRYDESC {key} = {{\n    DEFTYPE_{kind}, {bits}, ACCESS_READ{access}\n}};\n\n"
        ));
        objects.push(dictionary_object(
            idx,
            &format!("DEFTYPE_{kind}"),
            "OBJCODE_VAR << 8",
            &format!("&{key}"),
            name,
            &format!("&{storage}.{member}"),
        ));
    }
    for (index, key) in [(0x1600, "rx"), (0x1a00, "tx")] {
        let list = array(&protocol()[key]);
        let key = format!("map_{index:x}");
        let maps = list
            .iter()
            .map(|row| {
                format!(
                    "{}u",
                    number(&row[0]) * 65536 + info(text(&row[2])).0 as u32
                )
            })
            .collect::<Vec<_>>()
            .join(",\n        ");
        let descriptions =
            vec!["    {DEFTYPE_UNSIGNED32, 32, ACCESS_READ},"; list.len()].join("\n");
        source.push_str(&format!(
            "static struct {{\n    UINT16 count;\n    UINT32 values[{}];\n}} {key} = {{\n    {},\n    {{\n        {maps}\n    }}\n}};\n\nstatic const TSDOINFOENTRYDESC {key}_desc[] = {{\n    {{DEFTYPE_UNSIGNED8, 8, ACCESS_READ}},\n{descriptions}\n}};\n\n", list.len(), list.len()
        ));
        objects.push(dictionary_object(
            index,
            "DEFTYPE_PDOMAPPING",
            &format!("{} | (OBJCODE_REC << 8)", list.len()),
            &format!("{key}_desc"),
            "PDO mapping",
            &format!("&{key}"),
        ));
    }
    for (index, map) in [(0x1c12, 0x1600), (0x1c13, 0x1a00)] {
        let key = format!("assign_{index:x}");
        source.push_str(&format!(
            "static struct {{\n    UINT16 count;\n    UINT16 value;\n}} {key} = {{1, {map}}};\n\nstatic const TSDOINFOENTRYDESC {key}_desc[] = {{\n    {{DEFTYPE_UNSIGNED8, 8, ACCESS_READ}},\n    {{DEFTYPE_UNSIGNED16, 16, ACCESS_READ}},\n}};\n\n"
        ));
        objects.push(dictionary_object(
            index,
            "DEFTYPE_UNSIGNED16",
            "1 | (OBJCODE_ARR << 8)",
            &format!("{key}_desc"),
            "PDO assignment",
            &format!("&{key}"),
        ));
    }
    source.push_str("static const TSDOINFOENTRYDESC protocol_desc = {DEFTYPE_UNSIGNED32, 32, ACCESS_READ};\nstatic const TSDOINFOENTRYDESC digest_desc = {DEFTYPE_OCTETSTRING, 256, ACCESS_READ};\n\n");
    objects.push(dictionary_object(
        0x2000,
        "DEFTYPE_UNSIGNED32",
        "OBJCODE_VAR << 8",
        "&protocol_desc",
        "ABD protocol",
        "&protocol_magic",
    ));
    objects.push(dictionary_object(
        0x2001,
        "DEFTYPE_OCTETSTRING",
        "OBJCODE_VAR << 8",
        "&digest_desc",
        "Build identity",
        "(void *)build_digest",
    ));
    source.push_str("static UINT32 restart_signature = 0x52535431u;\nstatic const TSDOINFOENTRYDESC restart_desc = {DEFTYPE_UNSIGNED32, 32, ACCESS_READWRITE};\n\n");
    objects.push((0x2002, "    {NULL, NULL, 0x2002, {DEFTYPE_UNSIGNED32, OBJCODE_VAR << 8}, &restart_desc, (const unsigned char *)\"Restart\\0\\xff\", &restart_signature, NULL, ethercat_restart_write, 0}".into()));
    objects.sort_by_key(|(id, _)| *id);
    source.push_str(&format!(
        "TOBJECT ApplicationObjDic[] = {{\n{},\n    {{NULL, NULL, 0xffff, {{0, 0}}, NULL, NULL, NULL, NULL, NULL, 0}}\n}};\n",
        objects.into_iter().map(|(_, value)| value).collect::<Vec<_>>().join(",\n")
    ));
    write(
        &root.join("firmware/application/communication/ethercat/config/ethercat_dictionary.c"),
        source,
    )?;
    let sii = sii_for(protocol(), &device);
    let bytes = sii
        .chunks(16)
        .map(|row| {
            format!(
                "    {},\n",
                row.iter()
                    .map(|byte| format!("0x{byte:02x}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect::<String>();
    write(
        &root.join("firmware/application/communication/ethercat/config/eeprom.h"),
        format!("unsigned char aEepromData[2048] = {{\n{bytes}}};\n"),
    )?;
    let [(_, xml_path), (_, sii_path), (_, schema_path)] = artifact_paths(root, &device);
    write(&xml_path, esi_for(protocol(), &device))?;
    std::fs::write(sii_path, sii).map_err(|e| e.to_string())?;
    let mut schema = protocol().clone();
    schema["deviceName"] = device.into();
    schema["buildId"] = build_id.into();
    schema["synchronization"] = "SM2, minimum 1 ms; no DC".into();
    schema["units"] = "rad, rad/s, A, N.m, V".into();
    write_json(&schema_path, &schema)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_ethercat_names_use_the_same_project_stem() {
        let stem = device_name(&json!({"name": "  X7 /轴-A&1  "})).unwrap();
        assert_eq!(stem, "X7__轴-A_1");
        assert_eq!(c_name(&stem), r#""X7__\350\275\264-A_1""#);
        let xml = esi_for(protocol(), &stem);
        assert!(xml.contains(&format!(">{stem}</Type><Name>{stem}</Name>")));
        let data = sii_for(protocol(), &stem);
        let length = 134 + DEVICE_GROUP.len();
        assert_eq!(data[length] as usize, stem.len());
        assert_eq!(&data[length + 1..length + 1 + stem.len()], stem.as_bytes());
        assert_eq!(data.len(), 2048);
        assert_eq!(&data[..128], &sii()[..128]);
        let [(_, xml), (_, sii), (_, schema)] = artifact_paths(Path::new("root"), &stem);
        assert_eq!(xml, Path::new("root/build/X7__轴-A_1.xml"));
        assert_eq!(sii, Path::new("root/build/X7__轴-A_1.sii"));
        assert_eq!(
            schema,
            Path::new("root/build/reports/ethercat_protocol.json")
        );
    }

    #[test]
    fn ethernet_names_cannot_overflow_sii_or_filesystem() {
        assert!(device_name(&json!({"name":"轴".repeat(85)})).is_ok());
        assert!(device_name(&json!({"name":"轴".repeat(86)})).is_err());
        assert!(device_name(&json!({"name":"x".repeat(252)})).is_err());
        assert!(device_name(&json!({"name":"  "})).is_err());
    }
}
