// 仅索引公民链拥有的完整JSON；生成物只进入OUT_DIR。 / Index the owner's complete JSON files into OUT_DIR.
use std::{env, fs, path::PathBuf};

fn main() {
    let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../chains");
    println!("cargo:rerun-if-changed={}", source.display());
    let mut files = fs::read_dir(&source)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect::<Vec<_>>();
    files.sort();
    let mut output = String::new();
    let mut index = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for file in files {
        let bytes = fs::read(&file).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let country = value["properties"]["countryCode"].as_str().unwrap();
        assert_eq!(
            file.file_name().unwrap().to_str().unwrap(),
            format!("citizenchain-{}.json", country.to_ascii_lowercase())
        );
        println!("cargo:rerun-if-changed={}", file.display());
        output.push_str(&format!(
            "pub const {country}: &str = include_str!({:?});\n",
            file.canonicalize().unwrap()
        ));
        index.push_str(&format!("({country:?}, {country}.as_bytes()),\n"));
    }
    index.push_str("];\n");
    output.push_str(&index);
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("files.rs"),
        output,
    )
    .unwrap();
}
