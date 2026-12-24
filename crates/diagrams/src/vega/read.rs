//! The specification: which marks there are, on what data, and what their channels show.

use std::{collections::HashMap, rc::Rc};

use serde_json::{Map, Value};

use super::field::{Agg, CHANNELS, COLOUR, DETAIL, Field, Kind, OFFSET, Row, SIZE, TEXT, THETA, Val, X, X2, Y, Y2};
use crate::{
    Mistake,
    paint::{self, Rgb},
};

/// So many things on one picture at most.
const POINTS: usize = 20_000;
/// So many rows may be counted and summed for them.
const ROWS: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Bar,
    Line,
    Area,
    Point,
    Circle,
    Square,
    Arc,
    Rect,
    Rule,
    Tick,
    Text,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bend {
    Straight,
    Smooth,
    StepBefore,
    StepAfter,
    Step,
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub form: Form,
    pub colour: Option<Rgb>,
    pub opacity: Option<f32>,
    pub filled: Option<bool>,
    /// Dots on a line, a line on an area.
    pub point: bool,
    pub line: bool,
    pub bend: Bend,
    pub dash: bool,
    pub width: Option<f32>,
    pub size: Option<f32>,
    /// The hole of a ring, in parts of its radius.
    pub hole: f32,
    pub text: Option<String>,
    pub align: Option<String>,
    pub baseline: Option<String>,
    pub dx: f32,
    pub dy: f32,
    pub font_size: Option<f32>,
    pub bold: bool,
    pub lying: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub struct Point {
    pub vals: [Val; CHANNELS],
    /// From where to where it goes when it stands on others.
    pub stack: Option<(f64, f64)>,
}

pub struct Layer {
    pub mark: Mark,
    pub fields: [Option<Field>; CHANNELS],
    pub points: Vec<Point>,
}

#[derive(Clone, Copy, Debug)]
pub enum Room {
    Free,
    Wide(f32),
    Step(f32),
}

pub struct Spec {
    pub title: String,
    pub width: Room,
    pub height: Room,
    pub layers: Vec<Layer>,
    pub russian: bool,
}

fn one_chart(word: &str) -> Mistake {
    Mistake::new(
        &format!("{word} is not supported: one chart at a time"),
        &format!("{word} не поддерживается: рисуется один график за раз"),
    )
}

fn too_much() -> Mistake {
    Mistake::new("there is too much data for one picture", "слишком много данных для одной картинки")
}

pub fn spec(from: &Value, russian: bool) -> Result<Spec, Mistake> {
    let Some(top) = from.as_object() else {
        return Err(Mistake::new("a chart is an object in braces", "график — это объект в фигурных скобках"));
    };
    if top.is_empty() {
        return Err(Mistake::empty());
    }
    for word in ["facet", "hconcat", "vconcat", "concat", "repeat", "projection"] {
        if top.contains_key(word) {
            return Err(one_chart(word));
        }
    }
    let mut layers = Vec::new();
    let mut sets = HashMap::new();
    if let Some(all) = top.get("datasets").and_then(Value::as_object) {
        for (name, values) in all {
            sets.insert(name.as_str(), values);
        }
    }
    let config = top.get("config").and_then(|config| config.get("mark"));
    collect(top, Rc::default(), &Map::new(), config, &sets, russian, &mut layers, 0)?;
    if layers.is_empty() {
        return Err(Mistake::new("the chart has no mark", "у графика нет mark"));
    }
    let title = match top.get("title") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(title)) => match title.get("text") {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Array(lines)) => lines.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
            _ => String::new(),
        },
        Some(Value::Array(lines)) => lines.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    };
    let room = |key: &str| match top.get(key) {
        Some(Value::Number(size)) => Room::Wide(size.as_f64().unwrap_or(0.0).clamp(20.0, 4000.0) as f32),
        Some(Value::Object(step)) => match step.get("step").and_then(Value::as_f64) {
            Some(step) => Room::Step(step.clamp(2.0, 400.0) as f32),
            None => Room::Free,
        },
        _ => Room::Free,
    };
    Ok(Spec { title, width: room("width"), height: room("height"), layers, russian })
}

#[allow(clippy::too_many_arguments)]
fn collect(
    from: &Map<String, Value>,
    data: Rc<Vec<Row>>,
    around: &Map<String, Value>,
    config: Option<&Value>,
    sets: &HashMap<&str, &Value>,
    russian: bool,
    out: &mut Vec<Layer>,
    depth: usize,
) -> Result<(), Mistake> {
    if depth > 8 || out.len() > 60 {
        return Err(Mistake::new("there are too many layers", "слишком много слоёв"));
    }
    if from.get("transform").and_then(Value::as_array).is_some_and(|all| !all.is_empty()) {
        return Err(Mistake::new(
            "transform is not supported: put the finished numbers into data.values",
            "transform не поддерживается: впишите готовые числа в data.values",
        ));
    }
    let data = match from.get("data") {
        None | Some(Value::Null) => data,
        Some(data) => Rc::new(table(data, sets)?),
    };
    let mut channels = around.clone();
    if let Some(own) = from.get("encoding").and_then(Value::as_object) {
        channels.extend(own.iter().map(|(key, value)| (key.clone(), value.clone())));
    }
    if let Some(all) = from.get("layer") {
        let Some(all) = all.as_array() else {
            return Err(Mistake::new("layer has to be a list", "layer — это список"));
        };
        for one in all {
            let Some(one) = one.as_object() else {
                return Err(Mistake::new("a layer is an object in braces", "слой — это объект в фигурных скобках"));
            };
            collect(one, data.clone(), &channels, config, sets, russian, out, depth + 1)?;
        }
        return Ok(());
    }
    let mark = from.get("mark").ok_or_else(|| Mistake::new("the chart has no mark", "у графика нет mark"))?;
    let mark = mark_of(mark, config)?;
    let mut fields: [Option<Field>; CHANNELS] = Default::default();
    for (name, value) in &channels {
        let channel = match name.as_str() {
            "x" => X,
            "y" => Y,
            "x2" | "xError" => X2,
            "y2" | "yError" => Y2,
            "color" | "fill" | "stroke" => COLOUR,
            "size" => SIZE,
            "theta" => THETA,
            "text" => TEXT,
            "xOffset" | "yOffset" => OFFSET,
            "detail" => DETAIL,
            "row" | "column" | "facet" => {
                return Err(one_chart(name));
            }
            // Tooltips, links, shapes and the like are not drawn.
            _ => continue,
        };
        let value = match value {
            Value::Null => continue,
            Value::Array(all) => match all.first() {
                Some(first) => first,
                None => continue,
            },
            value => value,
        };
        let mut field = Field::read(value, channel)
            .map_err(|mistake| Mistake { text: format!("{name}: {}", mistake.text), ..mistake })?;
        field.prepare(&data, russian);
        fields[channel] = Some(field);
    }
    // The other end is measured as the first one is.
    for (end, start) in [(X2, X), (Y2, Y)] {
        if let (Some(kind), Some(field)) = (fields[start].as_ref().map(|field| field.kind), fields[end].as_mut()) {
            field.kind = kind;
        }
    }
    let points = points(&fields, &data, russian);
    if out.iter().map(|layer| layer.points.len()).sum::<usize>() + points.len() > POINTS {
        return Err(too_much());
    }
    out.push(Layer { mark, fields, points });
    Ok(())
}

fn table(data: &Value, sets: &HashMap<&str, &Value>) -> Result<Vec<Row>, Mistake> {
    if let Some(values) = data.get("values") {
        return rows(values);
    }
    if data.get("url").is_some() {
        return Err(Mistake::new(
            "nothing is loaded by address: put the data into data.values",
            "по адресу ничего не загружается: впишите данные в data.values",
        ));
    }
    if let Some(name) = data.get("name").and_then(Value::as_str) {
        return match sets.get(name) {
            Some(values) => rows(values),
            None => {
                Err(Mistake::new(&format!("there is no data called {name}"), &format!("данных с именем {name} нет")))
            }
        };
    }
    if let Some(sequence) = data.get("sequence") {
        let of = |key: &str, or: f64| sequence.get(key).and_then(Value::as_f64).unwrap_or(or);
        let (start, stop, step) = (of("start", 0.0), of("stop", 0.0), of("step", 1.0));
        let name = sequence.get("as").and_then(Value::as_str).unwrap_or("data");
        let count = if step == 0.0 { 0.0 } else { ((stop - start) / step).ceil().clamp(0.0, POINTS as f64) };
        let row = |at: usize| Row::from_iter([(name.to_string(), Value::from(start + step * at as f64))]);
        return Ok((0..count as usize).map(row).collect());
    }
    Err(Mistake::new("the data has no values", "у данных нет values"))
}

fn rows(values: &Value) -> Result<Vec<Row>, Mistake> {
    let one = |value: &Value| match value {
        Value::Object(row) => row.clone(),
        other => Row::from_iter([("data".to_string(), other.clone())]),
    };
    match values {
        Value::Array(all) if all.len() > ROWS => Err(too_much()),
        Value::String(text) if text.lines().count() > ROWS => Err(too_much()),
        Value::Array(all) => Ok(all.iter().map(one).collect()),
        Value::Object(_) => Ok(vec![one(values)]),
        Value::String(text) => Ok(csv(text)),
        _ => Err(Mistake::new("data.values has to be a list", "data.values — это список")),
    }
}

/// Text with commas or tabs, names in the first line.
fn csv(text: &str) -> Vec<Row> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let Some(first) = lines.next() else { return Vec::new() };
    let mark = if first.contains('\t') { '\t' } else { ',' };
    let cell = |cell: &str| cell.trim().trim_matches('"').to_string();
    let names: Vec<String> = first.split(mark).map(cell).collect();
    let row = |line: &str| names.iter().cloned().zip(line.split(mark).map(|part| Value::from(cell(part)))).collect();
    lines.map(row).collect()
}

fn mark_of(from: &Value, config: Option<&Value>) -> Result<Mark, Mistake> {
    let word = from.as_str().or_else(|| from.get("type").and_then(Value::as_str)).unwrap_or_default();
    let form = match word {
        "bar" => Form::Bar,
        "line" | "trail" => Form::Line,
        "area" => Form::Area,
        "point" => Form::Point,
        "circle" => Form::Circle,
        "square" => Form::Square,
        "arc" => Form::Arc,
        "rect" => Form::Rect,
        "rule" => Form::Rule,
        "tick" => Form::Tick,
        "text" => Form::Text,
        "" => return Err(Mistake::new("the mark has no type", "у mark нет type")),
        other => {
            return Err(Mistake::new(
                &format!("the mark {other} is not supported"),
                &format!("mark {other} не поддерживается"),
            ));
        }
    };
    let get = |key: &str| from.get(key).or_else(|| config.and_then(|config| config.get(key)));
    let size = |key: &str| get(key).and_then(Value::as_f64).map(|size| size.clamp(-10_000.0, 10_000.0) as f32);
    let word = |key: &str| get(key).and_then(Value::as_str);
    let on = |key: &str| match get(key) {
        Some(Value::Bool(on)) => *on,
        Some(Value::Object(_)) => true,
        _ => false,
    };
    let colour = word("color").or(word("fill")).or(word("stroke")).and_then(paint::read);
    Ok(Mark {
        form,
        colour,
        opacity: size("opacity").or(size("fillOpacity")).map(|share| share.clamp(0.0, 1.0)),
        filled: get("filled").and_then(Value::as_bool),
        point: on("point"),
        line: on("line"),
        bend: match word("interpolate") {
            Some("step") => Bend::Step,
            Some("step-before") => Bend::StepBefore,
            Some("step-after") => Bend::StepAfter,
            None | Some("linear") => Bend::Straight,
            Some(_) => Bend::Smooth,
        },
        dash: get("strokeDash").and_then(Value::as_array).is_some_and(|dash| !dash.is_empty()),
        width: size("strokeWidth").map(|width| width.clamp(0.2, 20.0)),
        size: size("size").map(|size| size.clamp(1.0, 10_000.0)),
        hole: match (size("innerRadius"), size("outerRadius")) {
            (Some(inner), outer) if inner > 0.0 => (inner / outer.unwrap_or(100.0).max(1.0)).clamp(0.0, 0.9),
            _ => 0.0,
        },
        text: word("text").map(str::to_string),
        align: word("align").map(str::to_string),
        baseline: word("baseline").map(str::to_string),
        dx: size("dx").or(size("xOffset")).unwrap_or(0.0),
        dy: size("dy").or(size("yOffset")).unwrap_or(0.0),
        font_size: size("fontSize").map(|size| size.clamp(5.0, 80.0)),
        bold: word("fontWeight") == Some("bold"),
        lying: word("orient").map(|orient| orient == "horizontal"),
    })
}

/// What is drawn: a point for each row, or for each group of rows when something is counted.
fn points(fields: &[Option<Field>; CHANNELS], rows: &[Row], russian: bool) -> Vec<Point> {
    let counted = |field: &Option<Field>| field.as_ref().is_some_and(|field| field.agg.is_some());
    let one = |row: &Row| -> [Val; CHANNELS] {
        std::array::from_fn(|channel| match &fields[channel] {
            // Without a field a row counts by being there.
            Some(field) if field.agg == Some(Agg::Count) && field.name.is_none() => Val::Num(1.0),
            Some(field) if field.value.is_none() => field.of(row, russian),
            _ => Val::None,
        })
    };
    let empty = Row::new();
    // A rule at a fixed place needs no data.
    let fixed = fields.iter().flatten().all(|field| !field.varies());
    let rows = if fixed { std::slice::from_ref(&empty) } else { rows };
    if !fields.iter().any(counted) {
        return rows.iter().map(|row| Point { vals: one(row), stack: None }).collect();
    }
    type Group = ([Val; CHANNELS], [Vec<Val>; CHANNELS]);
    let mut groups: Vec<Group> = Vec::new();
    let mut known: HashMap<Vec<String>, usize> = HashMap::new();
    for row in rows {
        let vals = one(row);
        let key = (0..CHANNELS).filter(|at| !counted(&fields[*at])).map(|at| vals[at].key()).collect();
        let place = *known.entry(key).or_insert_with(|| {
            groups.push((vals.clone(), Default::default()));
            groups.len() - 1
        });
        for (channel, val) in vals.into_iter().enumerate() {
            if counted(&fields[channel]) && val != Val::None {
                groups[place].1[channel].push(val);
            }
        }
    }
    let done = groups.into_iter().map(|(mut vals, counts)| {
        for (channel, counts) in counts.iter().enumerate() {
            if let Some(Field { agg: Some(agg), kind, .. }) = &fields[channel] {
                let value = agg.work(counts);
                vals[channel] = if !value.is_finite() {
                    Val::None
                } else if *kind == Kind::Time && matches!(agg, Agg::Min | Agg::Max | Agg::Mean | Agg::Median) {
                    Val::Time(value)
                } else {
                    Val::Num(value)
                };
            }
        }
        Point { vals, stack: None }
    });
    done.collect()
}

impl Layer {
    pub fn field(&self, channel: usize) -> Option<&Field> {
        self.fields[channel].as_ref()
    }

    /// Whether bars lie and lines go down: whether the numbers go to the right.
    pub fn lying(&self) -> bool {
        if let Some(lying) = self.mark.lying {
            return lying;
        }
        let (Some(x), Some(y)) = (self.field(X), self.field(Y)) else {
            // Bars without the other axis go along the one there is.
            return self.fields[X].is_some();
        };
        let number = |field: &Field| field.kind == Kind::Quantity && field.bin.is_none();
        match (number(x), number(y)) {
            (true, false) => true,
            (false, _) => false,
            (true, true) if self.field(X2).is_some() => self.field(Y2).is_none(),
            (true, true) => x.agg.is_some() && y.agg.is_none(),
        }
    }
}
