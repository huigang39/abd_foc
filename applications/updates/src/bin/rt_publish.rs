use std::path::Path;

fn main() -> Result<(), String> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    match a.as_slice() {
        [cmd, key] if cmd == "keygen" => actuator_updates::create_key(Path::new(key)),
        [cmd, input, output, key] if cmd == "sign-components" => {
            actuator_updates::sign_components(Path::new(input), Path::new(output), Path::new(key))
        }
        [cmd, key] if cmd == "public" => {
            println!("{}", actuator_updates::public_key(Path::new(key))?);
            Ok(())
        }
        [cmd, dir, out, repo, version, key] if cmd == "pack" => actuator_updates::publish(
            Path::new(dir),
            Path::new(out),
            repo,
            version,
            Path::new(key),
        ),
        _ => Err(
            "expected keygen <key>, public <key> or pack <payload> <output> <owner/repository> <version> <key>"
                .into(),
        ),
    }
}
