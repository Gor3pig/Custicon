use custicon::css::{reveal_escapes, strip_css, strip_external_urls};
use custicon::xmldecl::decode_document;
use custicon::xmllimits::check_expansion;

const MAX_ATTRIBUTES: usize = 1000;
const MAX_TAGS: usize = 20_000;

fn decoded(document: &str) -> Option<String> {
    decode_document(document.as_bytes()).ok()
}

#[test]
fn a_document_is_read_with_its_declared_encoding() {
    for text in [
        "<svg/>",
        "<?xmlish?><svg/>",
        "<?xml version=\"1.0\"?><svg/>",
        "<?xml version='1.17'?><svg/>",
        "<?xml\n version = \"1.0\"\tencoding = 'UTF-8' standalone=\"no\" ?><svg/>",
        "<?xml version=\"1.0\" encoding=\"utf_8\"?>é",
        "<?xml version=\"1.0\" standalone='yes'?><a b=\"?>\"/>",
        "<?xml version=\"1.0\"?><?other encoding=\"ascii\"?>é",
    ] {
        assert_eq!(decoded(text).as_deref(), Some(text));
    }
    let latin = b"<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>\xe9";
    assert!(decode_document(latin).is_ok_and(|text| text.ends_with("?>é")));
    let western = b"<?xml version=\"1.0\" encoding=\"windows-1252\"?>\x80";
    assert!(decode_document(western).is_ok_and(|text| text.ends_with("?>€")));
}

#[test]
fn a_wrong_declaration_is_refused() {
    for declaration in [
        "",
        " ",
        " version=1.0",
        " version=\"2.0\"",
        " version=\"1.\"",
        " version=\"1.x\"",
        " encoding=\"utf-8\"",
        " wrong=\"1.0\"",
        " version=\"1.0\" encoding=\"a b\"",
        " version=\"1.0\" encoding=\"nothing\"",
        " version=\"1.0\" encoding=\"shift_jis\"",
        " version=\"1.0\"encoding=\"utf-8\"",
        " version=\"1.0\" standalone=\"maybe\"",
        " version=\"1.0\" other=\"x\"",
        " version=\"1.0\" encoding=\"utf-8\" x",
    ] {
        let document = format!("<?xml{declaration}?><svg/>");
        assert_eq!(decoded(&document), None, "{document}");
    }
    assert_eq!(decoded("<?xml version=\"1.0\""), None);
    assert_eq!(decoded("<?xml version=\"1.0\" encoding=\"ascii\"?>é"), None);
    assert!(decode_document(b"<svg>\xe9</svg>").is_err());
}

#[test]
fn sixteen_bit_documents_are_read_in_both_orders() {
    let text = "<svg>é😀</svg>";
    let little: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let big: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let marked = |mark: [u8; 2], body: &[u8]| [&mark, body].concat();
    for data in [
        &little,
        &big,
        &marked([0xff, 0xfe], &little),
        &marked([0xfe, 0xff], &big),
    ] {
        assert_eq!(decode_document(data).ok().as_deref(), Some(text));
        assert!(decode_document(&data[..data.len() - 1]).is_err());
    }
}

#[test]
fn outside_addresses_leave_the_styles() {
    let cases = [
        ("fill:url(http://a/b) ; x:1", "fill:none ; x:1"),
        (
            "a:URL( 'file:///x' );b:url(#c);d:Url(//e)f",
            "a:none;b:url(#c);d:nonef",
        ),
        (
            "url(\"#a\") url('data:image/png;x') url(DATA:IMAGE/x)",
            "url(\"#a\") url('data:image/png;x') url(DATA:IMAGE/x)",
        ),
        ("url(data:text/html,x)", "none"),
        ("url(http://unfinished", "url(http://unfinished"),
        ("url(", "url("),
        ("ur", "ur"),
        ("", ""),
        ("url(a)", "none"),
    ];
    for (style, expected) in cases {
        assert_eq!(strip_external_urls(style), expected);
    }
    let cases = [
        ("a{} @import 'x'; b{}", "a{}  b{}"),
        ("@IMPORT url(x);@import y;c", "c"),
        ("a @import x", "a "),
        ("@import;a", "a"),
        ("@import", ""),
        ("a{b:url(c)}", "a{b:none}"),
        ("a{b:\\75 rl(c)}", "a{b:none}"),
        ("\\40import x; a", "\\40import x; a"),
        ("@\\69mport x; a", " a"),
    ];
    for (style, expected) in cases {
        assert_eq!(strip_css(style), expected, "{style}");
    }
}

#[test]
fn hidden_letters_are_revealed_only_when_they_matter() {
    let cases = [
        ("\\75 rl(x)", "url(x)"),
        ("\\000075rl(x)", "url(x)"),
        ("\\75\nrl(x)", "url(x)"),
        ("\\75  rl(x)", "\\75  rl(x)"),
        ("u\\rl(x) \\\"é", "url(x) \\\"é"),
        ("@\\69 mport", "@import"),
        ("\\61 b", "\\61 b"),
        ("\\110000 url(", "\\110000 url("),
        ("url(x) \\", "url(x) \\"),
    ];
    for (style, expected) in cases {
        assert_eq!(reveal_escapes(style), expected, "{style}");
    }
}

#[test]
fn a_document_that_grows_too_much_is_refused() {
    let attributes = |count: usize| {
        let list: String = (0..count).map(|index| format!(" a{index}=\"\"")).collect();
        format!("<svg><g{list}/></svg>")
    };
    assert!(check_expansion(&attributes(MAX_ATTRIBUTES)).is_ok());
    assert!(check_expansion(&attributes(MAX_ATTRIBUTES + 1)).is_err());
    let entity = |tags: usize| {
        let value = "<g/>".repeat(tags);
        format!("<!DOCTYPE svg [<!ENTITY e '{value}'>]><svg>&e;</svg>")
    };
    assert!(check_expansion(&entity(MAX_TAGS / 2)).is_ok());
    assert!(check_expansion(&entity(MAX_TAGS + 1)).is_err());
}

#[test]
fn a_quote_outside_a_tag_does_not_disturb_the_count() {
    let elements = "<g a=\"1\" b=\"2\"/>".repeat(MAX_ATTRIBUTES);
    for before in [
        "<!-- 19\" -->",
        "<!-- don't -->",
        "<![CDATA[ \" > ]]>",
        "<?note \" > ?>",
        "it's \"",
        "<!-- never closed \"",
    ] {
        let document = format!("<svg>{before}{elements}</svg>");
        assert!(check_expansion(&document).is_ok(), "{before}");
    }
    let many: String = (0..=MAX_ATTRIBUTES)
        .map(|index| format!(" a{index}='>'"))
        .collect();
    let document = format!("<svg><!-- \" --><g{many}/></svg>");
    assert!(check_expansion(&document).is_err());
}
