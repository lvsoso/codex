//! End-to-end grammar, topology, and rendered output checks for each supported family.

use crate::RenderError;
use crate::render;
use pretty_assertions::assert_eq;
use unicode_width::UnicodeWidthStr;

const SEQUENCE: &str = "sequenceDiagram
    actor U as Buyer
    participant A as API
    participant S as 库存
    participant P as Payments
    U->>A: data[0] = {x: 1}
    A->>S: Reserve items
    S-->>A: say \"hello\" | C:\\tmp
    opt Items reserved
        loop Up to 3 attempts
            A->>P: Charge card
            P->>P: Check fraud
            P-->>A: Payment status
            alt Approved
                Note over A,P: Payment recorded
                A-->>U: Order confirmed
            else Declined
                A->>S: Release items
                A-->>U: Payment failed
            end
        end
    end";

const STATE: &str = "stateDiagram-v2
    state \"Payment pending\" as Charging
    [*] --> Draft
    Draft --> Validating: submit
    Validating --> Charging: [ready]
    Validating --> Rejected: invalid
    Charging --> Packing: paid
    Charging --> Rejected: declined
    Packing --> Shipped: dispatch
    Shipped --> Delivered: received
    Delivered --> [*]
    Rejected --> Draft: revise
    Charging: Retry up to 3 times
    Draft: Order drafted
    Draft: Awaiting submission";

const CLASS: &str = "classDiagram
    class order {
        +int[] ids
        +String a;b
        +submit()
        +cancel()
    }
    class LineItem {
        +int quantity
        +Decimal price
        +subtotal()
    }
    class Payment {
        +Decimal amount
        +authorize()
    }
    class CardPayment {
        +String lastFour
        +authorize()
    }
    order \"1\" *-- \"1..*\" LineItem : contains
    order \"1\" --> \"1\" Payment : pays with
    Payment <|-- CardPayment
    CardPayment ..order : updates";

const ER: &str = "erDiagram
    CUSTOMER ||--o{ ORDER : places
    ORDER ||--|{ LINE_ITEM : contains
    PRODUCT ||..o{ LINE_ITEM : appears_in
    CUSTOMER {
        int id PK
        string email UK
        string name
    }
    ORDER {
        int id PK
        int customer_id FK
        string status
    }
    LINE_ITEM {
        int order_id PK, FK \"order key\"
        int product_id PK, FK
        int quantity
    }
    PRODUCT {
        int id PK
        string name
        decimal price
    }";

#[test]
fn complex_families() {
    for (name, source) in [
        ("sequence", SEQUENCE),
        ("state", STATE),
        ("class", CLASS),
        ("er", ER),
    ] {
        let output = render(source, /*max_width*/ 180).unwrap();
        check_layout_width(source, &output);
        insta::assert_snapshot!(name, output);
    }
}

/// Full layouts are stable at their exact width. Only sequences reflow in the default library mode.
fn check_layout_width(source: &str, output: &str) {
    let width = output.lines().map(UnicodeWidthStr::width).max().unwrap();
    assert_eq!(render(source, width).as_deref(), Ok(output));
    if source.starts_with("sequenceDiagram") {
        let compact = render(source, width - 1).unwrap();
        assert!(compact.lines().all(|line| line.width() < width));
        assert_eq!(render(source, 1), Err(RenderError::TooWide));
    } else {
        assert_eq!(render(source, width - 1), Err(RenderError::TooWide));
    }
}

#[test]
fn unicode_labels_and_later_declarations() {
    for direction in ["TD", "BT", "LR", "RL"] {
        let source = format!(
            "%% heading\ngraph {direction}; A -->|准备| B; A[请求]; B{{Réponse?}}; B -->|retry| A; B --> C[Ship 🚀]"
        );
        let output = render(&source, /*max_width*/ 160).unwrap();
        for label in ["请求", "Réponse?", "Ship 🚀", "准备", "retry"] {
            assert!(output.contains(label), "{direction}: {label}");
        }
        let width = output.lines().map(UnicodeWidthStr::width).max().unwrap();
        assert_eq!(render(&source, width), Ok(output.clone()));
        assert_eq!(render(&source, width - 1), Err(RenderError::TooWide));
        if direction == "LR" {
            insta::assert_snapshot!("LR", output);
        }
    }
    for descriptions in [
        vec!["S: Ready"],
        vec!["S: Ready", "S: Working"],
        vec![r#"state "Ready" as S"#, "S: Working"],
        vec!["S: Ready", r#"state "Working" as S"#],
        vec![r#"state "Ready" as S"#, r#"state "Working" as S"#],
    ] {
        // References before and after descriptions must retain the same state identity.
        let mut body = vec!["S --> T"];
        body.extend(&descriptions);
        body.push("T --> S");
        let graph = crate::state::parse(&body).unwrap();
        let mut expected = crate::state::parse(&["S --> T", "T --> S"]).unwrap();
        expected.nodes[0] = crate::Node {
            id: "S".to_owned(),
            label: "Ready".to_owned(),
            shape: crate::Shape::Rectangle,
            declared: true,
            members: if descriptions.len() == 1 {
                Vec::new()
            } else {
                vec!["Working".to_owned()]
            },
        };
        assert_eq!(graph, expected, "{descriptions:?}");
    }
}

#[test]
fn graph_relationship_endpoints() {
    for (operator, source_tip, target_tip, dashed) in [
        ("<|--", '◁', '─', false),
        ("*--", '◆', '─', false),
        ("o--", '◇', '─', false),
        ("-->", '─', '◄', false),
        ("--", '─', '─', false),
        ("..>", '─', '◄', true),
        ("..|>", '─', '◁', true),
        ("..", '─', '─', true),
        ("<--", '◄', '─', false),
        ("--*", '─', '◆', false),
        ("--o", '─', '◇', false),
        ("--|>", '─', '◁', false),
    ] {
        let output = render(
            &format!("classDiagram; A \"one\" {operator} \"many\" B : uses"),
            /*max_width*/ 100,
        )
        .unwrap();
        let ports = output
            .lines()
            .filter(|line| line.contains('├'))
            .collect::<Vec<_>>();
        assert!(
            ports[0].contains(&format!("├{source_tip}")),
            "{operator}: {output}"
        );
        assert!(
            ports[1].contains(&format!("├{target_tip}")),
            "{operator}: {output}"
        );
        assert!(ports[0].contains("(one) uses"));
        assert!(ports[1].contains("(many)"));
        assert_eq!(output.contains('┆'), dashed);
    }
    for (operator, source_tip, target_tip, dashed) in [
        ("---", '─', '─', false),
        ("-.->", '─', '◄', true),
        ("-.-", '─', '─', true),
        ("<-->", '◄', '◄', false),
        ("<-.->", '◄', '◄', true),
    ] {
        let output = render(
            &format!("flowchart; A{operator}|uses|B"),
            /*max_width*/ 100,
        )
        .unwrap();
        let ports = output
            .lines()
            .filter(|line| line.contains('├'))
            .collect::<Vec<_>>();
        assert!(
            ports[0].contains(&format!("├{source_tip}")),
            "{operator}: {output}"
        );
        assert!(
            ports[1].contains(&format!("├{target_tip}")),
            "{operator}: {output}"
        );
        assert!(ports[0].contains("uses"));
        assert_eq!(output.contains('┆'), dashed);
    }
    for source in [
        "classDiagram\nclass A; A --> B : {ok}",
        "classDiagram\nclass A; class B {\n+id\n}",
    ] {
        assert_eq!(
            render(source, /*max_width*/ 100).unwrap(),
            render(&source.replace(';', "\n"), /*max_width*/ 100).unwrap(),
        );
    }
    let source = "classDiagram\nclass A {\nstring a;b\nObject[] elementData\n}\nA : +get()";
    let statements = crate::syntax::statements(source).unwrap();
    assert_eq!(
        crate::relations::parse(statements[0], &statements[1..]).unwrap(),
        crate::Graph {
            nodes: vec![crate::Node {
                id: "A".into(),
                label: "A".into(),
                shape: crate::Shape::Rectangle,
                declared: false,
                members: vec![
                    "string a;b".into(),
                    "Object[] elementData".into(),
                    "+get()".into()
                ],
            }],
            ..crate::Graph::default()
        }
    );
    for (line, target, target_tip, target_label, dashed) in [
        ("A --orange", "orange", '─', "", false),
        ("A --o订单", "o订单", '─', "", false),
        ("A ..o_range", "o_range", '─', "", true),
        ("A --o B", "B", '◇', "", false),
        (r#"A ..o"many" B"#, "B", '◇', "(many)", true),
    ] {
        let graph = crate::relations::parse("classDiagram", &[line]).unwrap();
        let mut expected = crate::Graph::default();
        let from = expected.node("A").unwrap();
        let to = expected.node(target).unwrap();
        expected.edges.push(crate::Edge {
            from,
            to,
            label: String::new(),
            target_label: target_label.to_owned(),
            source_tip: '─',
            target_tip,
            dashed,
        });
        assert_eq!(graph, expected, "{line}");
    }
}

#[test]
fn er_cardinalities() {
    for (left, source_card) in [
        ("||", "1"),
        ("|o", "0..1"),
        ("o|", "0..1"),
        ("}|", "1..many"),
        ("}o", "0..many"),
    ] {
        for (right, target_card) in [
            ("||", "1"),
            ("o|", "0..1"),
            ("|o", "0..1"),
            ("|{", "1..many"),
            ("o{", "0..many"),
        ] {
            let output = render(
                &format!("erDiagram; A {left}--{right} B : owns"),
                /*max_width*/ 100,
            )
            .unwrap();
            let ports = output
                .lines()
                .filter(|line| line.contains('├'))
                .collect::<Vec<_>>();
            assert!(ports[0].contains(&format!("({source_card}) owns")));
            assert!(ports[1].contains(&format!("({target_card})")));
        }
    }
}

/// Direct references and later declarations must resolve to the same Unicode identifier.
#[test]
fn unicode_identifiers_keep_states_and_entity_attributes() {
    let state = render(
        "stateDiagram-v2; [*] --> 待提交; 待提交 --> 已提交: 保存; 已提交 --> [*]",
        80,
    )
    .unwrap();
    for label in ["待提交", "已提交", "保存", "● initial", "◎ final"] {
        assert_eq!(state.matches(label).count(), 1, "{state}");
    }
    let er = render(
        r#"erDiagram
        检测参数 o|--o{ 指标变量 : 被引用
        指标变量 }o..o| 检测参数 : 引用
        指标变量 {
            UUID parameter_id FK "引用的检测参数ID"
        }"#,
        118,
    )
    .unwrap();
    for label in [
        "(0..1) 被引用",
        "(0..many) 引用",
        "UUID parameter_id FK — 引用的检测参数ID",
    ] {
        assert!(er.contains(label), "{er}");
    }
    assert_eq!(er.matches("指标变量").count(), 1);
    assert!(er.contains('┆'));
    assert!(render(&format!("erDiagram; {}", "界".repeat(20)), 80).is_ok());
    assert_eq!(
        render(&format!("erDiagram; {}", "界".repeat(21)), 80),
        Err(RenderError::Limit)
    );
}

/// Long messages must not obscure lifelines, split wide characters or consume frame borders.
#[test]
fn narrow_sequence_wraps_messages_and_preserves_participants() {
    let source = "sequenceDiagram
        actor U as 指标创建人
        participant F as 前端
        participant I as 指标管理
        participant A as 指标审批
        participant D as PostgreSQL
        actor R as 审批人
        U->>F: 提交审批
        F->>I: POST /orders/{id}/submit
        alt 审批通过
            A->>D: 同一事务更新审批结果和指标状态
            D-->>U: 返回
        else 审批驳回
            R->>R: 修改驳回原因
        end";
    let output = render(source, 118).unwrap();
    assert!(output.lines().all(|line| line.width() <= 118));
    let header = output.lines().nth(1).unwrap();
    for name in [
        "指标创建人 (actor)",
        "前端",
        "指标管理",
        "指标审批",
        "PostgreSQL",
        "审批人 (actor)",
    ] {
        assert!(header.contains(name), "{header}");
    }
    let labels = |width| {
        crate::render_spans(source, width)
            .unwrap()
            .into_iter()
            .flatten()
            .filter(|span| span.role == crate::Role::Text)
            .map(|span| span.text)
            .collect::<String>()
    };
    assert_eq!(labels(118), labels(300));
    // A typical 80-column terminal reserves two columns for chat indentation.
    assert_eq!(labels(78), labels(300));
    assert!(
        render(source, 78)
            .unwrap()
            .lines()
            .all(|line| line.width() <= 78)
    );
    assert!(output.contains("/orders/"));
    assert!(output.contains("{id}/submit"));
    assert!(output.contains("alt 审批通过"));
    assert!(output.contains("else 审批驳回"));
    assert_eq!(output.matches('▶').count(), 3);
    assert_eq!(output.matches('◀').count(), 2);
    assert_eq!(render(source, 77), Err(RenderError::TooWide));
}

/// Distributing spare columns must not push a self-message or note beyond the right edge.
#[test]
fn widening_a_sequence_keeps_the_right_margin() {
    for (event, minimum, label) in [
        ("alt ok; D->>D: 自己; end", 26, "◀"),
        ("Note over C: hello", 27, "Note: hello"),
    ] {
        let source = format!(
            "sequenceDiagram; participant A; participant B; participant C; participant D; {event}"
        );
        assert_eq!(render(&source, minimum - 1), Err(RenderError::TooWide));
        for width in minimum..=80 {
            let output = render(&source, width).unwrap();
            assert!(output.lines().all(|line| line.width() <= width));
            assert!(output.contains(label));
        }
    }
}

#[test]
fn rejects_incomplete_and_unsupported_families() {
    for source in [
        "sequenceDiagram; A->>B: hello; nonsense",
        "sequenceDiagram; A->>B: hello; activate B",
        "sequenceDiagram; participant A as x; participant A as y",
        "sequenceDiagram; alt ready; A->>B: hi",
        "sequenceDiagram; A->>B: hi; end",
        "sequenceDiagram; loop retry; else no; end",
        "sequenceDiagram; alt one; else two; else three; end",
        "sequenceDiagram; A->>B: <br/>",
        "sequenceDiagram; A->>B: \u{1b}[31m",
        "sequenceDiagram; participant A as e\u{301}",
        "stateDiagram-v2; state Processing {; A-->B; }",
        "stateDiagram-v2; A --> B: ok; garbage text",
        "stateDiagram-v2; accDescr: Order lifecycle; [*] --> Ready",
        "stateDiagram; ACCDESCR: Order lifecycle; [*] --> Ready",
        "stateDiagram-v2; A:::highlight; A --> B",
        "stateDiagram-v2; A --> B:::highlight",
        "stateDiagram-v2; 待审\u{200b}批 --> 驳回",
        "erDiagram; 1订单 ||--o{ 明细 : 包含",
        "erDiagram; لا",
        "classDiagram; accTitle: Account model; class Account",
        "classDiagram; class A {; +foo()",
        "classDiagram; class A; A --? B",
        "classDiagram; A --> B; click A",
        "classDiagram; class A {; +<html>; }",
        "erDiagram; A ||--o{ B",
        "erDiagram; A ||--|| B: \"owns\"",
        "erDiagram; A {; string value \"x\"junk\"; }",
        "classDiagram\nclass A {\nstring a;b }\n}",
        "erDiagram; A ||--?? B : owns",
        "erDiagram; A {; int x KEY; }",
        "erDiagram; A {; int x PK \"open comment; }",
        "erDiagram; A {; int x; }; A ||--|| B : uses; trailing junk",
        "erDiagram; accDescr {; A model; }; CUSTOMER",
        "erDiagram; ACCDESCR {; A model; }; CUSTOMER",
        "erDiagram; A ||--|| B:::highlight : owns",
        "%%{init: {}}%%\nclassDiagram; class A",
    ] {
        assert_eq!(
            render(source, /*max_width*/ 200),
            Err(RenderError::Unsupported),
            "{source}"
        );
    }
}

#[test]
fn metadata_names_and_style_text_remain_valid_in_content() {
    for source in [
        "classDiagram; class accTitle {\n +id\n }\n class accDescr {\n +id\n }",
        "classDiagram; class A; A: ::: literal; A --> B: ::: literal",
        "erDiagram; accTitle {; int id; }",
        "erDiagram; A ||--|| B: ::: literal",
        "stateDiagram-v2; A: text ::: literal; A --> B: ::: literal",
    ] {
        assert!(render(source, /*max_width*/ 200).is_ok(), "{source}");
    }
}

#[test]
fn family_limits() {
    for source in [
        format!(
            "sequenceDiagram; {}",
            (0..9)
                .map(|i| format!("participant P{i};"))
                .collect::<String>()
        ),
        format!("sequenceDiagram; {}", "A->>B: msg;".repeat(65)),
        format!(
            "sequenceDiagram; {} A->>B: msg; {}",
            "loop retry;".repeat(5),
            "end;".repeat(5)
        ),
        format!("classDiagram; class A {{\n {} }}", "+field\n".repeat(17)),
        format!("erDiagram; A {{; {} }}", "int id;".repeat(17)),
        format!("stateDiagram-v2; {}", "A --> B;".repeat(25)),
        format!("stateDiagram-v2\n{}", "S: Description\n".repeat(18)),
        format!(
            "stateDiagram-v2\n{}",
            "state \"Description\" as S\n".repeat(18)
        ),
    ] {
        assert_eq!(
            render(&source, /*max_width*/ usize::MAX),
            Err(RenderError::Limit),
            "{source}"
        );
    }
}

#[test]
fn truncated_sources_and_terminal_widths() {
    // Exercise incomplete streamed source at every UTF-8 boundary, including inside control blocks.
    for source in [SEQUENCE, STATE, CLASS, ER, "sequenceDiagram; A->>B: 请求"] {
        for end in source.char_indices().map(|(index, _)| index) {
            if let Ok(output) = render(&source[..end], /*max_width*/ 180) {
                assert!(output.lines().all(|line| line.width() <= 180));
                assert!(!output.chars().any(|ch| ch.is_control() && ch != '\n'));
            }
        }
    }
    for source in [
        "sequenceDiagram; A->>B: hi",
        "sequenceDiagram; A->>A: self",
        "sequenceDiagram; Note over A: memo",
        "stateDiagram-v2; state \"a;b\" as A; A-->B: [ready]",
        "erDiagram; A {; string value \"a;b\"; }",
    ] {
        let output = render(source, /*max_width*/ 100).unwrap();
        check_layout_width(source, &output);
    }
}

#[test]
fn sequence_arrows_preserve_sender_recipient_and_style() {
    for (operator, forward, reverse, dashed) in [
        ("->>", '▶', '◀', false),
        ("-->>", '▶', '◀', true),
        ("->", '─', '─', false),
        ("-->", '┄', '┄', true),
        ("-x", 'x', 'x', false),
        ("--x", 'x', 'x', true),
    ] {
        for (from, to, tip) in [
            ("A", "B", forward),
            ("B", "A", reverse),
            ("B", "B", reverse),
        ] {
            let output = render(
                &format!(
                    "sequenceDiagram; participant A; participant B; {from}{operator}{to}: msg"
                ),
                /*max_width*/ 100,
            )
            .unwrap();
            let rows = output
                .lines()
                .map(|line| line.chars().collect::<Vec<_>>())
                .collect::<Vec<_>>();
            let a = rows[1].iter().position(|ch| *ch == 'A').unwrap();
            let b = rows[1].iter().position(|ch| *ch == 'B').unwrap();
            let recipient = if to == "A" { a } else { b };
            let row = if from == to { 5 } else { 4 };
            assert_eq!(rows[row][recipient], tip, "{from}{operator}{to}");
            assert_eq!(rows[row].contains(&'┄'), dashed);
        }
    }
    let source = "sequenceDiagram; A->>B: say \"hello; B->>A: world\"";
    assert_eq!(
        render(source, /*max_width*/ 180).unwrap(),
        render(&source.replace(';', "\n"), /*max_width*/ 180).unwrap(),
    );
}

#[test]
fn canvas_limit_applies_even_with_unlimited_caller_width() {
    let graph = format!(
        "graph LR; {}",
        format!("A-->|{}|B;", "x".repeat(40)).repeat(24)
    );
    let sequence = format!(
        "sequenceDiagram; {} {}",
        (0..8)
            .map(|i| format!("participant P{i};"))
            .collect::<String>(),
        format!("P0->>P7: {};", "x".repeat(40)).repeat(64)
    );
    for source in [graph, sequence] {
        assert_eq!(
            render(&source, /*max_width*/ usize::MAX),
            Err(RenderError::Limit)
        );
    }
}

/// The extra rows created by wrapping count toward the same canvas budget.
#[test]
fn wrapped_messages_respect_the_canvas_limit() {
    let name = "界".repeat(20);
    let source = format!(
        "sequenceDiagram; participant A; participant B; participant C as {name}; participant D as {name}; {}",
        format!("A->>B: {name};").repeat(64)
    );
    assert_eq!(render(&source, 94), Err(RenderError::Limit));
    let output = render(&source, 118).unwrap();
    assert_eq!(output.matches('▶').count(), 64);
    assert!(output.lines().count() * 118 <= crate::MAX_CELLS);
}
