//! Bounded, terminal-native Mermaid diagram prototype.
//!
//! Supports flowcharts, sequences, states, classes, and entity relationships.
//! Graph edges have distinct endpoints and never share segments. Crossings never join routes.
//! Unsupported syntax and outputs exceeding the caller's width return errors, leaving source
//! fallback to the caller. This crate performs no I/O and does not depend on a Mermaid implementation.

mod draw;
mod output;
mod parse;
mod relations;
mod sequence;
mod state;
mod syntax;

pub use output::Role;
pub use output::Span;
use std::fmt;

const MAX_SOURCE: usize = 16 * 1024;
const MAX_NODES: usize = 16;
const MAX_EDGES: usize = 24;
const MAX_LABEL: usize = 40;
const MAX_CELLS: usize = 64 * 1024;

/// Flowchart limits. Every scale still respects the input, width and canvas bounds.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum FlowchartScale {
    /// Allow the largest graphs and try tighter routing if the usual layout is too wide.
    #[default]
    Auto,
    Small,
    Medium,
    Large,
    Custom {
        nodes: usize,
        edges: usize,
    },
}

impl FlowchartScale {
    /// Maximum distinct nodes and expanded edges, respectively.
    pub fn limits(self) -> (usize, usize) {
        match self {
            Self::Small => (MAX_NODES, MAX_EDGES),
            Self::Medium => (64, 128),
            Self::Large | Self::Auto => (128, 256),
            Self::Custom { nodes, edges } => (nodes, edges),
        }
    }

    /// Custom limits may narrow either bound, but cannot disable it.
    pub fn is_valid(self) -> bool {
        let (nodes, edges) = self.limits();
        let (max_nodes, max_edges) = Self::Large.limits();
        (1..=max_nodes).contains(&nodes) && (1..=max_edges).contains(&edges)
    }
}

/// A diagram cannot be faithfully represented by this bounded prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderError {
    /// Syntax or text is outside the explicitly supported subset.
    Unsupported,
    /// A source, diagram, label, or canvas limit was exceeded.
    Limit,
    /// The complete diagram exceeds the supplied display width.
    TooWide,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "unsupported Mermaid syntax or label",
            Self::Limit => "diagram exceeds prototype limits",
            Self::TooWide => "diagram exceeds available display width",
        })
    }
}

impl std::error::Error for RenderError {}

/// Render a bounded subset of Mermaid as plain Unicode text.
///
/// Supports flowcharts, sequence diagrams, flat state diagrams, class diagrams, and ER diagrams.
/// See the crate README for each grammar and its limits. Unknown syntax, unsafe terminal text,
/// and diagrams exceeding `max_width` return errors; no partial result is returned.
pub fn render(source: &str, max_width: usize) -> Result<String, RenderError> {
    Ok(render_spans(source, max_width)?
        .into_iter()
        .map(|line| line.into_iter().map(|span| span.text).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Render the same bounded diagram as lines of semantic spans for caller-provided styling.
pub fn render_spans(source: &str, max_width: usize) -> Result<Vec<Vec<Span>>, RenderError> {
    render_spans_with_scale(source, max_width, FlowchartScale::Medium)
}

/// Apply a caller-selected scale to flowcharts only. Other diagram families keep their limits.
pub fn render_spans_with_scale(
    source: &str,
    max_width: usize,
    scale: FlowchartScale,
) -> Result<Vec<Vec<Span>>, RenderError> {
    if source.len() > MAX_SOURCE {
        return Err(RenderError::Limit);
    }
    let statements = syntax::statements(source)?;
    let (header, body) = statements.split_first().ok_or(RenderError::Unsupported)?;
    match *header {
        "sequenceDiagram" => sequence::render(body, max_width),
        "stateDiagram-v2" | "stateDiagram" | "classDiagram" | "erDiagram" => {
            draw::render(
                &relations::parse(header, body)?,
                max_width,
                /*compact*/ false,
            )
        }
        _ => {
            let mut graph = parse::parse(scale, header, body)?;
            let mut compact = graph.nodes.len() > MAX_NODES || graph.edges.len() > MAX_EDGES;
            loop {
                let result = draw::render(&graph, max_width, compact);
                if scale != FlowchartScale::Auto || !matches!(result, Err(RenderError::TooWide)) {
                    break result;
                }
                // Sharing lanes saves columns only after rotating the chart vertically.
                match graph.direction {
                    Direction::Right => graph.direction = Direction::Down,
                    Direction::Left => graph.direction = Direction::Up,
                    _ if !compact => compact = true,
                    _ => break result,
                }
            }
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Direction {
    #[default]
    Down,
    Up,
    Right,
    Left,
}

impl Direction {
    fn parse(text: &str) -> Result<Self, RenderError> {
        match text {
            "TD" | "TB" => Ok(Self::Down),
            "BT" => Ok(Self::Up),
            "LR" => Ok(Self::Right),
            "RL" => Ok(Self::Left),
            _ => Err(RenderError::Unsupported),
        }
    }
}

/// Node shapes supported by the terminal renderer.
#[derive(Debug, PartialEq, Eq)]
enum Shape {
    /// A rectangular node, such as `A[Work]`.
    Rectangle,
    /// A decision node (`A{Done?}`), rendered with a `◇` marker inside a box.
    Decision,
    /// A stadium node (`A([Start])`), rendered as a box with rounded corners.
    Stadium,
    /// A database cylinder (`A[(Data)]`) with a rim above the label.
    Cylinder,
}

#[derive(Debug, PartialEq, Eq)]
struct Node {
    id: String,
    label: String,
    shape: Shape,
    declared: bool,
    members: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct Edge {
    from: usize,
    to: usize,
    label: String,
    target_label: String,
    source_tip: char,
    target_tip: char,
    dashed: bool,
}

impl Edge {
    fn directed(from: usize, to: usize, label: String) -> Self {
        Self {
            from,
            to,
            label,
            target_label: String::new(),
            source_tip: '─',
            target_tip: '◄',
            dashed: false,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Subgraph {
    id: String,
    label: String,
    nodes: Vec<usize>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Graph {
    direction: Direction,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    subgraphs: Vec<Subgraph>,
}

impl Graph {
    fn node(&mut self, id: &str) -> Result<usize, RenderError> {
        self.node_with_limit(id, MAX_NODES)
    }

    /// Resolve references even when all available node slots are in use.
    fn node_with_limit(&mut self, id: &str, limit: usize) -> Result<usize, RenderError> {
        if let Some(index) = self.nodes.iter().position(|node| node.id == id) {
            return Ok(index);
        }
        if self.nodes.len() >= limit {
            return Err(RenderError::Limit);
        }
        self.nodes.push(Node {
            id: id.to_owned(),
            label: id.to_owned(),
            shape: Shape::Rectangle,
            declared: false,
            members: Vec::new(),
        });
        Ok(self.nodes.len() - 1)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
