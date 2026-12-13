use crate::parser::{Instruction, opcode_to_name};

fn ends_block(op: u8) -> bool {
    matches!(op, 0x00 | 0x56 | 0x57 | 0xf3 | 0xfd..=0xff) || opcode_to_name(op) == "UNKNOWN"
}

/// Split at jump destinations and after control transfers or halting instructions.
pub fn basic_blocks(mut code: &[Instruction]) -> impl Iterator<Item = &[Instruction]> {
    std::iter::from_fn(move || {
        if code.is_empty() {
            return None;
        }
        let len = code
            .windows(2)
            .position(|pair| pair[1].opcode == 0x5b || ends_block(pair[0].opcode))
            .map_or(code.len(), |i| i + 1);
        let (block, rest) = code.split_at(len);
        code = rest;
        Some(block)
    })
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Target {
    Direct { push: usize, destination: usize },
    Dynamic,
    Invalid,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Jump {
    pub offset: usize,
    pub conditional: bool,
    pub target: Target,
}

/// Outgoing edges use section-relative byte offsets of block starts.
#[derive(Debug)]
pub struct Block<'a> {
    pub instructions: &'a [Instruction],
    pub jump: Option<Jump>,
    pub fallthrough: Option<usize>,
}

fn jump_target(code: &[Instruction], block: &[Instruction]) -> Target {
    let [.., push, _] = block else {
        return Target::Dynamic;
    };
    if !matches!(push.opcode, 0x5f..=0x7f) {
        return Target::Dynamic;
    }
    let Some(destination) = push.data.iter().try_fold(0usize, |n, &byte| {
        n.checked_mul(256)?.checked_add(byte as usize)
    }) else {
        return Target::Invalid;
    };
    match code.binary_search_by_key(&destination, |inst| inst.offset) {
        Ok(i) if code[i].opcode == 0x5b => Target::Direct {
            push: push.offset,
            destination,
        },
        _ => Target::Invalid,
    }
}

/// Iterate over the control flow graph in bytecode order, including unreachable blocks.
pub fn control_flow(code: &[Instruction]) -> impl Iterator<Item = Block<'_>> {
    let mut blocks = basic_blocks(code).peekable();
    std::iter::from_fn(move || {
        let instructions = blocks.next()?;
        let last = instructions.last()?;
        let jump = matches!(last.opcode, 0x56 | 0x57).then(|| Jump {
            offset: last.offset,
            conditional: last.opcode == 0x57,
            target: jump_target(code, instructions),
        });
        let fallthrough = if last.opcode == 0x57 || !ends_block(last.opcode) {
            blocks.peek().map(|next| next[0].offset)
        } else {
            None
        };
        Some(Block {
            instructions,
            jump,
            fallthrough,
        })
    })
}

/// Yield (push offset, destination) for direct jumps within one section.
pub fn static_jumps(code: &[Instruction]) -> impl Iterator<Item = (usize, usize)> + '_ {
    control_flow(code).filter_map(|block| match block.jump?.target {
        Target::Direct { push, destination } => Some((push, destination)),
        _ => None,
    })
}

/// Solidity commonly pushes a continuation and a callee before JUMP.
/// The continuation is a candidate, since the callee may never return.
pub fn internal_call(block: &Block<'_>, next: &Block<'_>) -> Option<(usize, usize, usize)> {
    let jump = block.jump.as_ref()?;
    let Target::Direct { destination, .. } = jump.target else {
        return None;
    };
    let [.., ret, callee, _] = block.instructions else {
        return None;
    };
    let continuation = next.instructions.first()?;
    if jump.conditional
        || continuation.opcode != 0x5b
        || continuation.offset != jump.offset + 1
        || destination == continuation.offset
        || !matches!(ret.opcode, 0x5f..=0x7f)
    {
        return None;
    }
    let mut stack = crate::stack::Stack::default();
    stack.step(ret);
    stack.step(callee);
    (stack.peek(1).as_usize()? == continuation.offset).then_some((
        ret.offset,
        continuation.offset,
        destination,
    ))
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

    #[test]
    fn branches_and_fallthrough_use_byte_offsets() {
        let code = parse_bytecode(&[0x60, 4, 0x57, 0x50, 0x5b, 0x56, 0x00, 0x5b]);
        let graph: Vec<_> = control_flow(&code).collect();
        assert_eq!(
            graph[0].jump,
            Some(Jump {
                offset: 2,
                conditional: true,
                target: Target::Direct {
                    push: 0,
                    destination: 4
                }
            })
        );
        assert_eq!(graph[0].fallthrough, Some(3));
        assert_eq!(graph[1].fallthrough, Some(4));
        assert_eq!(
            graph[2].jump,
            Some(Jump {
                offset: 5,
                conditional: false,
                target: Target::Dynamic
            })
        );
        assert!(graph[2..].iter().all(|block| block.fallthrough.is_none()));
    }

    #[test]
    fn invalid_conditional_target_keeps_false_branch() {
        let code = parse_bytecode(&[0x60, 1, 0x57, 0x57]);
        let mut graph = control_flow(&code);
        let first = graph.next().unwrap();
        assert_eq!(first.jump.unwrap().target, Target::Invalid);
        assert_eq!(first.fallthrough, Some(3));
        let last = graph.next().unwrap();
        assert_eq!(last.jump.unwrap().target, Target::Dynamic);
        assert_eq!(last.fallthrough, None);
    }
}
