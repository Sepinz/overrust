use super::*;

fn text(v: &Json) -> String {
    v.to_string()
}

#[test]
fn round_trips() {
    let src = r#"{"a":[1,2.5,-3e2,true,false,null],"b":"x\"y\\z\n\u00e9\ud83d\ude00","c":{}}"#;
    let v = parse(src).unwrap();
    assert_eq!(v.get("b").as_str(), Some("x\"y\\z\né😀"));
    assert_eq!(v.get("a").as_arr()[2].as_f64(), Some(-300.0));
    assert_eq!(parse(&v.to_string()).unwrap(), v);
}

#[test]
fn objects_keep_key_order_and_the_writer_is_compact() {
    let v = obj([
        ("z", 1u32.into()),
        ("a", Json::Arr(vec![true.into(), Json::Null])),
    ]);
    assert_eq!(text(&v), r#"{"z":1,"a":[true,null]}"#);
    let v = parse(" { \"b\" : 1 ,\t\"a\" :\n[ ] } ").unwrap();
    assert_eq!(text(&v), r#"{"b":1,"a":[]}"#);
    assert_eq!(text(&obj_of(vec![("k", "v".into())])), r#"{"k":"v"}"#);
}

#[test]
fn strings_escape_what_json_needs() {
    let mut s = String::new();
    write_str(&mut s, "a\"b\\c\nd\re\tf\u{1}\u{1f}é\u{2028}😀");
    assert_eq!(s, "\"a\\\"b\\\\c\\nd\\re\\tf\\u0001\\u001fé\u{2028}😀\"");
    let mut s = String::new();
    write_str_js_safe(&mut s, "a\u{2028}b\u{2029}c\"é");
    assert_eq!(s, "\"a\\u2028b\\u2029c\\\"é\"");
}

#[test]
fn every_escape_reads_back() {
    let all: String = (0u32..0x80).filter_map(char::from_u32).collect::<String>() + "é\u{2028}😀";
    let mut s = String::new();
    write_str(&mut s, &all);
    assert_eq!(parse(&s).unwrap().as_str(), Some(all.as_str()));
    let mut s = String::new();
    write_str_js_safe(&mut s, &all);
    assert_eq!(parse(&s).unwrap().as_str(), Some(all.as_str()));
}

#[test]
fn unicode_escapes_and_surrogate_pairs() {
    let v = parse(r#""\u00e9\u0041\ud83d\ude00\uD83D\uDE00\/\b\f""#).unwrap();
    assert_eq!(v.as_str(), Some("éA😀😀/\u{8}\u{c}"));
    for bad in [
        r#""\ud83d""#,
        r#""\ud83dx""#,
        r#""\ud83d\u0041""#,
        r#""\udc00""#,
        r#""\u12""#,
        r#""\u12g4""#,
        r#""\x""#,
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    assert_eq!(parse(r#""\ud83dx""#).unwrap_err(), "expected `\\u` at 7");
    assert_eq!(parse(r#""\udc00""#).unwrap_err(), "bad code point");
}

#[test]
fn numbers_parse() {
    for (src, want) in [
        ("0", 0.0),
        ("-0", -0.0),
        ("7", 7.0),
        ("-12", -12.0),
        ("2.5", 2.5),
        ("1e2", 100.0),
        ("1E+2", 100.0),
        ("-1e-7", -1e-7),
        ("123.456e5", 12_345_600.0),
        ("9007199254740993", 9_007_199_254_740_992.0),
    ] {
        assert_eq!(parse(src).unwrap().as_f64(), Some(want), "{src}");
    }
    for bad in [
        "01", "1.", ".5", "+1", "1e", "1e+", "-", "NaN", "Infinity", "0x10",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn numbers_write_as_the_tools_print_them() {
    let w = |n: f64| text(&Json::Num(n));
    assert_eq!(w(0.0), "0");
    assert_eq!(w(-0.0), "0");
    assert_eq!(w(3.0), "3");
    assert_eq!(w(-42.0), "-42");
    assert_eq!(w(2.5), "2.5");
    assert_eq!(w(0.1), "0.1");
    assert_eq!(w(1.0 / 3.0), "0.3333333333333333");
    assert_eq!(w(0.016), "0.016");
    assert_eq!(w(1.008), "1.008");
    assert_eq!(w(-1e-7), "-0.0000001");
    assert_eq!(w(999_999_999_999_999.0), "999999999999999");
    assert_eq!(w(1e15), "1000000000000000");
    assert_eq!(w(1e21), "1000000000000000000000");
    assert_eq!(w(1.5e300).len(), 301);
    assert_eq!(w(f64::NAN), "null");
    assert_eq!(w(f64::INFINITY), "null");
    assert_eq!(w(f64::NEG_INFINITY), "null");
    assert_eq!(
        w(f64::from(f32::MAX)),
        "340282346638528860000000000000000000000"
    );
    // What is written reads back as the same number.
    for n in [
        0.1,
        1.0 / 3.0,
        1e-9,
        123456.789,
        2.0f64.powi(60),
        f64::MIN_POSITIVE,
    ] {
        assert_eq!(parse(&w(n)).unwrap().as_f64(), Some(n), "{n}");
    }
}

#[test]
fn accessors() {
    let v = parse(r#"{"a":{"b":[1,"x",null]},"n":5,"neg":-1,"f":1.5,"t":true}"#).unwrap();
    assert_eq!(v.at(&["a", "b"]).as_arr().len(), 3);
    assert!(v.at(&["a", "nope", "deeper"]).is_null());
    assert_eq!(v.get("n").as_u32(), Some(5));
    assert_eq!(v.get("neg").as_u32(), None);
    assert_eq!(v.get("f").as_u32(), None);
    assert_eq!(v.get("t").as_bool(), Some(true));
    assert_eq!(v.get("n").as_str(), None);
    assert!(v.get("n").as_arr().is_empty());
    assert_eq!(Json::from(Some(3u32)), Json::Num(3.0));
    assert_eq!(Json::from(None::<u32>), Json::Null);
    assert_eq!(Json::from(7usize), Json::Num(7.0));
    assert_eq!(Json::from(-7i32), Json::Num(-7.0));
}

#[test]
fn nesting_up_to_the_limit() {
    let ok = format!("{}{}", "[".repeat(256), "]".repeat(256));
    assert!(parse(&ok).is_ok());
    let deep = format!("{}{}", "[".repeat(257), "]".repeat(257));
    assert_eq!(parse(&deep).unwrap_err(), "nested too deeply");
    let objs = format!("{}1{}", "{\"a\":".repeat(257), "}".repeat(257));
    assert_eq!(parse(&objs).unwrap_err(), "nested too deeply");
    assert!(parse(&"[".repeat(100_000)).is_err());
    // Siblings do not add up.
    assert!(parse(&format!("[{}]", vec!["[]"; 1000].join(","))).is_ok());
}

#[test]
fn rejects_bad_input_with_a_position() {
    for (bad, why) in [
        ("", "unexpected end"),
        ("{", "expected a key at 1"),
        ("[1,]", "unexpected `]` at 3"),
        ("{\"a\" 1}", "expected `:` at 5"),
        ("tru", "expected `true` at 0"),
        ("[1] 2", "trailing characters at 4"),
        ("{\"a\":1,}", "expected a key at 7"),
        ("[1 2]", "expected `,` or `]` at 3"),
        ("{\"a\":1 \"b\":2}", "expected `,` or `}` at 7"),
        ("\"abc", "unterminated string"),
        ("\"\u{1}\"", "unterminated string"),
        ("\"\\x\"", "bad escape at 2"),
        ("nul", "expected `null` at 0"),
        ("?", "unexpected `?` at 0"),
        ("01", "trailing characters at 1"),
    ] {
        assert_eq!(parse(bad).unwrap_err(), why, "{bad:?}");
    }
}

#[test]
fn whitespace_is_only_the_four_json_characters() {
    assert!(parse(" \t\r\n[ \t\r\n] \t\r\n").is_ok());
    assert!(parse("\u{b}[]").is_err());
    assert!(parse("\u{a0}[]").is_err());
}

#[test]
fn display_matches_write() {
    let v = parse(r#"[1,"a",{"k":null}]"#).unwrap();
    let mut s = String::new();
    v.write(&mut s);
    assert_eq!(s, v.to_string());
    assert_eq!(s, r#"[1,"a",{"k":null}]"#);
}
