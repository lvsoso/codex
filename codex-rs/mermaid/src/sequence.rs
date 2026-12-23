//! Bounded sequence timelines with ordered messages and explicitly nested control fragments.

use super::RenderError;
use super::Span;
use super::draw::put_text;
use super::output::Cell;
use super::output::finish;
use super::parse::check_label;
use super::parse::identifier;
use unicode_width::UnicodeWidthChar;
use unicode_width::UnicodeWidthStr;

#[derive(Debug)]
enum Event {
    Message {
        from: usize,
        to: usize,
        text: String,
        dashed: bool,
        arrow: char,
    },
    Open(String),
    Branch(String),
    Close,
    Note {
        left: usize,
        right: usize,
        text: String,
    },
}

pub(super) fn render(body: &[&str], max_width: usize) -> Result<Vec<Vec<Span>>, RenderError> {
    let mut people: Vec<(String, String, bool)> = Vec::new();
    let mut events = Vec::new();
    let mut blocks = Vec::new();
    let mut frame_margin = 0;
    for &line in body {
        let mut rest = line;
        if let Some(after) = line
            .strip_prefix("participant ")
            .or_else(|| line.strip_prefix("actor "))
        {
            rest = after;
            let id = identifier(&mut rest)?;
            let label = if let Some(label) = rest.trim_start().strip_prefix("as ") {
                check_label(label)?;
                label
            } else if rest.trim().is_empty() {
                id
            } else {
                return Err(RenderError::Unsupported);
            };
            let index = participant(&mut people, id)?;
            if people[index].2 {
                return Err(RenderError::Unsupported);
            }
            people[index].1 = if line.starts_with("actor ") {
                format!("{label} (actor)")
            } else {
                label.to_owned()
            };
            people[index].2 = true;
            continue;
        }
        let event = if line == "end" {
            blocks.pop().ok_or(RenderError::Unsupported)?;
            Event::Close
        } else if let Some(text) = line.strip_prefix("else ") {
            let Some(("alt", branched)) = blocks.last_mut() else {
                return Err(RenderError::Unsupported);
            };
            if *branched {
                return Err(RenderError::Unsupported);
            }
            *branched = true;
            check_label(text)?;
            Event::Branch(format!("else {text}"))
        } else if let Some((kind @ ("loop" | "alt" | "opt" | "critical" | "break"), text)) =
            line.split_once(' ')
        {
            check_label(text)?;
            if blocks.len() == 4 {
                return Err(RenderError::Limit);
            }
            blocks.push((kind, false));
            frame_margin = frame_margin.max(blocks.len() * 2);
            Event::Open(format!("{kind} {text}"))
        } else if let Some(after) = line
            .strip_prefix("Note over ")
            .or_else(|| line.strip_prefix("note over "))
        {
            rest = after;
            let left = participant(&mut people, identifier(&mut rest)?)?;
            let right = if let Some(after) = rest.trim_start().strip_prefix(',') {
                rest = after;
                participant(&mut people, identifier(&mut rest)?)?
            } else {
                left
            };
            let text = rest
                .trim_start()
                .strip_prefix(':')
                .ok_or(RenderError::Unsupported)?
                .trim();
            check_label(text)?;
            Event::Note {
                left: left.min(right),
                right: left.max(right),
                text: format!("Note: {text}"),
            }
        } else {
            let from = participant(&mut people, identifier(&mut rest)?)?;
            rest = rest.trim_start();
            let mut operator = None;
            for (token, dashed, arrow) in [
                ("-->>", true, '▶'),
                ("->>", false, '▶'),
                ("-->", true, '┄'),
                ("->", false, '─'),
                ("--x", true, 'x'),
                ("-x", false, 'x'),
            ] {
                if let Some(after) = rest.strip_prefix(token) {
                    rest = after;
                    operator = Some((dashed, arrow));
                    break;
                }
            }
            let (dashed, arrow) = operator.ok_or(RenderError::Unsupported)?;
            let to = participant(&mut people, identifier(&mut rest)?)?;
            let text = rest
                .trim_start()
                .strip_prefix(':')
                .ok_or(RenderError::Unsupported)?
                .trim();
            check_label(text)?;
            Event::Message {
                from,
                to,
                text: text.to_owned(),
                dashed,
                arrow,
            }
        };
        if events.len() == 64 {
            return Err(RenderError::Limit);
        }
        events.push(event);
    }
    if !blocks.is_empty() || people.is_empty() {
        return Err(RenderError::Unsupported);
    }
    match draw(&people, &events, max_width, None) {
        Err(RenderError::TooWide) => draw(&people, &events, max_width, Some(frame_margin)),
        result => result,
    }
}

/// Keep the usual spacing when it fits. On retry, reserve only the frames in this diagram.
fn draw(
    people: &[(String, String, bool)],
    events: &[Event],
    max_width: usize,
    compact_margin: Option<usize>,
) -> Result<Vec<Vec<Span>>, RenderError> {
    let mut boxes = people
        .iter()
        .map(|(_, name, _)| name.width() + 4)
        .collect::<Vec<_>>();
    let text_width = events
        .iter()
        .map(|event| match event {
            Event::Message { text, .. }
            | Event::Note { text, .. }
            | Event::Open(text)
            | Event::Branch(text) => text.width(),
            Event::Close => 0,
        })
        .max()
        .unwrap_or(0);
    let mut left = compact_margin.unwrap_or(10);
    let mut gap = 0;
    if compact_margin.is_some() {
        // Five cells between lifelines fit a self-arrow or one double-width character.
        for size in &mut boxes {
            *size = (*size - 2).max(5);
        }
    } else {
        let box_width = boxes.iter().copied().max().unwrap_or(0);
        boxes.fill(box_width);
        gap = (box_width + 2).max(text_width + 4) - box_width;
    }
    let mut centers = boxes
        .iter()
        .map(|size| {
            let center = left + size / 2;
            left += size + gap;
            center
        })
        .collect::<Vec<_>>();
    let mut occupied = left - gap;
    let width = if let Some(margin) = compact_margin {
        // Measure rightward extensions before distributing spare columns between headers.
        for event in events {
            match *event {
                Event::Message { from, to, .. } if from == to => {
                    occupied = occupied.max(centers[from] + 5);
                }
                Event::Note { left, ref text, .. } => {
                    occupied = occupied.max(centers[left] + text.width() + 4);
                }
                _ => {}
            }
        }
        let spare = max_width
            .checked_sub(occupied + margin)
            .ok_or(RenderError::TooWide)?;
        let padding = usize::from(spare >= 2 * boxes.len());
        let extra = (spare - 2 * padding) / (centers.len() - 1).max(1);
        for (i, center) in centers.iter_mut().enumerate() {
            *center += padding + i * extra;
            boxes[i] += 2 * padding;
        }
        max_width
    } else {
        (occupied + 10).max(centers[people.len() - 1] + text_width + 14)
    };
    if width * (3 + 4 * events.len()) > super::MAX_CELLS {
        return Err(RenderError::Limit);
    }
    let mut rows = vec![vec![Cell::edge(' '); width]; 3];
    for (i, (_, name, _)) in people.iter().enumerate() {
        let box_width = boxes[i];
        let left = centers[i] - box_width / 2;
        let right = left + box_width - 1;
        rows[0][left] = Cell::node('┌');
        rows[0][right] = Cell::node('┐');
        rows[2][left] = Cell::node('└');
        rows[2][right] = Cell::node('┘');
        rows[0][left + 1..right].fill(Cell::node('─'));
        rows[2][left + 1..right].fill(Cell::node('─'));
        rows[1][left] = Cell::node('│');
        rows[1][right] = Cell::node('│');
        let inset = if compact_margin.is_some() {
            (box_width - name.width()) / 2
        } else {
            2
        };
        put_text(&mut rows[1], left + inset, name)?;
    }
    let mut depth = 0;
    for event in events {
        let mut lines = Vec::new();
        let count = if let Event::Message { from, to, text, .. } = event {
            let first = *from.min(to);
            let end = centers.get(first + 1).copied().unwrap_or(width - depth * 2);
            let space = end - centers[first];
            lines = wrap_message(text, space.saturating_sub(3))?;
            lines.len() + 2 + usize::from(from == to)
        } else {
            3
        };
        let top = rows.len();
        if (top + count) * width > super::MAX_CELLS {
            return Err(RenderError::Limit);
        }
        rows.extend((0..count).map(|_| {
            let mut row = vec![Cell::edge(' '); width];
            for x in &centers {
                row[*x] = Cell::edge('│');
            }
            for level in 0..depth {
                row[level * 2] = Cell::node('│');
                row[width - 1 - level * 2] = Cell::node('│');
            }
            row
        }));
        match *event {
            Event::Message {
                from,
                to,
                dashed,
                arrow,
                ..
            } => {
                let (a, b) = (centers[from], centers[to]);
                let arrow = if a >= b && arrow == '▶' {
                    '◀'
                } else {
                    arrow
                };
                let stroke = if dashed { '┄' } else { '─' };
                for (i, line) in lines.iter().enumerate() {
                    put_text(&mut rows[top + i], a.min(b) + 2, line)?;
                }
                let top = top + lines.len() - 1;
                if a == b {
                    rows[top + 1][a..a + 4].fill(Cell::edge(stroke));
                    rows[top + 1][a] = Cell::edge('├');
                    rows[top + 1][a + 4] = Cell::edge('┐');
                    rows[top + 2][a..a + 4].fill(Cell::edge(stroke));
                    rows[top + 2][a + 4] = Cell::edge('┘');
                    rows[top + 2][a] = Cell::edge(arrow);
                } else {
                    rows[top + 1][a.min(b)..=a.max(b)].fill(Cell::edge(stroke));
                    for x in &centers {
                        if *x > a.min(b) && *x < a.max(b) {
                            rows[top + 1][*x] = Cell::edge('┼');
                        }
                    }
                    rows[top + 1][a] = Cell::edge(if a < b { '├' } else { '┤' });
                    rows[top + 1][b] = Cell::edge(arrow);
                }
            }
            Event::Note {
                left,
                right,
                text: ref label,
            } => {
                let start = centers[left];
                let end = centers[right].max(start + label.width() + 3);
                rows[top][start..=end].fill(Cell::node('─'));
                rows[top + 2][start..=end].fill(Cell::node('─'));
                rows[top][start] = Cell::node('┌');
                rows[top][end] = Cell::node('┐');
                rows[top + 2][start] = Cell::node('└');
                rows[top + 2][end] = Cell::node('┘');
                rows[top + 1][start..=end].fill(Cell::node(' '));
                rows[top + 1][start] = Cell::node('│');
                rows[top + 1][end] = Cell::node('│');
                put_text(&mut rows[top + 1], start + 2, label)?;
            }
            Event::Open(ref label) | Event::Branch(ref label) => {
                let opening = !label.starts_with("else ");
                if opening {
                    depth += 1;
                }
                let left = (depth - 1) * 2;
                let right = width - 1 - left;
                if left + 2 + label.width() > right {
                    return Err(RenderError::TooWide);
                }
                rows[top][left..=right].fill(Cell::node('─'));
                rows[top][left] = Cell::node(if opening { '┌' } else { '├' });
                rows[top][right] = Cell::node(if opening { '┐' } else { '┤' });
                put_text(&mut rows[top], left + 2, label)?;
                for row in &mut rows[top + 1..top + 3] {
                    row[left] = Cell::node('│');
                    row[right] = Cell::node('│');
                }
            }
            Event::Close => {
                depth -= 1;
                let left = depth * 2;
                let right = width - 1 - left;
                rows[top][left..=right].fill(Cell::node('─'));
                rows[top][left] = Cell::node('└');
                rows[top][right] = Cell::node('┘');
                for row in &mut rows[top + 1..top + 3] {
                    row[left] = Cell::node(' ');
                    row[right] = Cell::node(' ');
                }
            }
        }
    }
    if rows.iter().any(|row| {
        row.iter()
            .rposition(|cell| cell.symbol != ' ')
            .is_some_and(|x| x >= max_width)
    }) {
        return Err(RenderError::TooWide);
    }
    Ok(finish(rows))
}

/// Prefer word and path boundaries, then split long runs by display width.
fn wrap_message(mut text: &str, columns: usize) -> Result<Vec<&str>, RenderError> {
    let mut lines = Vec::new();
    while !text.is_empty() {
        let mut used = 0;
        let mut end = text.len();
        let mut boundary = 0;
        for (i, ch) in text.char_indices() {
            used += UnicodeWidthChar::width(ch).ok_or(RenderError::Unsupported)?;
            if used > columns {
                end = if boundary == 0 { i } else { boundary };
                break;
            }
            if ch.is_whitespace() || i > boundary && matches!(ch, '/' | '-' | '，' | '、') {
                boundary = i + ch.len_utf8();
            }
        }
        if end == 0 {
            return Err(RenderError::TooWide);
        }
        lines.push(&text[..end]);
        text = &text[end..];
    }
    Ok(lines)
}

fn participant(people: &mut Vec<(String, String, bool)>, id: &str) -> Result<usize, RenderError> {
    if let Some(index) = people.iter().position(|(name, _, _)| name == id) {
        return Ok(index);
    }
    if people.len() == 8 {
        return Err(RenderError::Limit);
    }
    people.push((id.to_owned(), id.to_owned(), false));
    Ok(people.len() - 1)
}
