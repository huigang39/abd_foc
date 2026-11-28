fn main() {
    let root = rtstore::firmware::directory();
    for path in std::env::args_os().skip(1) {
        match rtstore::firmware::import_previous(&root, std::path::Path::new(&path)) {
            Ok(Some(record)) => println!("已归档：{} · {}", record.name, record.compiled_at),
            Ok(None) => println!(
                "已有记录或没有完整固件：{}",
                std::path::Path::new(&path).display()
            ),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
    }
}
