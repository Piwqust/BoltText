//! Charts and requirements are drawn as something else that knows how to give a text its room.

use std::collections::HashMap;

use mermaid_svg::ast::{
    ClassDiagram, ClassMember, ClassRelation, ClassRelationKind, MemberKind, ReqRelationKind, RequirementDiagram,
    RequirementKind, UmlClass, Visibility, XyAxis, XyAxisKind, XyChartDiagram, XySeriesKind,
};
use serde_json::{Value, json};

use crate::{
    svg::Tools,
    text::{Face, lines},
};

/// An xychart as a chart of Vega-Lite.
pub fn chart(chart: &XyChartDiagram) -> Value {
    let most = chart.series.iter().map(|series| series.values.len()).max().unwrap_or(0);
    let named = match &chart.x_axis {
        Some(XyAxis { kind: XyAxisKind::Categories(names), .. }) => Some(names),
        _ => None,
    };
    let range = match &chart.x_axis {
        Some(XyAxis { kind: XyAxisKind::Range { min, max }, .. }) => Some((*min, *max)),
        _ => None,
    };
    // Names may come twice, but each has its own place: spaces behind it tell them apart, as bits of a number.
    let mut names: Vec<String> = Vec::new();
    let mut times: HashMap<String, usize> = HashMap::new();
    for at in 0..most.max(named.map_or(0, Vec::len)) {
        let mut name = named.and_then(|names| names.get(at)).map_or(String::new(), |name| lines(name).join(" "));
        if named.is_none() {
            name = (at + 1).to_string();
        }
        let time = times.entry(name.clone()).or_default();
        let bits = (0..usize::BITS).map(|bit| *time >> bit).take_while(|rest| *rest > 0);
        name.extend(bits.map(|rest| if rest & 1 == 1 { ' ' } else { '\u{2009}' }));
        *time += 1;
        names.push(name);
    }
    let title = |axis: &Option<XyAxis>| axis.as_ref().and_then(|axis| axis.title.clone()).unwrap_or_default();
    let place = |at: usize| match range {
        Some((from, to)) if most > 1 => json!(from + (to - from) * at as f64 / (most - 1) as f64),
        Some((from, _)) => json!(from),
        None => json!(names[at]),
    };
    let across = match range {
        Some((from, to)) => json!({
            "field": "x", "type": "quantitative", "title": title(&chart.x_axis), "axis": { "grid": false },
            "scale": { "domain": [from, to] }
        }),
        None => json!({
            "field": "x", "type": "ordinal", "title": title(&chart.x_axis), "scale": { "domain": names }
        }),
    };
    let domain = match &chart.y_axis {
        Some(XyAxis { kind: XyAxisKind::Range { min, max }, .. }) => json!({ "domain": [min, max] }),
        _ => json!({}),
    };
    let along = json!({ "field": "y", "type": "quantitative", "title": title(&chart.y_axis), "scale": domain });
    let bars = chart.series.iter().filter(|series| series.kind == XySeriesKind::Bar).count();
    let legend = chart.show_legend != Some(false) && chart.series.iter().any(|series| series.title.is_some());
    let name = |at: usize| chart.series[at].title.clone().unwrap_or_else(|| (at + 1).to_string());
    let order: Vec<String> = (0..chart.series.len()).map(name).collect();
    let layer = |at: usize| {
        let series = &chart.series[at];
        let values: Vec<Value> = series
            .values
            .iter()
            .enumerate()
            .map(|(n, value)| json!({ "x": place(n), "y": value, "s": name(at) }))
            .collect();
        let bar = series.kind == XySeriesKind::Bar;
        let mark = if bar { json!({ "type": "bar" }) } else { json!({ "type": "line" }) };
        let mut encoding = json!({
            "color": {
                "field": "s", "type": "nominal", "title": null, "scale": { "domain": order },
                "legend": if legend { json!({}) } else { Value::Null }
            }
        });
        let (x, y) = if chart.horizontal { ("y", "x") } else { ("x", "y") };
        encoding[x] = across.clone();
        encoding[y] = along.clone();
        if bar && bars > 1 && range.is_none() {
            encoding["xOffset"] = json!({ "field": "s", "sort": null });
        }
        json!({ "mark": mark, "encoding": encoding, "data": { "values": values } })
    };
    let layers: Vec<Value> = (0..chart.series.len()).map(layer).collect();
    let mut spec = json!({ "title": chart.title, "layer": layers });
    for (key, size) in [("width", chart.width), ("height", chart.height)] {
        if let Some(size) = size {
            spec[key] = json!(size);
        }
    }
    spec
}

/// Requirements as classes: their boxes grow with what is written in them.
pub fn classes(chart: &RequirementDiagram, tools: &Tools) -> ClassDiagram {
    let mut out =
        ClassDiagram { direction: chart.direction, class_defs: chart.class_defs.clone(), ..Default::default() };
    let style = |name: &str| {
        let style = chart.node_styles.get(name).cloned().unwrap_or_default();
        (chart.node_classes.get(name).cloned().unwrap_or_default(), style)
    };
    for one in &chart.requirements {
        let kind = match one.kind {
            RequirementKind::Functional => "functional requirement",
            RequirementKind::Interface => "interface requirement",
            RequirementKind::Performance => "performance requirement",
            RequirementKind::Physical => "physical requirement",
            RequirementKind::DesignConstraint => "design constraint",
            _ => "requirement",
        };
        let rows = [("ID", &one.id), ("Text", &one.text), ("Risk", &one.risk), ("Verification", &one.verifymethod)];
        let (classes, style) = style(&one.name);
        out.classes.push(UmlClass { classes, style, ..class(&one.name, kind, &rows, &tools.face) });
    }
    for one in &chart.elements {
        let rows = [("Type", &one.type_), ("Doc ref", &one.docref)];
        let (classes, style) = style(&one.name);
        out.classes.push(UmlClass { classes, style, ..class(&one.name, "element", &rows, &tools.face) });
    }
    for link in &chart.relations {
        let (kind, word) = match link.kind {
            ReqRelationKind::Contains => (ClassRelationKind::Association, "contains"),
            ReqRelationKind::Copies => (ClassRelationKind::Dependency, "copies"),
            ReqRelationKind::Derives => (ClassRelationKind::Dependency, "derives"),
            ReqRelationKind::Satisfies => (ClassRelationKind::Dependency, "satisfies"),
            ReqRelationKind::Verifies => (ClassRelationKind::Dependency, "verifies"),
            ReqRelationKind::Refines => (ClassRelationKind::Dependency, "refines"),
            _ => (ClassRelationKind::Dependency, "traces"),
        };
        out.relations.push(relation(&link.from, &link.to, kind, word));
    }
    out
}

pub fn relation(from: &str, to: &str, kind: ClassRelationKind, label: &str) -> ClassRelation {
    ClassRelation {
        from: from.to_string(),
        to: to.to_string(),
        kind,
        label: (!label.trim().is_empty()).then(|| label.trim().to_string()),
        from_card: None,
        to_card: None,
        reversed: false,
        to_kind: None,
        lollipop_from: false,
        lollipop_to: false,
    }
}

fn class(name: &str, kind: &str, rows: &[(&str, &Option<String>)], face: &Face) -> UmlClass {
    let mut members = Vec::new();
    for (word, value) in rows {
        let Some(value) = value else { continue };
        for line in face.wrap(&format!("{word}: {}", value.trim_matches('"')), 13.0, false, 260.0) {
            members.push(ClassMember { visibility: Visibility::Default, text: line, kind: MemberKind::Attribute });
        }
    }
    UmlClass {
        name: name.to_string(),
        label: None,
        stereotype: Some(kind.to_string()),
        members,
        classes: Vec::new(),
        style: Vec::new(),
        click: None,
    }
}
