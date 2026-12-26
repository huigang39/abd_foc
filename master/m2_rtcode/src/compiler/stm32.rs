use super::text;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Startup {
    Cmsis,
    Bootloader,
}

pub(super) fn gcc_link_args(
    mut args: Vec<String>,
    startup: Startup,
    objects: &[PathBuf],
    script: &Path,
    elf: &Path,
) -> Vec<String> {
    args.extend([
        "-nostartfiles".into(),
        "--specs=nano.specs".into(),
        "--specs=nosys.specs".into(),
        "-T".into(),
        text(script),
        "-Wl,--gc-sections".into(),
    ]);
    if startup == Startup::Cmsis {
        args.extend([
            format!("-Wl,-Map={}", text(&elf.with_extension("map"))),
            "-l:crti.o".into(),
            "-l:crtbegin.o".into(),
        ]);
    }
    args.extend(objects.iter().map(|p| text(p)));
    args.extend(["-Wl,--start-group".into(), "-lc".into()]);
    if startup == Startup::Cmsis {
        args.push("-lm".into());
    }
    args.push("-Wl,--end-group".into());
    if startup == Startup::Cmsis {
        args.extend(["-l:crtend.o".into(), "-l:crtn.o".into()]);
    }
    args.extend(["-o".into(), text(elf)]);
    args
}

#[cfg(test)]
mod tests;
