use std::path::PathBuf;

use clap::Parser;
use scent::{input::read_hex, loader::Program, selectors::try_load_selectors, view::View};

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

fn run(cli: Cli) -> Result<(), String> {
    let bytes = read_hex(cli.path.as_deref())?;
    let program = Program::load(&bytes, cli.raw, cli.runtime);
    let decorated = cli.decorated || cli.selectors.is_some();
    let selectors = cli
        .selectors
        .map(try_load_selectors)
        .transpose()?
        .unwrap_or_default();
    print!("{}", View::from_program(&program, decorated, selectors));
    Ok(())
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
