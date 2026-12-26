use super::{array, catalog, text};
use serde_json::Value;
use std::collections::HashSet;

pub fn c_identifier(name: &str) -> bool {
    const RESERVED: &str = "auto break case char const continue default do double else enum extern float for goto if inline int long register restrict return short signed sizeof static struct switch typedef union unsigned void volatile while _Alignas _Alignof _Atomic _Bool _Complex _Generic _Imaginary _Noreturn _Static_assert _Thread_local";
    name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !RESERVED.split_whitespace().any(|word| word == name)
}
pub fn render(structure: &Value) -> Result<String, String> {
    let name = text(&structure["name"]);
    if !c_identifier(name) {
        return Err("结构名称必须是有效的 C 标识符".into());
    }
    let fields = array(&structure["fields"]);
    if fields.is_empty() {
        return Err(format!("{name} 没有字段, 不能生成空结构"));
    }
    let mut output = String::from("typedef struct {\n");
    let mut seen = HashSet::new();
    for field in fields {
        let field_name = text(&field["name"]);
        let count = field["count"].as_u64().unwrap_or(0);
        let kind = match text(&field["type"]) {
            "u8" => "uint8_t",
            "i8" => "int8_t",
            "u16" => "uint16_t",
            "u32" => "uint32_t",
            "i16" => "int16_t",
            "i32" => "int32_t",
            "f32" => "float",
            "bool" => "bool",
            _ => "",
        };
        if !c_identifier(field_name)
            || !seen.insert(field_name)
            || kind.is_empty()
            || !(1..=4096).contains(&count)
        {
            return Err(format!("{name} 的字段定义无效: {field_name}"));
        }
        let suffix = if count == 1 {
            String::new()
        } else {
            format!("[{count}]")
        };
        output.push_str(&format!("    {kind} {field_name}{suffix};\n"));
    }
    output.push_str(&format!("}} {name};\n"));
    Ok(output)
}
pub fn structures<'a>(project: &'a Value, module_id: &str) -> Result<Vec<&'a Value>, String> {
    ["input", "output", "state"]
        .iter()
        .map(|role| {
            array(&project["design"]["structures"])
                .iter()
                .find(|structure| {
                    structure["id"] == project["design"]["moduleContracts"][module_id][role]
                        && structure["owner"] == module_id
                })
                .ok_or_else(|| format!("{module_id} 的{role}结构未正确绑定"))
        })
        .collect()
}
pub fn check_layout(project: &Value, id: &str) -> Result<(), String> {
    let cat = catalog();
    let metadata = array(&cat["modules"])
        .iter()
        .find(|module| module["id"] == id)
        .ok_or("未知模块")?;
    check_layout_against(project, metadata)
}
pub fn check_layout_against(project: &Value, metadata: &Value) -> Result<(), String> {
    let id = text(&metadata["id"]);
    for (index, role) in ["input", "output", "state"].iter().enumerate() {
        let actual = structures(project, id)?[index];
        render(actual)?;
        let expected = &metadata["contracts"][role];
        let same = actual["name"] == expected["name"]
            && array(&actual["fields"]).len() == array(&expected["fields"]).len()
            && array(&actual["fields"])
                .iter()
                .zip(array(&expected["fields"]))
                .all(|(a, b)| {
                    ["name", "type", "count", "unit"]
                        .iter()
                        .all(|key| a[key] == b[key])
                });
        if !same {
            return Err(format!(
                "{}的{role}字段与运行实现不一致, 需要同步模块代码",
                text(&metadata["title"])
            ));
        }
    }
    Ok(())
}
