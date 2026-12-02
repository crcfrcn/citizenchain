// 公共资源导出入口，不裁剪、转换或生成其它链规。 / Public verbatim export of complete chain specifications.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("export") {
        return Err("用法：chains export <directory>".into());
    }
    let directory = args.next().ok_or("缺少交付目录")?;
    if args.next().is_some() {
        return Err("存在多余参数".into());
    }
    chains::export(std::path::Path::new(&directory))
}
