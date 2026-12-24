//! Boxes and arrows put together by hand: what flowchart.js and PlantUML are turned into before they are laid out.

use mermaid_svg::ast::{EdgeHead, EdgeLine, FlowEdge, FlowNode, FlowchartDiagram, NodeShape, Subgraph};

pub fn node(id: &str, text: &str, shape: NodeShape) -> FlowNode {
    let (id, text) = (id.to_string(), text.to_string());
    FlowNode { id, text, shape, classes: Vec::new(), style: Vec::new(), click: None }
}

pub fn edge(from: &str, to: &str, label: &str, line: EdgeLine, head: EdgeHead) -> FlowEdge {
    FlowEdge {
        from: from.to_string(),
        to: to.to_string(),
        label: (!label.trim().is_empty()).then(|| label.trim().to_string()),
        line,
        tail: EdgeHead::None,
        head,
        id: None,
        animate: false,
        curve: None,
    }
}

pub fn group(id: &str, label: &str) -> Subgraph {
    Subgraph {
        id: id.to_string(),
        label: label.to_string(),
        direction: None,
        node_ids: Vec::new(),
        child_subgraph_ids: Vec::new(),
        classes: Vec::new(),
        style: Vec::new(),
    }
}

pub fn has(chart: &FlowchartDiagram, id: &str) -> bool {
    chart.nodes.iter().any(|node| node.id == id)
}
