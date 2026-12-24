//! flowchart.js: symbols are defined with `=>` and joined with `->`.

use std::collections::HashMap;

use mermaid_svg::ast::{Diagram, EdgeHead, EdgeLine, FlowchartDiagram, NodeShape};

use crate::{
    Drawing, Mistake, Style,
    graph::{edge, has, node},
    mermaid,
    paint::hex,
};

pub fn draw(source: &str, style: &Style) -> Result<Drawing, Mistake> {
    let chart = read(source, style)?;
    if chart.nodes.is_empty() {
        return Err(Mistake::empty());
    }
    mermaid::graph(Diagram::Flowchart(chart), None, style)
}

struct Symbol {
    text: String,
    shape: NodeShape,
    state: String,
}

fn read(source: &str, style: &Style) -> Result<FlowchartDiagram, Mistake> {
    let mut symbols: HashMap<String, Symbol> = HashMap::new();
    let mut order = Vec::new();
    let mut paths: Vec<(usize, &str)> = Vec::new();
    let mut last: Option<String> = None;
    for (at, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((name, rest)) = line.split_once("=>") {
            let name = bare(name);
            if name.is_empty() {
                return Err(Mistake::at(at, "a symbol needs a name before =>", "перед => нужно имя"));
            }
            let symbol = symbol(name, rest).ok_or_else(|| {
                let types = "start, end, operation, inputoutput, subroutine, condition, parallel";
                Mistake::at(
                    at,
                    &format!("the type of {name} is none of {types}"),
                    &format!("у {name} неизвестный вид, бывают {types}"),
                )
            })?;
            if symbols.insert(name.to_string(), symbol).is_none() {
                order.push(name.to_string());
            }
            last = Some(name.to_string());
        } else if line.contains("->") {
            paths.push((at, line));
            last = None;
        } else if line.contains("@>") {
            // Only the style of a line.
        } else if let Some(symbol) = last.as_ref().and_then(|name| symbols.get_mut(name)) {
            symbol.text.push('\n');
            symbol.text.push_str(line);
        } else {
            return Err(Mistake::at(
                at,
                "expected name=>type: text or name->name",
                "здесь должно быть имя=>вид: текст или имя->имя",
            ));
        }
    }

    let mut chart = FlowchartDiagram::default();
    let add = |chart: &mut FlowchartDiagram, name: &str, at: usize| -> Result<(), Mistake> {
        if has(chart, name) {
            return Ok(());
        }
        let symbol = symbols.get(name).ok_or_else(|| {
            Mistake::at(at, &format!("nothing is called {name}"), &format!("ничто не называется {name}"))
        })?;
        let mut node = node(name, symbol.text.trim(), symbol.shape);
        if matches!(symbol.state.as_str(), "current" | "request") {
            node.style.push(("stroke".into(), hex(style.accent)));
        }
        chart.nodes.push(node);
        Ok(())
    };
    for (at, path) in paths {
        let stops: Vec<&str> = path.split("->").map(str::trim).collect();
        for pair in stops.windows(2) {
            let (from, to) = (bare(pair[0]), bare(pair[1]));
            if from.is_empty() || to.is_empty() {
                // Half typed: `a->`.
                continue;
            }
            add(&mut chart, from, at)?;
            add(&mut chart, to, at)?;
            let label = label(pair[0], symbols[from].shape);
            let new = edge(from, to, &label, EdgeLine::Solid, EdgeHead::Arrow);
            if !chart.edges.contains(&new) {
                chart.edges.push(new);
            }
        }
    }
    if chart.nodes.is_empty() {
        for name in &order {
            add(&mut chart, name, 0)?;
        }
    }
    Ok(chart)
}

/// A name without what stands in brackets after it.
fn bare(name: &str) -> &str {
    name.split('(').next().unwrap_or_default().trim()
}

/// `cond(yes, right)` says yes on its way; `op(right)` only where the arrow leaves.
fn label(stop: &str, shape: NodeShape) -> String {
    let Some((_, inside)) = stop.split_once('(') else { return String::new() };
    let mut parts = inside.trim_end_matches(')').split(',').map(str::trim);
    let place = |word: &str| matches!(word, "left" | "right" | "top" | "bottom");
    let said = parts.find(|word| !place(word)).unwrap_or_default();
    // `yes@text` shows another text.
    let (word, own) = said.split_once('@').map_or((said, ""), |(word, own)| (word, own));
    if !own.trim().is_empty() {
        own.trim().to_string()
    } else if shape == NodeShape::Rhombus {
        word.to_string()
    } else {
        String::new()
    }
}

/// `type: Text|state:>link[target]`
fn symbol(name: &str, rest: &str) -> Option<Symbol> {
    let (kind, text) = rest.split_once(':').unwrap_or((rest, ""));
    let shape = match kind.trim() {
        "start" | "end" => NodeShape::Stadium,
        "operation" => NodeShape::Rect,
        "parallel" => NodeShape::DividedProcess,
        "subroutine" => NodeShape::Subroutine,
        "condition" => NodeShape::Rhombus,
        "inputoutput" | "input" | "output" => NodeShape::Parallelogram,
        _ => return None,
    };
    let text = text.split(":>").next().unwrap_or_default();
    let text = text.split(":$").next().unwrap_or_default();
    let (text, state) = text.rsplit_once('|').unwrap_or((text, ""));
    let text = match text.trim() {
        "" if matches!(kind.trim(), "start" | "end") => {
            let mut word = kind.trim().to_string();
            word[..1].make_ascii_uppercase();
            word
        }
        "" => name.to_string(),
        text => text.to_string(),
    };
    Some(Symbol { text, shape, state: state.trim().to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::light;

    #[test]
    fn symbols_and_paths() {
        let chart = read(
            "st=>start: Начало|past:>http://www.google.com[blank]\ne=>end\nop1=>operation: My Operation\nвторая строка\n\
             cond=>condition: Yes\nor No?\npara=>parallel: p\nst->op1(right)->cond\ncond(yes, right)->e\n\
             cond(no@нет)->para(path1, bottom)->op1\nst@>op1({\"stroke\":\"Red\"})",
            &light(),
        )
        .unwrap();
        let texts: Vec<_> = chart.nodes.iter().map(|node| node.text.as_str()).collect();
        assert_eq!(texts, ["Начало", "My Operation\nвторая строка", "Yes\nor No?", "End", "p"]);
        let labels: Vec<_> = chart.edges.iter().map(|edge| edge.label.as_deref().unwrap_or("")).collect();
        assert_eq!(labels, ["", "", "yes", "нет", ""]);
    }

    #[test]
    fn says_where_it_is_wrong() {
        assert_eq!(read("st=>start\nst->x", &light()).unwrap_err().line, Some(1));
        assert_eq!(read("st=>square: x", &light()).unwrap_err().line, Some(0));
        assert_eq!(read("st=>start\n->", &light()).unwrap().nodes.len(), 1);
    }
}
