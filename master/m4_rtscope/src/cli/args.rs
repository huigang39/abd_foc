pub(super) use rt_shared::terminal::options::{
    collect_options, find_option, has_flag, required_option,
};

pub(super) fn parse_f64(raw: &str, label: &str) -> Result<f64, String> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            if crate::is_zh() {
                format!("{label}\"{raw}\"不是有效的有限数值")
            } else {
                format!("{label} \"{raw}\" is not a valid finite number")
            }
        })
}

pub(super) fn parse_u32(raw: &str, label: &str) -> Result<u32, String> {
    raw.trim().parse::<u32>().map_err(|_| {
        if crate::is_zh() {
            format!("{label}\"{raw}\"不是有效的正整数")
        } else {
            format!("{label} \"{raw}\" is not a valid positive integer")
        }
    })
}

pub(super) fn optional_number(args: &[String], name: &str) -> Result<Option<f64>, String> {
    find_option(args, name)
        .map(|v| parse_f64(&v, name))
        .transpose()
}

pub(super) fn positive(args: &[String], name: &str) -> Result<Option<f64>, String> {
    let val = optional_number(args, name)?;
    if val.is_some_and(|v| v <= 0.) {
        return Err(format!("{name} 必须为正数"));
    }
    Ok(val)
}

pub(super) fn port(args: &[String], name: &str) -> Result<Option<u16>, String> {
    find_option(args, name)
        .map(|v| {
            v.trim()
                .parse::<u16>()
                .map_err(|_| format!("{name} 超出范围"))
        })
        .transpose()
}
