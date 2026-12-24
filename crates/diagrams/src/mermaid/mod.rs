//! Mermaid. The crate `mermaid-svg` reads all of it and lays out what consists of boxes and arrows; its labels are fitted
//! before, its colours come from the page. Where it cuts long texts or lets them run into each other (sequences, pies,
//! timelines, journeys, boards, git graphs, quadrants, charts) the drawing is made here.

mod board;
mod bounds;
mod cell;
pub mod figure;
mod fit;
mod git;
mod plan;
mod quadrant;
mod recolour;
mod sequence;
pub mod turn;
mod uml;

use mermaid_svg::{
    ParseError, SyntaxKind, Theme,
    ast::{Diagram, PieDiagram},
    parse_with_meta, render_diagram_with,
};

use crate::{
    Drawing, Mistake, Style,
    paint::hex,
    pie,
    svg::{Tools, Type, num, wrap},
    text::lines,
    vega,
};

pub fn draw(source: &str, style: &Style) -> Result<Drawing, Mistake> {
    let source = &join_quotes(source);
    if let Some(line) = crossed(source) {
        return Err(Mistake::at(
            line,
            "a bracket is closed before it is opened",
            "скобка закрыта раньше, чем открыта",
        ));
    }
    bounds::source(source)?;
    let (diagram, meta) = parse_with_meta(source).map_err(|error| mistake(error, source))?;
    graph(diagram, meta.title.as_deref(), style)
}

/// A text in quotes may go over several lines, but the crate reads line by line: such lines become one. The lines after
/// them keep their numbers.
fn join_quotes(source: &str) -> String {
    const WORDS: [&str; 8] =
        ["flowchart", "graph", "mindmap", "block", "block-beta", "classDiagram", "stateDiagram", "stateDiagram-v2"];
    let mut lines = source.lines();
    if !source.split_whitespace().any(|word| WORDS.contains(&word)) {
        return source.to_string();
    }
    let mut out = String::with_capacity(source.len() + 16);
    let open = |line: &str| line.matches('"').count() % 2 == 1 && !line.trim_start().starts_with("%%");
    while let Some(line) = lines.next() {
        out.push_str(line);
        if open(line)
            && let Some(more) = lines.clone().take(20).position(open)
        {
            for next in lines.by_ref().take(more + 1) {
                out.push_str("<br/>");
                out.push_str(next.trim());
            }
            out.extend(std::iter::repeat_n('\n', more + 1));
        }
        out.push('\n');
    }
    out
}

/// In a few diagrams the crate falls over a bracket that is closed before it is opened. A panic would be caught, but not in
/// a build that ends the program with it. Tells the line with such a bracket.
fn crossed(source: &str) -> Option<usize> {
    let mut words = source.lines().map(str::trim);
    let radar = words.find_map(|line| match line {
        line if line.starts_with("architecture") => Some(false),
        line if line.starts_with("radar") => Some(true),
        _ => None,
    })?;
    if !radar {
        let wrong = |line: &str, open: char, close: char| match (line.find(open), line.find(close)) {
            (Some(open), Some(close)) => close < open,
            _ => false,
        };
        return source.lines().position(|line| wrong(line, '(', ')') || wrong(line, '[', ']'));
    }
    let wrong = |part: &str| matches!((part.find('['), part.rfind(']')), (Some(open), Some(close)) if close < open);
    source.lines().position(|line| {
        let line = line.trim();
        if line.starts_with("curve") {
            return wrong(line.split('{').next().unwrap_or_default());
        }
        // The list of axes is cut at the commas outside of quotes and brackets.
        let (mut quoted, mut deep, mut start) = (false, 0, 0);
        let commas = line.char_indices().filter(|(_, letter)| {
            match letter {
                '"' => quoted = !quoted,
                '(' | '[' | '{' if !quoted => deep += 1,
                ')' | ']' | '}' if !quoted => deep -= 1,
                ',' => return !quoted && deep == 0,
                _ => {}
            }
            false
        });
        let ends: Vec<usize> = commas.map(|(at, _)| at).chain([line.len()]).collect();
        line.starts_with("axis") && ends.into_iter().any(|end| wrong(&line[std::mem::replace(&mut start, end)..end]))
    })
}

/// Whether nothing would be seen.
fn is_empty(diagram: &Diagram) -> bool {
    match diagram {
        Diagram::Flowchart(chart) => chart.nodes.is_empty(),
        Diagram::State(chart) => chart.states.is_empty(),
        Diagram::Class(chart) => chart.classes.is_empty(),
        Diagram::Er(chart) => chart.entities.is_empty(),
        Diagram::Gantt(chart) => chart.sections.iter().all(|section| section.tasks.is_empty()),
        Diagram::Mindmap(chart) => chart.root.is_none(),
        Diagram::GitGraph(chart) => chart.events.is_empty(),
        Diagram::Requirement(chart) => chart.requirements.is_empty() && chart.elements.is_empty(),
        Diagram::Sankey(chart) => chart.links.is_empty(),
        Diagram::Radar(chart) => chart.axes.is_empty(),
        Diagram::Packet(chart) => chart.fields.is_empty(),
        Diagram::C4(chart) => chart.elements.is_empty(),
        Diagram::Block(chart) => chart.items.is_empty(),
        Diagram::Architecture(chart) => chart.services.is_empty(),
        Diagram::Treemap(chart) => chart.root.is_empty(),
        Diagram::XyChart(chart) => chart.series.iter().all(|series| series.values.is_empty()),
        _ => false,
    }
}

fn mistake(error: ParseError, source: &str) -> Mistake {
    match error {
        ParseError::Syntax { kind, message, line } => syntax(kind, &message, line_of(source, line.saturating_sub(1))),
        ParseError::UnknownDiagramType(word) => {
            let word: String = word.chars().take(40).collect();
            let line = source.lines().position(|line| line.trim_start().starts_with(&word));
            let mistake = Mistake::new(
                &format!("Mermaid diagrams of the kind {word} are not supported"),
                &format!("схемы Mermaid вида {word} не поддерживаются"),
            );
            Mistake { line, ..mistake }
        }
        ParseError::Empty => Mistake::empty(),
        _ => Mistake::failed(),
    }
}

/// The crate says what is wrong in English only.
pub fn syntax(kind: SyntaxKind, message: &str, line: usize) -> Mistake {
    let russian = match kind {
        SyntaxKind::MissingHeader => "первая строка должна называть вид схемы",
        SyntaxKind::InvalidNumber => "здесь не читается число",
        SyntaxKind::Unclosed => "скобка, кавычка или блок не закрыты",
        SyntaxKind::Malformed => "в этой строке чего-то не хватает или что-то лишнее",
        _ => "эту строку не получается прочитать",
    };
    Mistake::at(line, message, russian)
}

/// The crate takes settings and titles out before it counts lines; this finds the line in the whole source.
fn line_of(source: &str, counted: usize) -> usize {
    let mut until = "";
    let kept = source.lines().enumerate().filter(|(at, line)| {
        let line = line.trim();
        if !until.is_empty() {
            if line.ends_with(until) {
                until = "";
            }
            return false;
        }
        let ends = match line {
            "---" if *at == 0 => "---",
            line if line.starts_with("%%{") => "}%%",
            line if line.starts_with("accDescr") && line.contains('{') => "}",
            _ => return !line.starts_with("accTitle:") && !line.starts_with("accDescr:"),
        };
        if *at == 0 && line == "---" || !line.ends_with(ends) {
            until = ends;
        }
        false
    });
    let last = source.lines().count().saturating_sub(1);
    kept.map(|(at, _)| at).nth(counted).unwrap_or(last)
}

/// Draws what has been read. The other languages come here too, with a tree of their own making.
pub fn graph(mut diagram: Diagram, title: Option<&str>, style: &Style) -> Result<Drawing, Mistake> {
    if is_empty(&diagram) {
        return Err(Mistake::empty());
    }
    bounds::diagram(&mut diagram)?;
    let tools = Tools::new(style);
    match &diagram {
        Diagram::Sequence(chart) => {
            let chart = sequence::chart(chart);
            if chart.people.is_empty() {
                return Err(Mistake::empty());
            }
            return Ok(crate::sequence::draw(&chart, style));
        }
        Diagram::Pie(chart) => return pie(chart, &tools),
        Diagram::XyChart(chart) => return vega::chart(&turn::chart(chart), false, style),
        Diagram::Timeline(chart) if !matches!(chart.direction.as_deref(), Some("TB" | "TD" | "BT")) => {
            return board::timeline(chart, &tools);
        }
        Diagram::GitGraph(chart) => return git::draw(chart, &tools),
        Diagram::Quadrant(chart) => return quadrant::draw(chart, &tools),
        Diagram::Journey(chart) => return board::journey(chart, &tools),
        Diagram::Kanban(chart) => return board::kanban(chart, &tools),
        Diagram::Requirement(chart) => diagram = Diagram::Class(turn::classes(chart, &tools)),
        _ => {}
    }
    if let Diagram::Gantt(chart) = &mut diagram {
        plan::calm(chart, &tools)?;
    }
    let mut care = recolour::Care::default();
    if let Diagram::Class(chart) = &diagram {
        let (chart, own) = uml::turn(chart, title, &tools);
        (diagram, care.uml) = (Diagram::Flowchart(chart), Some(own));
    }
    care.notes = fit::fit(&mut diagram, &tools);
    let svg =
        render_diagram_with(&diagram, &theme(&diagram, &tools)).map_err(|_| Mistake::failed())?;
    let titled = matches!(
        diagram,
        Diagram::State(_)
            | Diagram::Er(_)
            | Diagram::Mindmap(_)
            | Diagram::Sankey(_)
            | Diagram::Block(_)
            | Diagram::Architecture(_)
    );
    care.rim = matches!(diagram, Diagram::Architecture(_));
    care.tight = matches!(diagram, Diagram::Sankey(_));
    care.cells = match diagram {
        Diagram::Treemap(_) => Some(cell::Cells::Treemap),
        Diagram::Packet(_) => Some(cell::Cells::Packet),
        Diagram::Architecture(_) => Some(cell::Cells::Tiles),
        _ => None,
    };
    finish(&svg, title.filter(|_| titled), &care, &tools)
}

fn pie(chart: &PieDiagram, tools: &Tools) -> Result<Drawing, Mistake> {
    let parts: Vec<pie::Part> = chart
        .entries
        .iter()
        .map(|entry| {
            let name = lines(&entry.label).join(" ");
            let name = if chart.show_data { format!("{name} [{}]", num(entry.value as f32)) } else { name };
            pie::Part { name, value: entry.value, colour: None }
        })
        .collect();
    let hole = chart.donut_hole.unwrap_or(0.0) as f32;
    pie::draw(chart.title.as_deref().unwrap_or_default(), &parts, hole, tools)
}

fn theme(diagram: &Diagram, tools: &Tools) -> Theme {
    let paint = &tools.paint;
    let own = |colour| hex(colour).into();
    // A radar draws lines with them and thins the ground itself.
    let full = matches!(diagram, Diagram::Radar(_));
    let wash = |at| recolour::sure(if full { paint.hue(at) } else { paint.wash(at) }).into();
    let washes: Vec<_> = (0..12).map(wash).collect();
    let hues: Vec<_> = (0..12).map(|at| own(paint.hue(at))).collect();
    Theme {
        fg: own(paint.ink),
        fg_muted: own(paint.soft),
        bg: own(paint.paper),
        actor_fill: own(paint.panel),
        actor_stroke: own(paint.edge),
        actor_text_color: Some(own(paint.ink)),
        lifeline: own(paint.edge),
        arrow_stroke: own(paint.wire),
        signal_text_color: Some(own(paint.ink)),
        note_fill: own(paint.note),
        note_stroke: own(paint.note_edge),
        activation_fill: own(paint.panel),
        activation_stroke: own(paint.edge),
        frame_label_fill: own(paint.panel),
        title_color: Some(own(paint.ink)),
        flow_node_fill: own(paint.panel),
        flow_node_stroke: own(paint.edge),
        flow_edge_stroke: own(paint.wire),
        flow_label_bg: own(paint.paper),
        flow_cluster_fill: own(paint.group),
        flow_cluster_stroke: own(paint.grid),
        cscale_palette: washes.into(),
        pie_palette: hues.clone().into(),
        git_palette: hues.clone().into(),
        xychart_palette: hues.into(),
        pie_stroke: Some(own(paint.paper)),
        pie_opacity: None,
        today_line_color: Some(own(paint.accent)),
        commit_label_color: Some(own(paint.soft)),
        tag_label_color: Some(own(paint.ink)),
        font_family: tools.style.font.clone().into(),
        font_size: crate::svg::BASE as f64,
        responsive: false,
        ..Theme::default()
    }
}

/// Where a drawing of bars may end: as far behind the last one as the first one is from the left.
fn right_edge(body: &str) -> Option<f32> {
    let number = |bar: &str, key: &str| bar.split(key).nth(1)?.split('"').next()?.parse::<f32>().ok();
    let bars = body.split("<rect ").skip(1);
    let bars = bars.filter_map(|bar| Some((number(bar, "x=\"")?, number(bar, "width=\"")?)));
    let (left, right) = bars.fold((f32::MAX, 0f32), |(left, right), (x, wide)| (x.min(left), right.max(x + wide)));
    (left <= right).then_some(left + right)
}

/// Takes the drawing out of the finished SVG, cleans it and puts it into one of ours.
fn finish(svg: &str, title: Option<&str>, care: &recolour::Care, tools: &Tools) -> Result<Drawing, Mistake> {
    let whole = || -> Option<(f32, f32, &str)> {
        let head = svg.get(..svg.find('>')?)?;
        let size = head.split("viewBox=\"").nth(1)?.split('"').next()?;
        let mut size = size.split(' ').skip(2).map(|part| part.parse::<f32>().ok());
        let body = svg[head.len() + 1..].strip_suffix("</svg>")?;
        Some((size.next()??, size.next()??, body))
    };
    let Some((width, height, body)) = whole() else {
        return Err(Mistake::failed());
    };
    if !width.is_finite() || !height.is_finite() {
        return Err(Mistake::too_large());
    }
    let width = if care.tight { right_edge(body).map_or(width, |edge| edge.min(width)) } else { width };
    let body = recolour::recolour(body, care, tools);
    let title = title.map(|title| lines(title).join(" ")).filter(|title| !title.is_empty());
    let Some(title) = title else {
        return Ok(wrap(&body, width, height, &tools.style));
    };
    let wide = tools.face.width(&title, 16.0, true) + 24.0;
    let mut canvas = crate::svg::Canvas::default();
    let whole = width.max(wide);
    canvas.text(whole / 2.0, 26.0, &title, Type::new(16.0, tools.paint.ink).middle().bold());
    let body = format!("{}<g transform=\"translate({} 30)\">{body}</g>", canvas.body, num((whole - width) / 2.0));
    Ok(wrap(&body, whole, height + 30.0, &tools.style))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paper_ends_behind_the_last_bar() {
        let bars = "<rect x=\"30\" y=\"0\" width=\"10\" height=\"9\" stroke-width=\"1\"/><rect x=\"300\" y=\"0\" width=\"10\"/>";
        assert_eq!(right_edge(bars), Some(340.0));
        assert_eq!(right_edge("<path/>"), None);
    }
}
