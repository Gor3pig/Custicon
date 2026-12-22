use custicon::dotdirectory::{escape, icon_value, unescape, with_icon, without_icon};

fn set(text: &str) -> String {
    String::from_utf8_lossy(&with_icon(text.as_bytes(), b"/n.svg").text).into_owned()
}

fn unset(text: &str) -> String {
    String::from_utf8_lossy(&without_icon(text.as_bytes()).text).into_owned()
}

#[test]
fn an_icon_is_added_without_touching_the_rest() {
    let cases = [
        ("", "[Desktop Entry]\nIcon=/n.svg\n"),
        ("[A]\nx=1\n", "[A]\nx=1\n\n[Desktop Entry]\nIcon=/n.svg\n"),
        ("[A]\nx=1", "[A]\nx=1\n\n[Desktop Entry]\nIcon=/n.svg\n"),
        ("[A]\n\n", "[A]\n\n[Desktop Entry]\nIcon=/n.svg\n"),
        (
            "[A]\r\nx=1\r\n",
            "[A]\r\nx=1\r\n\r\n[Desktop Entry]\r\nIcon=/n.svg\r\n",
        ),
        ("[Desktop Entry]", "[Desktop Entry]\nIcon=/n.svg\n"),
        (
            "[Desktop Entry]\nName=a\n[B]\n",
            "[Desktop Entry]\nIcon=/n.svg\nName=a\n[B]\n",
        ),
        (
            "[Desktop Entry]\r\nName=a\r\n",
            "[Desktop Entry]\r\nIcon=/n.svg\r\nName=a\r\n",
        ),
        (
            "\u{feff}[Desktop Entry]\n",
            "\u{feff}[Desktop Entry]\nIcon=/n.svg\n",
        ),
    ];
    for (before, after) in cases {
        assert_eq!(set(before), after, "{before:?}");
    }
}

#[test]
fn an_icon_is_replaced_in_its_section_only() {
    let cases = [
        (
            "[Desktop Entry]\nIcon=/a\nName=a\n",
            "[Desktop Entry]\nIcon=/n.svg\nName=a\n",
        ),
        (
            "[Desktop Entry]\nA=1\n Icon = /a\r\nB=2\n",
            "[Desktop Entry]\nA=1\nIcon=/n.svg\r\nB=2\n",
        ),
        ("[Desktop Entry]\nIcon=/a", "[Desktop Entry]\nIcon=/n.svg\n"),
        (
            "[Desktop Entry]\nA=1]\n[B\nIcon=/a\n",
            "[Desktop Entry]\nA=1]\n[B\nIcon=/n.svg\n",
        ),
        (
            "[B]\nIcon=/b\n[Desktop Entry]\nIcon=/a\n[C]\nIcon=/c\n",
            "[B]\nIcon=/b\n[Desktop Entry]\nIcon=/n.svg\n[C]\nIcon=/c\n",
        ),
    ];
    for (before, after) in cases {
        assert_eq!(set(before), after, "{before:?}");
    }
    assert!(!with_icon(b"[Desktop Entry]\nIcon=/n.svg\n", b"/n.svg").changed);
}

#[test]
fn an_icon_is_removed_with_the_section_it_leaves_empty() {
    let cases = [
        ("[A]\nx=1\n\n[Desktop Entry]\nIcon=/a\n", "[A]\nx=1\n"),
        ("[A]\nx=1\n[Desktop Entry]\nIcon=/a\n", "[A]\nx=1\n"),
        ("\n[Desktop Entry]\nIcon=/a\n[B]\ny=1\n", "\n[B]\ny=1\n"),
        (
            "[Desktop Entry]\nIcon=/a\nName=a\n",
            "[Desktop Entry]\nName=a\n",
        ),
        (
            "[Desktop Entry]\n[B]\nIcon=/b\n",
            "[Desktop Entry]\n[B]\nIcon=/b\n",
        ),
        ("[Desktop Entry]\n", "[Desktop Entry]\n"),
    ];
    for (before, after) in cases {
        assert_eq!(unset(before), after, "{before:?}");
        assert_eq!(without_icon(before.as_bytes()).changed, before != after);
    }
}

#[test]
fn special_characters_survive() {
    let cases: [(&[u8], &[u8]); 6] = [
        (b"/a b", b"/a b"),
        (b" a b ", b"\\sa b\\s"),
        (b"a\\b", b"a\\\\b"),
        (b"\n\r\t", b"\\n\\r\\t"),
        (b"\\s", b"\\\\s"),
        (b"/\xff", b"/\xff"),
    ];
    for (value, escaped) in cases {
        assert_eq!(escape(value), escaped);
        assert_eq!(unescape(escaped), value);
        let written = with_icon(b"", value).text;
        assert_eq!(icon_value(&written).as_deref(), Some(value));
    }
    assert_eq!(unescape(b"a\\x\\"), b"a\\x\\");
    assert_eq!(icon_value(b"[Desktop Entry]\nIcon=\n"), None);
    assert_eq!(
        icon_value(b"[Desktop Entry]\nIcon=a\nIcon=b\n"),
        Some(b"b".to_vec())
    );
}
