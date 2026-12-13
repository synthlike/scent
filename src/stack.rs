use crate::parser::Instruction;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Unknown,
    Constant([u8; 32]),
    CalldataSize,
    CalldataWordZero,
    Selector,
    SelectorEquals(u32),
    CallValue,
}

impl Value {
    pub fn constant(bytes: &[u8]) -> Self {
        let mut word = [0; 32];
        if bytes.len() > word.len() {
            return Self::Unknown;
        }
        word[32 - bytes.len()..].copy_from_slice(bytes);
        Self::Constant(word)
    }

    pub fn as_usize(self) -> Option<usize> {
        let Self::Constant(word) = self else {
            return None;
        };
        word.into_iter()
            .try_fold(0usize, |n, b| n.checked_mul(256)?.checked_add(b as usize))
    }
}

/// Known suffix of the stack. Values below it are unknown at block entry.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Stack(Vec<Value>);

impl Stack {
    /// Bound memory per block while retaining all DUP and SWAP operands.
    pub(crate) fn retain_suffix(&mut self) {
        const LIMIT: usize = 32;
        if self.0.len() > LIMIT {
            self.0 = self.0.split_off(self.0.len() - LIMIT);
        }
    }

    /// Merge known suffixes from the top. A join can only discard facts.
    pub(crate) fn merge(&mut self, incoming: &Self) -> bool {
        let drop_count = self.0.len().saturating_sub(incoming.0.len());
        self.0.drain(..drop_count);
        let mut changed = drop_count != 0;
        for (slot, other) in self.0.iter_mut().rev().zip(incoming.0.iter().rev()) {
            if *slot != Value::Unknown && slot != other {
                *slot = Value::Unknown;
                changed = true;
            }
        }
        changed
    }

    pub fn peek(&self, depth: usize) -> Value {
        self.0
            .iter()
            .rev()
            .nth(depth)
            .copied()
            .unwrap_or(Value::Unknown)
    }

    fn pop(&mut self) -> Value {
        self.0.pop().unwrap_or(Value::Unknown)
    }

    pub fn step(&mut self, inst: &Instruction) {
        use Value::*;
        let op = inst.opcode;
        let result = match op {
            0x5f..=0x7f if inst.data.len() == usize::from(op - 0x5f) => Value::constant(&inst.data),
            0x80..=0x8f => self.peek((op - 0x80) as usize),
            0x90..=0x9f => {
                let depth = (op - 0x8f) as usize;
                if self.0.len() <= depth {
                    let missing = depth + 1 - self.0.len();
                    self.0.resize(depth + 1, Unknown);
                    self.0.rotate_right(missing);
                }
                let top = self.0.len() - 1;
                self.0.swap(top, top - depth);
                return;
            }
            0x5b => return,
            0x50 | 0x56 => {
                self.pop();
                return;
            }
            0x57 => {
                self.pop();
                self.pop();
                return;
            }
            0x35 => match self.pop().as_usize() {
                Some(0) => CalldataWordZero,
                _ => Unknown,
            },
            0x1c => match (self.pop().as_usize(), self.pop()) {
                (Some(224), CalldataWordZero) => Selector,
                _ => Unknown,
            },
            0x34 => CallValue,
            0x36 => CalldataSize,
            0x01 | 0x03 | 0x10 | 0x11 | 0x14 | 0x16..=0x18 => binary(op, self.pop(), self.pop()),
            0x15 | 0x19 => match self.pop() {
                Constant(a) if op == 0x15 => Value::constant(&[(a == [0; 32]) as u8]),
                Constant(a) => Constant(a.map(|b| !b)),
                _ => Unknown,
            },
            // Preserve deeper values (including return PCs) even when
            // the result of an instruction cannot be evaluated.
            0x02 | 0x04..=0x07 | 0x0a..=0x0b | 0x12..=0x13 | 0x1a..=0x1b | 0x1d | 0x20 => {
                self.pop();
                self.pop();
                Unknown
            }
            0x30 | 0x32..=0x33 | 0x38 | 0x3a | 0x3d | 0x41..=0x48 | 0x4a | 0x58..=0x5a => Unknown,
            0x31 | 0x3b | 0x3f | 0x40 | 0x49 | 0x51 | 0x54 | 0x5c => {
                self.pop();
                Unknown
            }
            0x52 | 0x53 | 0x55 | 0x5d => {
                self.pop();
                self.pop();
                return;
            }
            _ => {
                self.0.clear();
                return;
            }
        };
        if self.0.len() == 1024 {
            self.0.clear();
        }
        self.0.push(result);
    }
}

fn binary(op: u8, top: Value, next: Value) -> Value {
    if op == 0x14 && (top == Value::Selector || next == Value::Selector) {
        let other = if top == Value::Selector { next } else { top };
        return other
            .as_usize()
            .and_then(|n| u32::try_from(n).ok())
            .map(Value::SelectorEquals)
            .unwrap_or(Value::Unknown);
    }
    let (Value::Constant(a), Value::Constant(b)) = (top, next) else {
        return Value::Unknown;
    };
    if matches!(op, 0x10 | 0x11 | 0x14) {
        let test = match op {
            0x10 => a < b,
            0x11 => a > b,
            _ => a == b,
        };
        return Value::constant(&[test as u8]);
    }
    // Big-endian words wrap modulo 2^256. Subtract via two's complement.
    let mut carry = u16::from(op == 0x03);
    let mut out = [0; 32];
    for i in (0..32).rev() {
        out[i] = match op {
            0x16 => a[i] & b[i],
            0x17 => a[i] | b[i],
            0x18 => a[i] ^ b[i],
            _ => {
                let rhs = if op == 0x03 { !b[i] } else { b[i] };
                let sum = a[i] as u16 + rhs as u16 + carry;
                carry = sum >> 8;
                sum as u8
            }
        };
    }
    Value::Constant(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn evaluate(code: &str) -> Value {
        let mut stack = Stack::default();
        for inst in crate::parser::parse_bytecode(&hex::decode(code).unwrap()) {
            stack.step(&inst);
        }
        stack.peek(0)
    }

    #[test]
    fn arithmetic_wraps_at_256_bits() {
        assert_eq!(evaluate("60015f03"), Value::Constant([255; 32]));
        assert_eq!(evaluate("5f19600101"), Value::Constant([0; 32]));
        assert_eq!(evaluate("60ff600101").as_usize(), Some(256));
        assert_eq!(evaluate("6002600110").as_usize(), Some(1));
        assert_eq!(evaluate("60fe600f16").as_usize(), Some(14));
    }

    #[test]
    fn stack_operations_preserve_known_values() {
        assert_eq!(evaluate("3436819050"), Value::CallValue);
        assert_eq!(evaluate("369090"), Value::CalldataSize);
        assert_eq!(evaluate("3481"), Value::Unknown);
        assert_eq!(evaluate("600151"), Value::Unknown);
        assert_eq!(evaluate("61ff"), Value::Unknown);
    }
}
