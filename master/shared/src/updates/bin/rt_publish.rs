use std::path::Path;

fn main() -> Result<(), String> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    match a.as_slice() {
        [cmd, key] if cmd == "keygen" => rt_shared::updates::create_key(Path::new(key)),
        [cmd, input, output, key] if cmd == "sign-components" => {
            rt_shared::updates::sign_components(Path::new(input), Path::new(output), Path::new(key))
        }
        [cmd, component, path] if cmd == "sdk-version" => {
            let version = rt_shared::updates::sdk_version(component, Path::new(path))
                .ok_or_else(|| format!("Cannot determine {component} SDK version from {path}"))?;
            println!("{version}");
            Ok(())
        }
        [cmd, key] if cmd == "public" => {
            println!("{}", rt_shared::updates::public_key(Path::new(key))?);
            Ok(())
        }
        [cmd, dir, out, repo, version, key] if cmd == "pack" => rt_shared::updates::publish(
            Path::new(dir),
            Path::new(out),
            repo,
            version,
            Path::new(key),
        ),
        _ => Err(
            "expected keygen <key>, public <key>, sdk-version <component> <path>, sign-components <input> <output> <key> or pack <payload> <output> <owner/repository> <version> <key>"
                .into(),
        ),
    }
}
