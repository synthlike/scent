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

#[test]
fn internal_calls_require_a_distinct_valid_continuation() {
    let code = "60056007565b005b56";
    let output = decorated(code, false);
    for expected in [
        "return → loc_0005",
        "call → sub_0007",
        "loc_0005: ; returns from sub_0007",
        "sub_0007: ; from 0004",
    ] {
        assert!(output.contains(expected), "{output}");
    }
    assert!(!render(code, false).contains("sub_"));
    for other in [
        "60056007575b005b56",
        "60066007565b005b56",
        "60056005565b00",
        "600560075600005b56",
        "60056009565b005b56",
        "60056007565b005bfd",
    ] {
        assert!(!decorated(other, false).contains("call →"));
    }
}

#[test]
fn track_selector_across_dispatcher_fallthrough() {
    let code = "5f3560e01c806311223344146017578063aabbccdd14005b00";
    let output = decorated(code, false);
    assert!(output.contains("; msg.sig\n"));
    assert!(output.contains("; msg.sig == foo.selector\n"));
    assert!(output.contains("; msg.sig == 0xaabbccdd\n"));
    assert!(!decorated(code, true).contains("msg.sig"));
    assert!(!render(code, false).contains("msg.sig"));
}

#[test]
fn reject_unrelated_shifts_and_ambiguous_stack_state() {
    for code in [
        "60013560e01c",
        "5f3560df1c",
        "5f60e01c",
        "3560e01c",
        "5f3534600857505f5b60e01c",
        "5f350060e01c",
    ] {
        assert!(!decorated(code, false).contains("msg.sig"), "{code}");
    }
}

#[test]
fn propagate_selector_inputs_across_known_edges() {
    for code in [
        "5f355b60e01c",
        "5f356005565b60e01c",
        "5f353460085780505b60e01c",
    ] {
        assert!(decorated(code, false).contains("; msg.sig\n"), "{code}");
    }
}
