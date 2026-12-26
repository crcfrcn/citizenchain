//! 按显示环境和命令行选择桌面应用、服务器节点或子命令。 / Select desktop applications, server nodes or subcommands according to the display environment and command line.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// 测试断言失败必须立即终止；保留带上下文的 unwrap/expect，生产构建不受此豁免影响。 / Test assertions failure must be terminated immediately; keep unwrap/expect with context, and the production construction is not affected by this exemption.
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]
#![warn(missing_docs)]

fn main() {
    // 有子命令（build-spec、purge-chain 等）→ CLI 工具模式 / Sub-commands (build-spec, purge-chain, etc.) → CLI tool mode
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|value| value == "install-module") {
        let result = match args.as_slice() {
            [_, _, id, source] => nodecontrol::module::install_local(
                id, std::path::Path::new(source), genesis::core_const::CHAIN_ID,
            ),
            _ => Err("用法：citizenchain install-module <模块 ID> <候选包目录>".into()),
        };
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let has_subcommand = args.len() > 1 && !args[1].starts_with('-');
    if has_subcommand {
        if let Err(e) = node::command::run() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }

    // 调试用逃生口：CITIZENCHAIN_HEADLESS=1 强制无头模式（绕过 GUI）， / DEBUGGING ESCAPE: CITIZENCHAIN_HEADLESS=1 FORCE HEADLESS MODE (BYPASS GUI),
    // 用来在另一个端口/数据目录跑诊断节点，不影响桌面 GUI 实例。 / It is used to run the diagnostic node in another port/data directory without affecting the desktop GUI instance.
    if std::env::var("CITIZENCHAIN_HEADLESS").is_ok() {
        eprintln!("CITIZENCHAIN_HEADLESS 已设置，以无头模式运行节点...");
        if let Err(e) = node::command::run() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }

    // 检测是否有显示环境（Linux 看 DISPLAY/WAYLAND_DISPLAY，macOS/Windows 始终有） / Detect whether there is a display environment (Linux see DISPLAY/WAYLAND_DISPLAY, macOS/Windows always has it)
    if has_display() {
        // 有显示器 → 桌面窗口 + 内嵌节点 / There is a monitor → desktop window + embedded node
        node::desktop::run_desktop();
    } else {
        // 无显示器（服务器）→ 直接运行节点 / No monitor (server) → Direct running node
        eprintln!("未检测到显示环境，以无窗口模式运行节点...");
        if let Err(e) = node::command::run() {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}

/// 检测当前环境是否有显示器。 / Detect whether there is a monitor in the current environment.
fn has_display() -> bool {
    if cfg!(target_os = "macos") || cfg!(target_os = "windows") {
        return true;
    }
    // Linux：检查 DISPLAY 或 WAYLAND_DISPLAY / Linux: Check DISPLAY or WAYLAND_DISPLAY
    std::env::var("DISPLAY").is_ok() || std::env::var("WAYLAND_DISPLAY").is_ok()
}
