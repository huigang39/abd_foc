//! Resolve CoE object types within the containing ESI device.

use super::{DataType, Node, Object, child, number, text, value};
use std::collections::HashMap;

pub(super) fn objects(device: Node<'_, '_>) -> Result<Vec<Object>, String> {
    // Name resolution is device-local and the first definition wins. Borrow the
    // XML nodes so each SDO lookup needs neither a tree walk nor an owned name.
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
                if let Some(field) = field(item, index, subindex, Some(name)) {
                    out.push(field);
                }
            }
            if out.len() != before {
                continue;
            }
        }
        // No usable subitems. A valid parent can still describe a scalar.
        if let Some(field) = field(object, index, 0, None) {
            out.push(field);
        }
    }
    Ok(out)
}

fn field(node: Node<'_, '_>, index: u16, subindex: u8, parent: Option<&str>) -> Option<Object> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ethercat::Esi;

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
}
