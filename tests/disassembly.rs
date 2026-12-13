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

fn decorated(code: &str, raw: bool) -> String {
    let program = Program::load(&hex::decode(code).unwrap(), raw, false);
    View::from_program(&program, true, [(0x11223344, "foo()".into())].into()).to_string()
}

#[test]
fn direct_jumps_share_labels_and_respect_sections() {
    let output = decorated("6003575b5f56f3fe6311223344146009575b00", false);
    assert!(output.contains("→ loc_0003\n"));
    assert!(output.contains("loc_0003: ; from 0002\n  0003: 5b JUMPDEST"));
    assert!(output.contains("→ 0x11223344\n"));
    assert!(output.contains("0x11223344: ; foo() | from 0008"));
    let backward = decorated("5b5f57600056", false);
    assert_eq!(backward.matches("→ loc_0000").count(), 2);
    assert!(backward.contains("loc_0000: ; from 0002, 0005\n"));
    assert_eq!(backward.matches("loc_0000:").count(), 1);
}

#[test]
fn skip_dynamic_invalid_and_raw_references() {
    for code in [
        "605b600156",
        "5b8056",
        "5b600156",
        "5b6801000000000000000056",
    ] {
        assert!(!decorated(code, false).contains("→"));
    }
    assert!(!decorated("6003565b00", true).contains("loc_"));
}

#[test]
fn separate_only_decorated_blocks() {
    let code = "600457505b00";
    let output = decorated(code, false);
    assert_eq!(output.matches("\n\n").count(), 2);
    assert!(output.contains("\n\n  0003: 50 POP"));
    assert!(output.contains("\n\nloc_0004:"));
    assert!(!output.ends_with("\n\n"));
    assert!(!decorated(code, true).contains("\n\n"));
    assert!(!render(code, false).contains("\n\n"));
}

#[test]
fn incoming_offsets_are_local_to_each_section() {
    let output = decorated("5b5f56f3fe5b600056", false);
    assert!(output.contains(".init:\nloc_0000: ; from 0002\n"));
    assert!(output.contains(".runtime:\nloc_0000: ; from 0003\n"));
}
