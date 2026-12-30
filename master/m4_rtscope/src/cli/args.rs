pub(super) use rt_shared::terminal::options::{
    collect_options, find_option, has_flag, required_option,
};

pub(super) fn parse_f64(raw: &str, label: &str) -> Result<f64, String> {
    rt_shared::strip_number_separators(raw)
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            crate::tr_format!(
                "{label} \"{raw}\" is not a valid finite number",
                "{label} \"{raw}\" 不是有效的有限数值"
            )
        })
}

pub(super) fn parse_u32(raw: &str, label: &str) -> Result<u32, String> {
    rt_shared::strip_number_separators(raw)
        .parse::<u32>()
        .map_err(|_| {
            crate::tr_format!(
                "{label} \"{raw}\" is not a valid positive integer",
                "{label} \"{raw}\" 不是有效的正整数"
            )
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
        return Err(crate::tr_format!(
            "{name} must be positive",
            "{name} 必须为正数"
        ));
    }
    Ok(val)
}

pub(super) fn port(args: &[String], name: &str) -> Result<Option<u16>, String> {
    find_option(args, name)
        .map(|v| {
            rt_shared::strip_number_separators(&v)
                .parse::<u16>()
                .map_err(|_| {
                    crate::tr_format!(
                        "{name} \"{v}\" is out of valid port range (0~65535)",
                        "{name} \"{v}\" 超出有效端口范围 (0~65535)"
                    )
                })
        })
        .transpose()
}
