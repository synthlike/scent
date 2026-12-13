# scent

An EVM disassembler and Rust library for bytecode analysis. Give it hex bytecode and get a listing with byte offsets, opcodes and operands. Add `--decorated` to follow jumps, spot internal calls and read function selector checks.

```sh
echo 0x5f3560e01c80638381f58a14601057005b00 | scent --decorated
```

```text
.runtime:
  0000: 5f PUSH0
  0001: 35 CALLDATALOAD
  0002: 60 PUSH1 0xe0
  0004: 1c SHR              ; msg.sig
  0005: 80 DUP1
  0006: 63 PUSH4 0x8381f58a
  000b: 14 EQ               ; msg.sig == 0x8381f58a
  000c: 60 PUSH1 0x10       ; → 0x8381f58a
  000e: 57 JUMPI

  000f: 00 STOP

0x8381f58a: ; from 000e
  0010: 5b JUMPDEST
  0011: 00 STOP
```

The comparison at `000b` checks the first four bytes of calldata. On a match, `JUMPI` at `000e` branches to `0010`. The label uses the selector as its name and lists the incoming jump under `from`.

## Install

With [Rust and Cargo](https://rustup.rs/) installed, build from the repository root.

```sh
git clone --branch v0.4.0 https://github.com/synthlike/scent.git
cd scent
cargo install --locked --path .
scent --version
```

To run without installing, use `cargo run --locked -- --decorated assets/counter.bin`.

## Usage

```sh
scent assets/counter.bin
scent --decorated assets/counter.bin
cast code "$ADDRESS" --rpc-url "$RPC_URL" | scent --runtime --decorated
echo 0x6003565b00 | scent --raw -
```

Input is a single hex string with an optional `0x` prefix. Omit the path or pass `-` to read stdin. Surrounding whitespace is ignored.

| Option | Effect |
| --- | --- |
| Default | Detect Solidity sections and label recognized function entry points. |
| `--runtime` | Skip the init split for deployed bytecode. Still detect trailing metadata. |
| `--raw` | Decode the entire input as instructions, skipping section and control flow analysis. |
| `--decorated` | Separate basic blocks and annotate jumps, selector checks and printable PUSH data. |
| `--selectors PATH` | Load signatures from JSON and enable `--decorated`. |

Offsets are hexadecimal and restart at zero in each section. The loader looks for `RETURN INVALID` (`f3fe`) between `.init` and `.runtime`, then displays recognized `.metadata` as hex. These byte patterns can also occur in data. Use `--raw` to inspect the original offsets if a split looks wrong.

## Function signatures

Use a JSON export from [sift](https://github.com/synthlike/sift) or create a file named `counter-selectors.json` for the bundled Counter contract.

```json
[
  { "selector": "0x3fb5c1cb", "signature": "setNumber(uint256)" },
  { "selector": "0x8381f58a", "signature": "number()" },
  { "selector": "0xd09de08a", "signature": "increment()" }
]
```

```sh
scent --selectors counter-selectors.json assets/counter.bin
```

The listing shows the signature at the selector and the function name at the comparison.

```text
  0029: 80 DUP1
  002a: 63 PUSH4 0x8381f58a ; number()
  002f: 14 EQ               ; msg.sig == number.selector
  0030: 61 PUSH2 0x005f     ; → 0x8381f58a
  0033: 57 JUMPI
```

## Reading internal calls

```text
  0060: 61 PUSH2 0x0067     ; return → loc_0067
  0063: 61 PUSH2 0x0090     ; call → sub_0090
  0066: 56 JUMP

loc_0067: ; returns from sub_0090
  0067: 5b JUMPDEST
```

Here the first PUSH points to the instruction immediately after the jump. The second points to a different `JUMPDEST`. This is a common Solidity internal call pattern. The return label is a prediction, and the callee may never return.

Direct jump references require a PUSH immediately before `JUMP` or `JUMPI` and a valid `JUMPDEST` in the same section. The text view leaves dynamic targets unresolved. The analysis tracks up to 32 stack values across direct jumps and fallthroughs. At a join it keeps only values that agree across known incoming paths.

## Rust library

Add the tagged release to your `Cargo.toml`.

```toml
[dependencies]
scent = { git = "https://github.com/synthlike/scent.git", tag = "v0.4.0" }
```

The example below follows control flow from offset zero and inspects the stack immediately before each SLOAD. The bytecode pushes slot 7, reads it and stops.

```rust
use scent::{analysis::walk::walk, blocks::control_flow, parser::parse_bytecode};

fn main() {
    let code = parse_bytecode(&[0x60, 0x07, 0x54, 0x00]);
    let graph: Vec<_> = control_flow(&code).collect();
    let coverage = walk(&graph, 0, |inst, stack| {
        if inst.opcode == 0x54 {
            println!("SLOAD at {:#x}, slot {:?}", inst.offset, stack.peek(0).as_usize());
        }
    }).expect("entry must be a block start");

    assert!(coverage.unresolved_jumps.is_empty());
    assert!(!coverage.truncated);
}
```

The walker explores both conditional branches and follows computed jump destinations when the stack provides a constant. It retains the top 32 values between blocks and stops after 8,192 distinct block and stack combinations. Check `unresolved_jumps` and `truncated` before interpreting the results. A slot can be wider than `usize`. Use `stack::Value::Constant` to access all 32 bytes.

## Related tools

- [sift](https://github.com/synthlike/sift) extracts candidate signatures from Solidity. Use `sift --json Contract.sol` to generate input for `--selectors`.
- [skim](https://github.com/synthlike/skim) uses the Rust library to group storage reads and writes by function entrypoint.

## Development

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
```

## License

[MIT](LICENSE)
