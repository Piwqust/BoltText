//! What is too much for one picture. The crate draws whatever it is told to: a packet of four billion bits, a radar with
//! as many rings or groups in groups without end would fill the memory of the computer long before the time is up.

use mermaid_svg::ast::{BlockItem, C4Element, Diagram, MindmapNode, TreemapNode};

use crate::Mistake;

/// Mermaid itself stops at five hundred lines.
const LINKS: usize = 1000;
const THINGS: usize = 1500;
/// `a & b --> c & d` is four lines in one.
const PAIRS: usize = 20_000;
const DEEP: usize = 60;
/// As in Mermaid.
const BITS: u32 = 10_000;

/// Looks at the source before it is read: groups in groups, and lines from many to many, take far more room than their
/// text.
pub fn source(source: &str) -> Result<(), Mistake> {
    let first = |line: &str| line.split([' ', '\t', ';', ':', '{']).next().unwrap_or_default().to_string();
    let head = source.lines().map(|line| first(line.trim())).find(|word| {
        matches!(
            word.as_str(),
            "flowchart" | "flowchart-elk" | "graph" | "sequenceDiagram" | "block" | "block-beta" | "zenuml"
        ) || ["stateDiagram", "classDiagram", "C4"].iter().any(|kind| word.starts_with(kind))
    });
    let Some(head) = head else { return Ok(()) };
    let flow = matches!(head.as_str(), "flowchart" | "flowchart-elk" | "graph");
    let (mut deep, mut pairs) = (0usize, 0usize);
    for (at, line) in source.lines().enumerate() {
        // Several statements may share a line in a flowchart only.
        for part in line.split(|letter: char| flow && letter == ';').map(str::trim) {
            let (opens, closes) = match head.as_str() {
                _ if flow => ((first(part) == "subgraph") as usize, (part == "end") as usize),
                "sequenceDiagram" => {
                    const WORDS: [&str; 9] =
                        ["loop", "alt", "opt", "par", "par_over", "critical", "break", "rect", "box"];
                    (WORDS.contains(&first(part).as_str()) as usize, (part == "end") as usize)
                }
                "block" | "block-beta" => {
                    ((part == "block" || part.starts_with("block:")) as usize, (part == "end") as usize)
                }
                _ => (part.matches('{').count(), part.matches('}').count()),
            };
            deep = (deep + opens).saturating_sub(closes);
            if deep > DEEP {
                return Err(Mistake::too_deep(at));
            }
            if flow {
                pairs += (part.matches('&').count() / 2 + 1).pow(2);
            }
        }
    }
    if pairs > PAIRS { Err(Mistake::too_large()) } else { Ok(()) }
}

/// Looks at what has been read, and brings the numbers that say how large something is down to what can be seen.
pub fn diagram(diagram: &mut Diagram) -> Result<(), Mistake> {
    let (things, links) = match diagram {
        Diagram::Flowchart(chart) => (chart.nodes.len() + chart.subgraphs.len(), chart.edges.len()),
        Diagram::State(chart) => (chart.states.len(), chart.transitions.len()),
        Diagram::Class(chart) => {
            (chart.classes.len() + chart.namespaces.len() + chart.notes.len(), chart.relations.len())
        }
        Diagram::Er(chart) => (chart.entities.len(), chart.relations.len()),
        Diagram::Requirement(chart) => (chart.requirements.len() + chart.elements.len(), chart.relations.len()),
        Diagram::C4(chart) => (people(&chart.elements), chart.relations.len()),
        Diagram::Architecture(chart) => {
            (chart.services.len() + chart.junctions.len() + chart.groups.len(), chart.edges.len())
        }
        Diagram::Sankey(chart) => (0, chart.links.len()),
        Diagram::Mindmap(chart) => (chart.root.as_ref().map_or(0, branches), 0),
        Diagram::Treemap(chart) => (chart.root.iter().map(leaves).sum(), 0),
        Diagram::Block(chart) => {
            chart.columns = chart.columns.map(|columns| columns.clamp(1, 1000));
            blocks(&mut chart.items)
        }
        // Every line of a chart is a layer of its own later on.
        Diagram::XyChart(chart) => (chart.series.len() * 30, 0),
        Diagram::Radar(chart) => {
            chart.ticks = chart.ticks.map(|ticks| ticks.clamp(1, 20));
            for (size, most) in [
                (&mut chart.width, 4000.0),
                (&mut chart.height, 4000.0),
                (&mut chart.margin_top, 1000.0),
                (&mut chart.margin_bottom, 1000.0),
                (&mut chart.margin_left, 1000.0),
                (&mut chart.margin_right, 1000.0),
                (&mut chart.axis_scale_factor, 10.0),
                (&mut chart.curve_tension, 1.0),
            ] {
                *size = size.filter(|size| size.is_finite()).map(|size| size.clamp(0.0, most));
            }
            (chart.axes.len() * 15 + chart.curves.len() * 15, 0)
        }
        Diagram::Packet(chart) => {
            if chart.fields.iter().any(|field| field.end >= BITS) {
                return Err(Mistake::new("a packet has 10 000 bits at most", "в пакете не больше 10 000 битов"));
            }
            let config = &mut chart.config;
            config.bits_per_row = config.bits_per_row.clamp(1, 512);
            config.bit_width = config.bit_width.clamp(1.0, 200.0);
            config.row_height = config.row_height.clamp(4.0, 400.0);
            config.padding_x = config.padding_x.clamp(0.0, 400.0);
            config.padding_y = config.padding_y.clamp(0.0, 400.0);
            (0, 0)
        }
        _ => (0, 0),
    };
    if things > THINGS || links > LINKS { Err(Mistake::too_large()) } else { Ok(()) }
}

fn people(all: &[C4Element]) -> usize {
    all.iter().map(|one| 1 + people(&one.members)).sum()
}

fn branches(node: &MindmapNode) -> usize {
    1 + node.children.iter().map(branches).sum::<usize>()
}

fn leaves(node: &TreemapNode) -> usize {
    1 + node.children.iter().map(leaves).sum::<usize>()
}

/// How many blocks and lines there are.
fn blocks(items: &mut [BlockItem]) -> (usize, usize) {
    let (mut things, mut links) = (0, 0);
    for item in items {
        match item {
            BlockItem::Block(block) => {
                block.span = block.span.clamp(1, 100);
                things += 1;
            }
            BlockItem::Space(wide) => *wide = (*wide).min(1000),
            BlockItem::Edge(_) => links += 1,
            BlockItem::Group(group) => {
                group.span = group.span.clamp(1, 100);
                group.columns = group.columns.map(|columns| columns.clamp(1, 1000));
                let inside = blocks(&mut group.items);
                things += 1 + inside.0;
                links += inside.1;
            }
            _ => {}
        }
    }
    (things, links)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use crate::{Kind, draw, tests::light};

    /// Each of these would take gigabytes.
    #[test]
    fn small_texts_that_ask_for_much() {
        let many = |text: &str, count: usize| text.repeat(count);
        let cases = [
            "packet-beta\n0-4000000000: \"x\"".to_string(),
            "packet-beta\n0-4294967295: \"x\"\n+5: \"y\"".into(),
            "---\nconfig:\n  packet:\n    bitsPerRow: 4000000000\n---\npacket-beta\n0-7: \"x\"".into(),
            "radar-beta\naxis a, b, c\ncurve x{1, 2, 3}\nticks 4000000000".into(),
            format!("radar-beta\naxis {}z\n{}", many("a, ", 10_000), many("curve a{1}\n", 5000)),
            "block-beta\ncolumns 9000000000\na:9000000000 space:9000000000 b".into(),
            format!("block-beta\n{}", many("block\n", 12_000)),
            format!("flowchart LR\n{}a --> {}a", many("a & ", 10_000), many("a & ", 10_000)),
            format!("flowchart LR\n{}", many("subgraph a\n", 8000)),
            format!("xychart-beta\nx-axis [{}a]\n{}", many("a, ", 10_000), many("line [1]\n", 5000)),
            format!("xychart-beta\nx-axis [{}a]\nline [1]", many("a, ", 30_000)),
            format!(
                "gantt\ndateFormat YYYY-MM-DD\ntickInterval 1day\nsection a\nx: 2024-01-01, 3000d\n{}",
                many("y: 3000d\n", 5000)
            ),
        ];
        for source in cases {
            let head: String = source.chars().take(60).collect();
            let start = Instant::now();
            match draw(Kind::Mermaid, &source, &light()) {
                Ok(drawing) => assert!(drawing.svg.len() < 2 << 20, "{head}: {} bytes", drawing.svg.len()),
                Err(mistake) => assert!(!mistake.text.contains("too long to draw"), "{head}: {}", mistake.text),
            }
            assert!(start.elapsed().as_secs_f32() < 3.0, "{head}: {:?}", start.elapsed());
        }
    }

    #[test]
    fn what_people_draw_is_not_too_much() {
        for source in [
            "packet-beta\n0-15: \"a\"\n16-31: \"b\"",
            "flowchart LR\na & b & c --> d & e\nsubgraph x; subgraph y; f; end; end",
            "sequenceDiagram\nloop a\nA->>B: end\nend",
            "block-beta\ncolumns 3\na:2 b\nspace:2 c",
            "radar-beta\naxis a, b, c\ncurve x{1, 2, 3}\nticks 4",
        ] {
            assert!(draw(Kind::Mermaid, source, &light()).is_ok(), "{source}");
        }
    }

    /// `cargo test --profile local -p bolttext-diagrams how_long -- --ignored --nocapture`: whether the bounds above
    /// leave something that takes too long.
    #[test]
    #[ignore = "only tells times"]
    fn how_long_the_largest_ones_take() {
        type Shape = fn(usize) -> (usize, usize);
        let shapes: [(&str, Shape); 4] = [
            ("a chain", |n| (n, n + 1)),
            ("a tree", |n| (n / 3, n + 1)),
            ("a hub", |n| (n % 7, n + 7)),
            ("a tangle", |n| (n * 7 % 400, n * 13 % 397)),
        ];
        for (name, shape) in shapes {
            for count in [250, 500, 1000] {
                let source = (0..count).map(shape).fold(String::from("flowchart TD\n"), |all, (from, to)| {
                    all + &format!("n{from}[Node {from}] --> n{to}[Node {to}]\n")
                });
                let start = Instant::now();
                let drawn = draw(Kind::Mermaid, &source, &light());
                let how = drawn.map_or_else(|mistake| mistake.text, |drawing| format!("{} bytes", drawing.svg.len()));
                println!("{name} of {count}: {:?}, {how}", start.elapsed());
            }
        }
    }
}
