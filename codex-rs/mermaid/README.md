# codex-mermaid

Standalone, bounded Mermaid text renderer.
It uses the existing `unicode-width` dependency; no Mermaid runtime or new external
production dependency is needed.

## Supported subsets

| Family                            | Supported syntax                                                                                                                                                                                                                                                                                                                                                                                                                     |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `flowchart`, `graph`              | TD/TB (default), BT, LR, RL; rectangle `[label]`, decision `{label}`, stadium `([label])`, and cylinder `[(label)]` nodes; solid `-->`/`---`/`<-->` and dashed `-.->`/`-.-`/`<-.->` edges; pipe labels and directed infix labels (`-- text -->`, `-. text .->`, `-.引用.->`); `&` fan-out/fan-in, chains, branches, merges, loops; flat named `subgraph title` or `subgraph ID[title]` blocks closed by `end`, including edges between nodes in different groups |
| `sequenceDiagram`                 | Implicit participants, `participant`/`actor`, aliases, `->`, `->>`, `-->`, `-->>`, `-x`, `--x`, self-messages, `Note over A[,B]`, nested `loop`/`alt`/`opt`/`critical`/`break`, one labeled `else` per `alt`                                                                                                                                                                                                                         |
| `stateDiagram-v2`, `stateDiagram` | Flat states, `state "label" as ID`, descriptions, directed transitions with optional labels, initial/final `[*]`, direction declarations                                                                                                                                                                                                                                                                                             |
| `classDiagram`                    | `class ID`, multiline member bodies, `ID : member`, solid/dashed links, association, inheritance, composition, aggregation, dependency, realization, quoted endpoint cardinalities, relationship labels, direction declarations                                                                                                                                                                                                      |
| `erDiagram`                       | Entities, multiline attribute bodies, `type name [PK, FK, UK] ["comment"]`, all four endpoint cardinalities, identifying/non-identifying relationships, relationship labels, direction declarations                                                                                                                                                                                                                                  |

Identifiers start with a Unicode letter and may contain letters, numbers and
underscores. For example, `待提交 --> 待审批` and `订单 ||--o{ 明细 : 包含` work
without aliases. Compact dashed labels accept letters, numbers and underscores.

Full-line `%%` comments and semicolon-separated statements are supported outside
flowchart labels, quoted tokens, and class bodies. Sequence quotes are literal
text. Use newlines between class members, whose semicolons remain text.
Member and attribute bodies need separate statements for the opening brace,
each member and the closing brace (for example, `class Order {` followed by
member lines and a final `}`). Class member
text is retained in one compartment, including visibility, signatures, and
return types. ER attribute types and names use the identifier grammar above.

Flowchart node and edge labels may be enclosed in double quotes. Literal
ampersands are supported in labels, as is printable punctuation after parsing.
Quotes protect flowchart label delimiters such as brackets, pipes, and
semicolons. Flowchart node and edge labels support `<br>`, `<br/>`, and `<br />` as
line breaks. Other HTML and entity escapes remain unsupported.

Flowcharts accept single-node styles such as `style A fill:#10a37f,stroke-width:2px`.
The renderer validates `fill`, `stroke`, and `color` as 3-, 4-, 6-, or 8-digit hex
values and `stroke-width` as a non-negative integer followed by `px`. The terminal
theme controls the appearance. A style counts as a reference to its target node
and must be the last statement on its line.

These are explicit subsets, not complete Mermaid compatibility. Compound states,
nested flowchart subgraphs, edges to subgraph IDs, subgraph-local directions,
other shapes, sequence activation and parallel fragments,
other styling, front matter, directives, other HTML, escapes, combining/zero-width characters,
and ligatures with non-additive widths return errors. Callers should retain source
on any error; the library never returns a partial diagram.

## Layout and notation

Graph nodes appear in declaration or first-reference order.
Each edge has distinct endpoints. Flowcharts with more than 16 nodes or 24 edges
reuse lanes for disjoint paths. Crossings use `╪` and never join routes.
Decisions use `◇` inside a box. Stadiums have rounded corners and cylinders add
a horizontal rim above the label. Horizontal layouts reserve a text gutter for
every endpoint. The renderer tries the requested direction first. In auto mode,
an overflowing horizontal flowchart retries vertically (`LR` as `TD`, `RL` as
`BT`). This preserves the original source and each edge's start and end nodes.

Class links use arrows into the referenced class, `◁`/`△` for inheritance/realization,
`◆` for composition, and `◇` for aggregation. Endpoint cardinalities appear in
parentheses next to the appropriate class or entity. ER cardinalities are written
as `1`, `0..1`, `1..many`, or `0..many`. Both `|o` and `o|` mean `0..1` at either end.
Solid ER links are identifying. Dashed links are non-identifying. Class members,
ER keys and comments appear as readable text.

Sequence messages retain chronological order. `->>`/`-->>` use `▶`/`◀` arrowheads,
`->`/`-->` have no arrowhead, and `-x`/`--x` use a cross endpoint. Solid and dashed
strokes remain distinct. Lifelines crossed by a message use `┼`; this is not a recipient.
Control fragments have nested frames and explicit branch labels. Notes span their
named participants. If the standard layout is too wide, the renderer sizes each
participant box to its name and removes padding as needed. Messages wrap between
lifelines, preferably at word and path boundaries. Long runs wrap by terminal
display width. States use separate `● initial` and `◎ final` nodes.

## Terminal flowchart settings

Use `/mermaid` to see the current scale, both limits and the available message
width in terminal columns. Tab completes preset names. Changes redraw the
conversation and apply to all chats in this process. Restarting restores auto.

| Command | Maximum nodes | Maximum edges |
| --- | ---: | ---: |
| `/mermaid auto` or `/mermaid reset` | 128 | 256 |
| `/mermaid small` | 16 | 24 |
| `/mermaid medium` | 64 | 128 |
| `/mermaid large` | 128 | 256 |
| `/mermaid 96 192` (example) | 96 | 192 |

Custom limits accept two integers from 1 to 128 and 1 to 256 respectively.
Every scale checks the actual layout against the available width. Only auto
can rotate a flowchart or retry a vertical layout with shared lanes. Sequence
messages wrap independently of the flowchart scale. Resizing the terminal
recalculates the layout. Diagrams that still do not fit retain their original
source. Use `/raw off` to leave raw mode.

## Limits and evaluation

All inputs are limited to 16 KiB. The standalone `render` and `render_spans`
functions use medium limits. `render_spans_with_scale` accepts a `FlowchartScale`.
Flowcharts count distinct nodes and edges after expanding `&` groups. Each group
allows up to the larger of the two limits in node references. State, class, and
ER diagrams allow 16 nodes, 24 edges, and 16 members per node.
Sequences allow 8 participants, 64 events (including fragment boundaries),
and 4 fragment levels. Identifiers and individual label lines are limited to
40 display cells. Rendered canvases are capped at 65,536 cells,
independent of the caller's maximum width. The library performs no I/O.

From `codex-rs`, preview a file, optionally specifying the available width:

```sh
cargo run -p codex-mermaid --example render -- 180 < diagram.mmd
```

Run `just test -p codex-mermaid --lib`. Coverage includes complex snapshots for every
family, relationship endpoints, all ER cardinalities, width/error bounds,
truncated input, and reconstruction of every edge in all 512 directed three-node
graphs in each of the four layout directions.

`render_spans` returns the same layout as lines of semantic `Node`, `Edge`, and
`Text` spans. Callers apply their own theme; the crate never emits ANSI escapes.
