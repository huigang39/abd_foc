#[inline]
fn is_value_token(token: &str) -> bool {
    !token.starts_with("--")
}

pub fn find_option(args: &[String], name: &str) -> Option<String> {
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            return args.get(index + 1).filter(|v| is_value_token(v)).cloned();
        }
        if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            return Some(value.to_owned());
        }
        index += 1;
    }
    None
}

pub fn required_option(args: &[String], name: &str) -> Result<String, String> {
    find_option(args, name).ok_or_else(|| {
        if super::is_zh() {
            format!("缺少参数 {name}, 请补充后重试")
        } else {
            format!("Missing required option {name}")
        }
    })
}

pub fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|item| item == name)
}

pub fn collect_options(args: &[String], name: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == name {
            if let Some(value) = args.get(index + 1).filter(|v| is_value_token(v)) {
                values.push(value.clone());
                index += 2;
                continue;
            }
        } else if let Some(rest) = args[index].strip_prefix(name)
            && let Some(value) = rest.strip_prefix('=')
        {
            values.push(value.to_owned());
        }
        index += 1;
    }
    values
}
