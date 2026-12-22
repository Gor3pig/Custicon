use custicon::numfmt::{format_g, format_g10, parse_number, quoted_text, split_words, trimmed};

#[test]
fn numbers_are_written_shortly() {
    let cases: [(f64, &str); 17] = [
        (0.0, "0"),
        (-0.0, "-0"),
        (1.0, "1"),
        (0.1, "0.1"),
        (1234567890.0, "1234567890"),
        (12345678901.0, "1.23456789e+10"),
        (-1.5, "-1.5"),
        (0.0001, "0.0001"),
        (0.00001, "1e-05"),
        (1e300, "1e+300"),
        (123456.789012, "123456.789"),
        (0.30000000000000004, "0.3"),
        (99999999999.0, "1e+11"),
        (9999999999.5, "1e+10"),
        (1e10, "1e+10"),
        (100.0, "100"),
        (-2.5e-7, "-2.5e-07"),
    ];
    for (value, text) in cases {
        assert_eq!(format_g10(value), text, "{value:?}");
    }
    assert_eq!(format_g(1234.5, 3), "1.23e+03");
    assert_eq!(format_g(0.5, 0), "0.5");
    for (value, text) in [
        (f64::NAN, "nan"),
        (f64::INFINITY, "inf"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        assert_eq!(format_g10(value), text);
    }
}

#[test]
fn numbers_are_read_with_their_separators() {
    let cases = [
        ("1", Some(1.0)),
        (" 2.5\n", Some(2.5)),
        ("1_000", Some(1000.0)),
        ("1_0.5_0", Some(10.5)),
        ("_1", None),
        ("1_", None),
        ("1__0", None),
        ("1_.5", None),
        ("-3", Some(-3.0)),
        ("+4", Some(4.0)),
        ("1e3", Some(1000.0)),
        ("", None),
        ("a", None),
        ("1 2", None),
        (".5", Some(0.5)),
        ("5.", Some(5.0)),
    ];
    for (text, value) in cases {
        assert_eq!(parse_number(text), value, "{text:?}");
    }
}

#[test]
fn texts_are_quoted_and_split() {
    let cases = [
        ("a", "'a'"),
        ("it's", "\"it's\""),
        ("say \"x\"", "'say \"x\"'"),
        ("it's \"x\"", "'it\\'s \"x\"'"),
        ("a\\b\n\r\t", "'a\\\\b\\n\\r\\t'"),
        ("\u{1}\u{7f}\u{9f}", "'\\x01\\x7f\\x9f'"),
        ("é", "'é'"),
    ];
    for (text, quoted) in cases {
        assert_eq!(quoted_text(text), quoted);
    }
    assert_eq!(trimmed("\u{1c} a b\u{2003}\n"), "a b");
    let words: Vec<&str> = split_words(" a\u{1f}b \u{a0}c\n").collect();
    assert_eq!(words, ["a", "b", "c"]);
}
