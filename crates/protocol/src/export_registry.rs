//! 将二维码注册表导出到各消费者，并检查生成文件一致性。 / Export the QR code registration form to each consumer and check the consistency of the generated file.

use qr_protocol::export::{
    export_qr_bodies_dart, export_qr_bodies_rust, export_qr_bodies_typescript,
    export_registry_dart, export_registry_json, qr_generated_section, replace_qr_generated_section,
};
use std::env;
use std::fs;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => {
            println!("{}", export_registry_json()?);
        }
        [flag, output] if flag == "--dart" => {
            let path = Path::new(output);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, export_registry_dart()?)?;
        }
        [flag, output] if flag == "--dart-bodies" => {
            write_generated(output, export_qr_bodies_dart()?)?;
        }
        [flag, output] if flag == "--ts-bodies" => {
            write_generated(output, export_qr_bodies_typescript()?)?;
        }
        [flag, output] if flag == "--rust-bodies" => {
            write_generated(output, export_qr_bodies_rust()?)?;
        }
        [flag, output] if flag == "--onchina-rust-bodies" => {
            write_section(output, export_qr_bodies_rust()?)?;
        }
        [flag, output] if flag == "--onchina-ts-bodies" => {
            write_section(output, export_qr_bodies_typescript()?)?;
        }
        [flag] if flag == "--check" => check_generated_files()?,
        _ => {
            eprintln!(
                "用法: export_registry [--check | --dart|--dart-bodies|--ts-bodies|--rust-bodies|--onchina-rust-bodies|--onchina-ts-bodies <输出文件>]"
            );
            std::process::exit(2);
        }
    }
    Ok(())
}

fn write_generated(output: &str, content: String) -> Result<(), std::io::Error> {
    let path = Path::new(output);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

fn write_section(output: &str, generated: String) -> Result<(), Box<dyn std::error::Error>> {
    let source = fs::read_to_string(output)?;
    let updated = replace_qr_generated_section(&source, &generated)?;
    if updated != source {
        fs::write(output, updated)?;
    }
    Ok(())
}

fn check_generated_files() -> Result<(), Box<dyn std::error::Error>> {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .ok_or("qr-protocol 必须位于 citizenchain/crates/protocol")?;
    let cases = [
        (
            "citizenchain/crates/protocol/lib/model.dart",
            export_registry_dart()?,
        ),
        (
            "citizenwallet/lib/protocol/qr_bodies.g.dart",
            export_qr_bodies_dart()?,
        ),
        (
            "citizenchain/node/frontend/client/qrBodies.g.ts",
            export_qr_bodies_typescript()?,
        ),
    ];
    for (relative, expected) in cases {
        let path = repo_root.join(relative);
        let actual = fs::read_to_string(&path)?;
        if actual != expected {
            return Err(format!("生成产物不是最新版本: {}", path.display()).into());
        }
    }
    for (relative, expected) in [
        ("citizenchain/onchina/platform/qr.rs", export_qr_bodies_rust()?),
        ("citizenchain/onchina/platform/frontend/qr.tsx", export_qr_bodies_typescript()?),
    ] {
        let path = repo_root.join(relative);
        let actual = fs::read_to_string(&path)?;
        if qr_generated_section(&actual)? != expected {
            return Err(format!("生成区段不是最新版本: {}", path.display()).into());
        }
    }
    Ok(())
}
