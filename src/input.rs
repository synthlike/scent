use std::{
    fs,
    io::{self, Read},
    path::Path,
};

/// Read a hex string from a file, or stdin for "-" and omitted paths.
pub fn read_hex(path: Option<&Path>) -> Result<Vec<u8>, String> {
    let content = match path {
        Some(p) if p != Path::new("-") => {
            fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?
        }
        _ => {
            let mut s = String::new();
            io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| format!("stdin: {e}"))?;
            s
        }
    };
    let hex = content.trim();
    hex::decode(hex.strip_prefix("0x").unwrap_or(hex))
        .map_err(|e| format!("failed to parse hex: {e}"))
}
