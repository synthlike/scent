use crate::parser::{Instruction, opcode_to_name};

/// Split at jump destinations and after control transfers or halting instructions.
pub fn basic_blocks(mut code: &[Instruction]) -> impl Iterator<Item = &[Instruction]> {
    std::iter::from_fn(move || {
        if code.is_empty() {
            return None;
        }
        let len = code
            .windows(2)
            .position(|pair| {
                let op = pair[0].opcode;
                pair[1].opcode == 0x5b
                    || matches!(op, 0x00 | 0x56 | 0x57 | 0xf3 | 0xfd..=0xff)
                    || opcode_to_name(op) == "UNKNOWN"
            })
            .map_or(code.len(), |i| i + 1);
        let (block, rest) = code.split_at(len);
        code = rest;
        Some(block)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_bytecode;

    #[test]
    fn splits_only_at_instruction_boundaries() {
        let code = parse_bytecode(&[
            0x60, 0x5b, 0x57, 0x50, 0x5b, 0x5b, 0x56, 0x00, 0xfd, 0xf3, 0xff, 0xfe,
        ]);
        let starts: Vec<_> = basic_blocks(&code).map(|b| b[0].offset).collect();
        assert_eq!(starts, [0, 3, 4, 5, 7, 8, 9, 10, 11]);
        assert_eq!(basic_blocks(&[]).count(), 0);
    }
}
