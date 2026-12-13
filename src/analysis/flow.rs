use crate::{
    blocks::{Block, Target},
    stack::Stack,
};
use std::collections::VecDeque;

/// Compute stable inputs before emitting annotations, so later paths can
/// invalidate an earlier observation. Dynamic jump edges are not modeled.
pub(super) fn entry_stacks(graph: &[Block<'_>]) -> Vec<Stack> {
    let mut states: Vec<Option<Stack>> = vec![None; graph.len()];
    let mut queue = VecDeque::new();
    let mut queued = vec![false; graph.len()];
    let edges: Vec<_> = graph
        .iter()
        .enumerate()
        .map(|(i, block)| {
            let target = match block.jump.as_ref().map(|jump| jump.target) {
                Some(Target::Direct { destination, .. }) => graph
                    .binary_search_by_key(&destination, |b| b.instructions[0].offset)
                    .ok(),
                _ => None,
            };
            [block.fallthrough.map(|_| i + 1), target]
        })
        .collect();

    // Disassemble disconnected code too, starting with an unknown stack.
    for root in 0..graph.len() {
        if states[root].is_some() {
            continue;
        }
        states[root] = Some(Stack::default());
        queue.push_back(root);
        while let Some(i) = queue.pop_front() {
            queued[i] = false;
            let mut out = states[i].clone().unwrap();
            for inst in graph[i].instructions {
                out.step(inst);
            }
            out.retain_suffix();
            for &next in edges[i].iter().flatten() {
                let changed = match &mut states[next] {
                    Some(input) => input.merge(&out),
                    slot @ None => {
                        *slot = Some(out.clone());
                        true
                    }
                };
                if changed && !queued[next] {
                    queue.push_back(next);
                    queued[next] = true;
                }
            }
        }
    }
    states.into_iter().map(Option::unwrap).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{blocks::control_flow, parser::parse_bytecode, stack::Value};

    fn inputs(code: &str) -> Vec<Stack> {
        let code = parse_bytecode(&hex::decode(code).unwrap());
        entry_stacks(&control_flow(&code).collect::<Vec<_>>())
    }

    #[test]
    fn loop_invalidates_a_changed_value() {
        // Start with zero, increment, and jump back to the addition block.
        let states = inputs("5f5b600101600156");
        assert_eq!(states[1].peek(0), Value::Unknown);
    }

    #[test]
    fn different_heights_preserve_only_the_common_top() {
        let states = inputs("3436600857505f345b00");
        assert_eq!(states[2].peek(0), Value::CallValue);
        assert_eq!(states[2].peek(1), Value::Unknown);
    }
}
