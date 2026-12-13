//! Bounded, path-sensitive traversal from a single instruction block.
use crate::{
    blocks::Block,
    parser::Instruction,
    stack::{Stack, Value},
};
use std::collections::{BTreeSet, HashSet};

#[derive(Default, Debug)]
pub struct Coverage {
    pub unresolved_jumps: BTreeSet<usize>,
    pub truncated: bool,
}

/// Visit instructions with their pre-execution stack. Both conditional edges
/// are considered. Distinct return addresses must survive shared subroutines.
/// Pass blocks from control_flow in bytecode order and a block start offset.
pub fn walk(
    graph: &[Block<'_>],
    entry: usize,
    mut visit: impl FnMut(&Instruction, &Stack),
) -> Option<Coverage> {
    let find = |pc| {
        graph
            .binary_search_by_key(&pc, |b| b.instructions[0].offset)
            .ok()
    };
    let mut pending = vec![(find(entry)?, Stack::default())];
    let mut seen = HashSet::new();
    let mut coverage = Coverage::default();
    while let Some((index, mut stack)) = pending.pop() {
        stack.retain_suffix();
        if seen.len() >= 8192 {
            coverage.truncated = true;
            break;
        }
        if !seen.insert((index, stack.clone())) {
            continue;
        }
        let block = &graph[index];
        let mut target = None;
        for inst in block.instructions {
            visit(inst, &stack);
            if matches!(inst.opcode, 0x56 | 0x57) {
                target = match stack.peek(0) {
                    word @ Value::Constant(_) => word
                        .as_usize()
                        .and_then(find)
                        .filter(|&i| graph[i].instructions[0].opcode == 0x5b),
                    _ => {
                        coverage.unresolved_jumps.insert(inst.offset);
                        None
                    }
                };
            }
            stack.step(inst);
        }
        if let Some(i) = target {
            pending.push((i, stack.clone()));
        }
        if let Some(i) = block.fallthrough.and_then(find) {
            pending.push((i, stack));
        }
    }
    Some(coverage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{blocks::control_flow, parser::parse_bytecode};

    #[test]
    fn follows_stack_returns_and_stops_at_unknown_jumps() {
        let code = parse_bytecode(&[
            0x60, 5, 0x60, 7, 0x56, 0x5b, 0x56, 0x5b, 0x5f, 0x54, 0x50, 0x56,
        ]);
        let graph: Vec<_> = control_flow(&code).collect();
        let mut visited = vec![];
        let coverage = walk(&graph, 0, |inst, _| visited.push(inst.offset)).unwrap();
        assert_eq!(visited, [0, 2, 4, 7, 8, 9, 10, 11, 5, 6]);
        assert_eq!(coverage.unresolved_jumps, BTreeSet::from([6]));
        assert!(!coverage.truncated);
        assert!(walk(&graph, 1, |_, _| {}).is_none());
    }
}
