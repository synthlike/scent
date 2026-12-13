use std::{fs, io, io::Read, path::PathBuf};

use clap::Parser;
use scent::{loader::Program, selectors::load_selectors, view::View};

#[derive(Parser)]
#[command(version, about = "Disassemble hex-encoded EVM bytecode")]
struct Cli {
    /// Hex file to read (omit or use - for stdin)
    #[arg(value_name = "PATH")]
    path: Option<PathBuf>,

    /// Skip section detection and control flow analysis
    #[arg(long)]
    raw: bool,

    /// Treat input as runtime code and still detect metadata
    #[arg(long)]
    runtime: bool,

    /// Annotate jumps, selector checks and printable PUSH data
    #[arg(long)]
    decorated: bool,

    /// Selectors list as JSON (implies --decorated)
    #[arg(long)]
    selectors: Option<PathBuf>,
}

fn read_hex_file(path: &PathBuf) -> Result<Vec<u8>, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {}", path.display(), e))?;

    let content = content.trim().strip_prefix("0x").unwrap_or(content.trim());

    hex::decode(content).map_err(|e| format!("failed to parse hex: {}", e))
}

fn read_hex_stdin() -> Result<Vec<u8>, String> {
    let mut buffer = String::new();
    io::stdin()
        .read_to_string(&mut buffer)
        .map_err(|e| format!("failed to read stdin: {}", e))?;

    let content = buffer.trim().strip_prefix("0x").unwrap_or(buffer.trim());
    hex::decode(content).map_err(|e| format!("failed to parse hex: {}", e))
}

fn main() {
    let cli = Cli::parse();

    let bytes = match &cli.path {
        Some(path) if path.to_str() == Some("-") => read_hex_stdin(),
        Some(path) => read_hex_file(path),
        None => read_hex_stdin(),
    }
    .unwrap_or_else(|e| {
        eprintln!("{}", e);
        std::process::exit(1);
    });

    let program = Program::load(&bytes, cli.raw, cli.runtime);
    let decorated = cli.decorated || cli.selectors.is_some();
    let selectors = cli
        .selectors
        .map(|path| load_selectors(path))
        .unwrap_or_default();
    let view = View::from_program(&program, decorated, selectors);
    print!("{}", view);
}
