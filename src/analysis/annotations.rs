use crate::{
    blocks::{Block, Target, control_flow, internal_call},
    parser::Instruction,
    stack::{Stack, Value},
};

#[derive(Debug, PartialEq, Eq)]
pub struct Continuation {
    pub push: usize,
    pub destination: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DirectJump {
    pub offset: usize,
    pub push: usize,
    pub destination: usize,
    pub continuation: Option<Continuation>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Expression {
    Selector,
    SelectorEquals(u32),
}

/// Section-relative facts in bytecode order, independent of symbol names.
#[derive(Default, Debug)]
pub struct Annotations {
    pub block_starts: Vec<usize>,
    pub jumps: Vec<DirectJump>,
    pub expressions: Vec<(usize, Expression)>,
}

fn continuation(graph: &[Block<'_>], index: usize) -> Option<Continuation> {
    let (push, destination, target) = internal_call(&graph[index], graph.get(index + 1)?)?;
    let callee = graph
        .binary_search_by_key(&target, |b| b.instructions[0].offset)
        .ok()?;
    let entry = &graph[callee];
    (entry.jump.is_some() || entry.fallthrough.is_some())
        .then_some(Continuation { push, destination })
}

impl Annotations {
    pub fn analyze(code: &[Instruction]) -> Self {
        let graph: Vec<_> = control_flow(code).collect();
        let mut facts = Self::default();
        let mut stack = Stack::default();
        for (index, block) in graph.iter().enumerate() {
            facts.block_starts.push(block.instructions[0].offset);
            if block.instructions[0].opcode == 0x5b {
                stack = Stack::default();
            }
            for inst in block.instructions {
                stack.step(inst);
                let expr = match (inst.opcode, stack.peek(0)) {
                    (0x1c, Value::Selector) => Expression::Selector,
                    (0x14, Value::SelectorEquals(id)) => Expression::SelectorEquals(id),
                    _ => continue,
                };
                facts.expressions.push((inst.offset, expr));
            }
            if block.fallthrough.is_none() {
                stack = Stack::default();
            }
            let Some(jump) = &block.jump else { continue };
            let Target::Direct { push, destination } = jump.target else {
                continue;
            };
            facts.jumps.push(DirectJump {
                offset: jump.offset,
                push,
                destination,
                continuation: continuation(&graph, index),
            });
        }
        facts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_bytecode;

    #[test]
    fn describe_calls_without_rendering_labels() {
        let facts = Annotations::analyze(&parse_bytecode(&[
            0x60, 5, 0x60, 7, 0x56, 0x5b, 0, 0x5b, 0x56,
        ]));
        assert_eq!(facts.block_starts, [0, 5, 7]);
        assert_eq!(
            facts.jumps,
            [DirectJump {
                offset: 4,
                push: 2,
                destination: 7,
                continuation: Some(Continuation {
                    push: 0,
                    destination: 5
                })
            }]
        );
    }
}
