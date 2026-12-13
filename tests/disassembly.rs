use scent::{loader::Program, view::View};

fn render(code: &str, raw: bool) -> String {
    let program = Program::load(&hex::decode(code).unwrap(), raw, false);
    View::from_program(&program, false, Default::default())
        .to_string()
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn sections_and_raw_output() {
    assert_eq!(
        render("f3fe600100a2640002", false),
        ".init:\n  0000: f3 RETURN\n  0001: fe INVALID\n.runtime:\n  0000: 60 PUSH1 0x01\n  0002: 00 STOP\n.metadata:\n  0000: a2640002"
    );
    assert_eq!(
        render("6003565b00", true),
        "  0000: 60 PUSH1 0x03\n  0002: 56 JUMP\n  0003: 5b JUMPDEST\n  0004: 00 STOP"
    );
}

#[test]
fn short_inputs_without_metadata() {
    assert_eq!(render("", false), "");
    assert_eq!(render("61ff", false), ".runtime:\n  0000: 61 PUSH2 0xff");
}
