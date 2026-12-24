//! Things on top of each other, and the order of names.

use std::collections::HashMap;

use super::{
    field::{COLOUR, Curve, DETAIL, Field, OFFSET, Sort, Stack, Val, X, X2, Y, Y2},
    read::{Form, Layer},
    scale::places,
};

/// Puts bars and areas of one place on top of each other, the first name at the top as in the legend.
pub fn stack(layer: &mut Layer, colours: &HashMap<String, usize>) {
    if !matches!(layer.mark.form, Form::Bar | Form::Area) || layer.field(X2).is_some() || layer.field(Y2).is_some() {
        return;
    }
    let (along, across) = if layer.lying() { (X, Y) } else { (Y, X) };
    let Some(field) = layer.field(along) else { return };
    let parted = [COLOUR, DETAIL].iter().any(|channel| layer.field(*channel).is_some_and(Field::varies));
    let way = match field.stack {
        Some(way) => way,
        None if !parted || layer.field(OFFSET).is_some() || field.curve != Curve::Linear => Stack::Off,
        None => Stack::Zero,
    };
    if way == Stack::Off {
        return;
    }
    let rank = |val: &Val| match val {
        Val::Name(name) => colours.get(name).copied().unwrap_or(usize::MAX),
        _ => 0,
    };
    let mut order: Vec<usize> = (0..layer.points.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(rank(&layer.points[*at].vals[COLOUR])));
    // What is above zero and what is below, for each place.
    let mut heights: HashMap<String, (f64, f64)> = HashMap::new();
    let place = |layer: &Layer, at: usize| {
        let vals = &layer.points[at].vals;
        vals[across].key() + "\n" + &vals[OFFSET].key()
    };
    for at in order {
        let Some(value) = layer.points[at].vals[along].middle() else { continue };
        let height = heights.entry(place(layer, at)).or_default();
        let side = if value < 0.0 { &mut height.1 } else { &mut height.0 };
        layer.points[at].stack = Some((*side, *side + value));
        *side += value;
    }
    if way == Stack::Zero {
        return;
    }
    for at in 0..layer.points.len() {
        let (up, down) = heights.get(&place(layer, at)).copied().unwrap_or_default();
        let whole = up - down;
        if let Some((from, to)) = &mut layer.points[at].stack {
            let turn = |value: f64| match way {
                Stack::Share if whole > 0.0 => value / whole,
                Stack::Centre => value - (up + down) / 2.0,
                _ => value,
            };
            (*from, *to) = (turn(*from), turn(*to));
        }
    }
}

/// All names a channel shows, in the order they are drawn in.
pub fn names(layers: &[Layer], channel: usize) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut known = std::collections::HashSet::new();
    for layer in layers {
        for point in &layer.points {
            if let Val::Name(name) = &point.vals[channel]
                && known.insert(name.as_str())
            {
                names.push(name.clone());
            }
        }
    }
    let fields = || layers.iter().filter_map(|layer| layer.field(channel)).filter(|field| field.varies());
    if let Some(domain) = fields().find_map(|field| field.domain.as_ref()) {
        return domain.iter().map(super::field::name).collect();
    }
    let Some(first) = fields().next() else { return names };
    let sort = fields().map(|field| &field.sort).find(|sort| **sort != Sort::Up).unwrap_or(&first.sort);
    if !matches!(sort, Sort::Data) {
        let numbers: Option<Vec<f64>> = names.iter().map(|name| name.parse().ok()).collect();
        match numbers {
            Some(_) => names.sort_by(|a, b| {
                let of = |name: &String| name.parse::<f64>().unwrap_or(0.0);
                of(a).total_cmp(&of(b))
            }),
            None => names.sort(),
        }
        if !first.order.is_empty() {
            let order = places(&first.order);
            names.sort_by_key(|name| order.get(name).copied().unwrap_or(usize::MAX));
        }
    }
    match sort {
        Sort::Down => names.reverse(),
        Sort::List(list) => {
            let order = places(list);
            names.sort_by_key(|name| order.get(name).copied().unwrap_or(usize::MAX));
        }
        Sort::Channel(by, down) => {
            let mut sums: HashMap<&str, f64> = HashMap::new();
            for point in layers.iter().flat_map(|layer| &layer.points) {
                if let (Val::Name(name), Some(value)) = (&point.vals[channel], point.vals[*by].middle()) {
                    *sums.entry(name).or_default() += value;
                }
            }
            let of = |name: &String| sums.get(name.as_str()).copied().unwrap_or(0.0);
            names.sort_by(|a, b| if *down { of(b).total_cmp(&of(a)) } else { of(a).total_cmp(&of(b)) });
        }
        _ => {}
    }
    names
}
