#[path = "../pack.rs"]
mod pack;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args
        .first()
        .is_some_and(|argument| argument == "--help" || argument == "-h")
    {
        usage();
        return ExitCode::SUCCESS;
    }
    if args.is_empty() || args.len() > 2 {
        usage();
        return ExitCode::FAILURE;
    }
    let input = PathBuf::from(&args[0]);
    let output = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| input.parent().unwrap_or(&input).join("game.dat"));
    match pack::write(&input, &output) {
        Ok(count) => {
            println!("已打包 {count} 个文件：{}", output.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("打包失败：{} ({error})", input.display());
            ExitCode::FAILURE
        }
    }
}

fn usage() {
    println!("用法: scrpack <TurboWarp 导出文件夹 | 单文件 HTML> [输出文件]");
    println!("默认在输入旁生成 game.dat；ZIP 请先解压，SB3 请先用 TurboWarp 打包器导出。");
}
