pub fn example_document() -> serde_json::Value {
    crate::build_view(&rtcore::configuration::Configuration::example().0)
}

pub fn generated_configuration(root: &std::path::Path) -> String {
    let directory = root.join("firmware/configuration");
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    paths
        .iter()
        .map(|path| std::fs::read_to_string(path).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}
