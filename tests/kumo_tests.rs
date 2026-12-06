use kumo::vm::VmIo;
use kumo::{check_source, disassemble_source, run_source};

fn exec(source: &str, stdin_data: &str) -> Result<String, String> {
    let mut out = Vec::new();
    let res = {
        let mut io = VmIo::buffered(stdin_data.as_bytes(), &mut out);
        run_source(source, &mut io)
    };
    res.map(|_| String::from_utf8(out).expect("valid utf8"))
        .map_err(|e| e.to_string())
}

#[test]
fn test_user_example_64bit_arithmetic_and_universal_input() {
    let src = r#"
[kumo v001]
   x = 1234567890
   y = x + 987654321
   z = x + y
   print(z)
[kumo]

[kumo v001]
   print('請輸入文字或是數字')
   a = input(text, number)
   print(a, '已接收!')
[kumo]
"#;

    let out_text = exec(src, "哈囉Kumo\n").expect("text input should succeed");
    assert_eq!(
        out_text,
        "3456790101\n請輸入文字或是數字\n哈囉Kumo 已接收!\n"
    );

    let out_num = exec(src, "42\n").expect("number input should succeed");
    assert_eq!(out_num, "3456790101\n請輸入文字或是數字\n42 已接收!\n");
}

#[test]
fn test_blocks_are_strictly_isolated_with_source_snippet() {
    let src = r#"
[kumo v001]
   secret = 99
[kumo]

[kumo v001]
   print(secret)
[kumo]
"#;
    let err = exec(src, "").expect_err("second block must not see first block variable");
    assert!(err.contains("KM404"), "expected KM404, got: {}", err);
    assert!(
        err.contains("[block #2]"),
        "expected block #2 marker, got: {}",
        err
    );
    assert!(
        err.contains("print(secret)"),
        "expected source snippet, got: {}",
        err
    );
    assert!(err.contains('^'), "expected caret marker, got: {}", err);
}

#[test]
fn test_strict_version_block_enforcement() {
    let outside = "x = 1\nprint(x)\n";
    let err_outside = check_source(outside).expect_err("code outside block must fail");
    assert_eq!(err_outside.code, "KM101");
    assert!(err_outside.to_string().contains("x = 1"));

    let missing_ver = "[kumo]\n  x = 1\n[kumo]\n";
    let err_missing = check_source(missing_ver).expect_err("header without version must fail");
    assert_eq!(err_missing.code, "KM102");

    let bad_ver = "[kumo v999]\n  x = 1\n[kumo]\n";
    let err_ver = check_source(bad_ver).expect_err("unsupported version must fail");
    assert_eq!(err_ver.code, "KM201");

    let unclosed = "[kumo v001]\n  x = 1\n";
    let err_unclosed = check_source(unclosed).expect_err("unclosed block must fail");
    assert_eq!(err_unclosed.code, "KM105");
}

#[test]
fn test_input_text_number_distinction_and_arithmetic() {
    let src_mixed = r#"
[kumo v001]
   a = input(text, number)
   b = a + 8
   print(b, type(a))
[kumo]
"#;
    let out = exec(src_mixed, "34\n").expect("numeric input under (text, number) parses to int");
    assert_eq!(out, "42 int\n");

    let src_text_only = r#"
[kumo v001]
   a = input(text)
   print(a, type(a))
[kumo]
"#;
    let out_t = exec(src_text_only, "34\n").expect("text-only input keeps string");
    assert_eq!(out_t, "34 text\n");

    let src_num_only = r#"
[kumo v001]
   n = input(number)
   print(n * 2)
[kumo]
"#;
    let err_num = exec(src_num_only, "not_a_num\n").expect_err("invalid input(number) must fail");
    assert!(
        err_num.contains("KM402"),
        "expected KM402, got: {}",
        err_num
    );
}

#[test]
fn test_control_flow_functions_lists_and_disassembly() {
    let src = r#"
[kumo v001]
    fn fib(n):
        if n <= 1:
            return n
        return fib(n - 1) + fib(n - 2)

    items = []
    for i in range(0, 7):
        if i == 2:
            continue
        if i == 6:
            break
        append(items, fib(i))

    print(items, len(items))
[kumo]
"#;
    let out = exec(src, "").expect("control flow and recursion should work");
    assert_eq!(out, "[0, 1, 2, 3, 5] 5\n");

    let dis = disassemble_source(src).expect("disassembly should work");
    assert!(dis.contains("LOAD_LOCAL") && dis.contains("ITER_NEXT"));
}

#[test]
fn test_map_fstring_and_text_builtins() {
    let src = r#"
[kumo v001]
   cfg = {
       'lang': 'Kumo',
       'ver': 1,
   }
   cfg['ver'] = cfg['ver'] + 1
   cfg['tag'] = upper(trim('  v001  '))
   print(cfg['lang'], len(cfg), contains(cfg, 'tag'), keys(cfg))

   msg = f"{cfg['lang']} #{cfg['ver']} {{spec={cfg['tag']}}}"
   print(msg)

   removed = pop(cfg, 'ver')
   parts = split('alpha, beta, gamma', ',')
   cleaned = []
   for p in parts:
       append(cleaned, lower(trim(p)))
   print(removed, join(cleaned, ' | '))
[kumo]
"#;

    let out = exec(src, "").expect("map, f-string, and text builtins should execute");
    assert_eq!(
        out,
        "Kumo 3 true ['lang', 'ver', 'tag']\nKumo #2 {spec=V001}\n2 alpha | beta | gamma\n"
    );

    let bad_fstring = "[kumo v001]\n  x = f\"bad {}\"\n[kumo]\n";
    let err = check_source(bad_fstring).expect_err("empty {} in f-string should fail");
    assert_eq!(err.code, "KM211");
}
