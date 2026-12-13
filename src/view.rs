use std::{collections::HashMap, fmt};

use crate::{
    blocks::{Target, control_flow, internal_call},
    loader::Program,
    loader::SectionKind,
    parser::Instruction,
    stack::{Stack, Value},
};

pub struct View {
    pub lines: Vec<Line>,
}

pub struct Line {
    pub offset: usize,
    pub kind: LineKind,
    pub comment: Option<String>,
}

pub enum LineKind {
    Label(String), // for ".runtime", "label_0011:", etc.
    Instruction(Instruction),
    HexDump(Vec<u8>), // for metadata or unknown blobs
    Blank,            // spacing
}

impl View {
    pub fn from_program(
        program: &Program,
        decorated: bool,
        selectors: HashMap<u32, String>,
    ) -> Self {
        let mut lines = Vec::new();

        for section in &program.sections {
            match section.kind {
                SectionKind::Init => {
                    lines.push(Line {
                        offset: section.start_pc,
                        kind: LineKind::Label(".init".to_string()),
                        comment: None,
                    });
                }
                SectionKind::Runtime => {
                    lines.push(Line {
                        offset: section.start_pc,
                        kind: LineKind::Label(".runtime".to_string()),
                        comment: None,
                    });
                }
                SectionKind::Metadata => {
                    lines.push(Line {
                        offset: section.start_pc,
                        kind: LineKind::Label(".metadata".to_string()),
                        comment: None,
                    });
                }
                SectionKind::Raw => {} // fallthrough
            }

            if let Some(instructions) = &section.instructions {
                let mut labels = HashMap::new();
                let mut references = HashMap::new();
                if matches!(section.kind, SectionKind::Runtime) {
                    for entry in &program.entrypoints {
                        let value = u32::from_be_bytes(entry.selector);
                        let signature = decorated.then(|| selectors.get(&value).cloned()).flatten();
                        labels
                            .entry(entry.offset)
                            .or_insert((format!("0x{value:08x}"), signature));
                    }
                }
                let mut starts = Vec::new();
                let mut incoming = HashMap::<usize, Vec<String>>::new();
                if decorated && !matches!(section.kind, SectionKind::Raw) {
                    let graph: Vec<_> = control_flow(instructions).collect();
                    let mut calls = HashMap::new();
                    for pair in graph.windows(2) {
                        if let Some((push, ret, target)) = internal_call(&pair[0], &pair[1]) {
                            let Ok(index) =
                                graph.binary_search_by_key(&target, |b| b.instructions[0].offset)
                            else {
                                continue;
                            };
                            if graph[index].jump.is_none() && graph[index].fallthrough.is_none() {
                                continue;
                            }
                            labels
                                .entry(target)
                                .or_insert_with(|| (format!("sub_{target:04x}"), None));
                            calls.insert(pair[0].instructions.last().unwrap().offset, (push, ret));
                        }
                    }
                    let mut stack = Stack::default();
                    for (i, block) in graph.into_iter().enumerate() {
                        // Only carry values through unambiguous fallthroughs.
                        if block.instructions[0].opcode == 0x5b {
                            stack = Stack::default();
                        }
                        for inst in block.instructions {
                            stack.step(inst);
                            if let Some(note) = selector_note(inst, stack.peek(0), &selectors) {
                                references.insert(inst.offset, note);
                            }
                        }
                        if block.fallthrough.is_none() {
                            stack = Stack::default();
                        }
                        if i > 0 {
                            starts.push(block.instructions[0].offset);
                        }
                        let Some(jump) = block.jump else { continue };
                        let Target::Direct {
                            push: source,
                            destination: target,
                        } = jump.target
                        else {
                            continue;
                        };
                        let (name, _) = labels
                            .entry(target)
                            .or_insert_with(|| (format!("loc_{target:04x}"), None));
                        incoming
                            .entry(target)
                            .or_default()
                            .push(format!("{:04x}", jump.offset));
                        if let Some((push, ret)) = calls.get(&jump.offset) {
                            references.insert(source, format!("call → {name}"));
                            let note = format!("returns from {name}");
                            let (label, _) = labels
                                .entry(*ret)
                                .or_insert_with(|| (format!("loc_{ret:04x}"), Some(note)));
                            references.insert(*push, format!("return → {label}"));
                        } else {
                            references.insert(source, format!("→ {name}"));
                        }
                    }
                }

                let mut starts = starts.into_iter().peekable();
                for instruction in instructions {
                    if starts.next_if_eq(&instruction.offset).is_some() {
                        lines.push(Line {
                            offset: section.start_pc + instruction.offset,
                            kind: LineKind::Blank,
                            comment: None,
                        });
                    }
                    let comment = if decorated {
                        references
                            .remove(&instruction.offset)
                            .or_else(|| decorate_push_data(&instruction.data, &selectors))
                    } else {
                        None
                    };

                    if instruction.opcode == 0x5b {
                        if let Some((name, signature)) = labels.remove(&instruction.offset) {
                            let comment = match (signature, incoming.remove(&instruction.offset)) {
                                (Some(signature), Some(sources)) => {
                                    Some(format!("{signature} | from {}", sources.join(", ")))
                                }
                                (None, Some(sources)) => {
                                    Some(format!("from {}", sources.join(", ")))
                                }
                                (signature, None) => signature,
                            };
                            lines.push(Line {
                                offset: section.start_pc + instruction.offset,
                                kind: LineKind::Label(name),
                                comment,
                            });
                        }
                    }

                    lines.push(Line {
                        offset: section.start_pc + instruction.offset,
                        kind: LineKind::Instruction(instruction.clone()),
                        comment,
                    });
                }
            } else {
                lines.push(Line {
                    offset: 0,
                    kind: LineKind::HexDump(section.raw_bytes.to_vec()),
                    comment: None,
                });
            }
        }

        Self { lines }
    }
}

fn selector_note(
    inst: &Instruction,
    value: Value,
    selectors: &HashMap<u32, String>,
) -> Option<String> {
    match (inst.opcode, value) {
        (0x1c, Value::Selector) => Some("msg.sig".into()),
        (0x14, Value::SelectorEquals(id)) => {
            let name = selectors.get(&id).map_or_else(
                || format!("0x{id:08x}"),
                |signature| {
                    let name = signature
                        .split_once('(')
                        .map_or(signature.as_str(), |(name, _)| name);
                    format!("{name}.selector")
                },
            );
            Some(format!("msg.sig == {name}"))
        }
        _ => None,
    }
}

fn decorate_push_data(data: &[u8], selectors: &HashMap<u32, String>) -> Option<String> {
    if data.is_empty() {
        return None;
    }

    // don't interpret single byte
    if data.len() == 1 {
        return None;
    }

    // XXX: too many false positives, offsets are parsed as numbers
    // // if data starts with 0x00/0x01 it's likely a number, zeros imply padding.
    // if data[0] == 0x00 || data[0] == 0x01 {
    //     // unless it's too big, then it's probably an address?
    //     if data.len() < 16 {
    //         let val = bytes_to_u128(data);
    //         return Some(format!("{}", val));
    //     }
    // }

    // check for known function selectors
    if data.len() == 4 {
        let val = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);

        if let Some(selector) = selectors.get(&val) {
            return Some(format!("{}", selector));
        }
    }

    // if data is longer than two bytes and is purely printable characters we assume it's string
    if data.len() > 2 && data.iter().all(|&b| b >= 0x20 && b <= 0x7e) {
        let text = str::from_utf8(data).unwrap_or("");
        return Some(format!("{:?}", text));
    }

    return None;
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if matches!(self.kind, LineKind::Blank) {
            return Ok(());
        }
        if let LineKind::Label(name) = &self.kind {
            write!(f, "{}:", name)?;

            if let Some(comment) = &self.comment {
                write!(f, " ; {}", comment)?;
            }

            return Ok(());
        }

        write!(f, "  {:04x}: ", self.offset)?; // padded with two spaces

        let content = match &self.kind {
            LineKind::Instruction(instruction) => format!("{}", instruction),
            LineKind::HexDump(bytes) => hex::encode(bytes),
            LineKind::Blank | LineKind::Label(_) => unreachable!(),
        };

        write!(f, "{:<20}", content)?;

        if let Some(comment) = &self.comment {
            write!(f, "; {}", comment)?;
        }

        Ok(())
    }
}

impl fmt::Display for View {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for line in &self.lines {
            writeln!(f, "{}", line)?;
        }
        Ok(())
    }
}
