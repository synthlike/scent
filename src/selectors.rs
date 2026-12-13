use std::{collections::HashMap, fs, path::Path};

use serde::Deserialize;

#[derive(Deserialize, Debug)]
struct SelectorEntry {
    selector: String,
    signature: String,
}

/// Keep all distinct candidates from a sift JSON export in file order.
pub fn read_signatures(path: impl AsRef<Path>) -> Result<HashMap<u32, Vec<String>>, String> {
    let path = path.as_ref();
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let entries: Vec<SelectorEntry> =
        serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut result = HashMap::<u32, Vec<String>>::new();
    for entry in entries {
        let hex = entry.selector.strip_prefix("0x").unwrap_or(&entry.selector);
        if hex.len() != 8
            || !hex.bytes().all(|b| b.is_ascii_hexdigit())
            || entry.signature.trim().is_empty()
        {
            return Err(format!(
                "{}: invalid selector entry for {}",
                path.display(),
                entry.selector
            ));
        }
        let key = u32::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
        let names = result.entry(key).or_default();
        if !names.contains(&entry.signature) {
            names.push(entry.signature);
        }
    }
    Ok(result)
}

/// Compatibility helper for consumers expecting one name per selector.
pub fn load_selectors(path: impl AsRef<Path>) -> HashMap<u32, String> {
    try_load_selectors(path).expect("failed to load selectors")
}

pub fn try_load_selectors(path: impl AsRef<Path>) -> Result<HashMap<u32, String>, String> {
    Ok(read_signatures(path)?
        .into_iter()
        .filter_map(|(id, mut names)| Some((id, names.pop()?)))
        .collect())
}
