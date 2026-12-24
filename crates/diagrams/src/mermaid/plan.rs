//! Plans. The crate goes through them day by day and gives all of them the same width, so a year that is half typed or a
//! week without a working day would keep it busy for ever, and the marks of twenty years would lie on each other.

use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

use mermaid_svg::ast::{GanttDiagram, GanttTask, TaskEnd, TaskStart};

use super::fit::ROOM;
use crate::{
    Mistake,
    svg::Tools,
    vega::time::{DAY, midnight, write},
};

/// How wide the time is drawn, whatever it is.
const WIDE: f64 = 480.0;
/// A thousand years.
const LONGEST: f64 = 365_250.0;
/// Weekends of more days than this are thinner than anybody could see.
const WEEKS: f64 = 4000.0;

pub fn calm(chart: &mut GanttDiagram, tools: &Tools) -> Result<(), Mistake> {
    let full = chart.date_format.as_deref().is_none_or(|format| format.contains("YYYY"));
    let far = |date: &str| {
        let numbers = date.split(|letter: char| !letter.is_ascii_digit()).filter(|part| !part.is_empty());
        let most = numbers.map(|part| part.parse().unwrap_or(u64::MAX)).max().unwrap_or(0);
        most > 2500 || full && most < 1500
    };
    for task in tasks_mut(chart) {
        if matches!(&task.start, TaskStart::Date(date) if far(date)) {
            task.start = TaskStart::AfterPrevious;
        }
        match &mut task.end {
            TaskEnd::Date(date) if far(date) => task.end = TaskEnd::Duration(1.0),
            TaskEnd::Duration(days) => *days = if days.is_finite() { days.clamp(0.0, 3660.0) } else { 1.0 },
            _ => {}
        }
    }
    begin(chart);

    let off = days_off(chart);
    if off == 7 {
        chart.excludes.clear();
    }
    let share = if off < 7 { 7.0 / f64::from(7 - off) } else { 1.0 };
    let (from, days) = span(chart, share);
    if days > LONGEST {
        return Err(Mistake::new("a plan goes over a thousand years at most", "план не может быть длиннее тысячи лет"));
    }
    if days > WEEKS && !chart.excludes.is_empty() {
        chart.excludes.clear();
        for task in tasks_mut(chart) {
            if let TaskEnd::Duration(days) = &mut task.end {
                *days *= share;
            }
        }
    }

    // How many days a mark needs for its text.
    let format = chart.axis_format.as_deref().unwrap_or("%Y-%m-%d");
    let label = f64::from(tools.face.width(&write(from * DAY, format, false), 11.0, false)) + 6.0;
    let need = days * label / WIDE;
    if chart.tick_interval.as_deref().is_some_and(|text| step(text).is_none_or(|step| step < need)) {
        chart.tick_interval = None;
    }
    if chart.tick_interval.is_none() && need > 365.0 {
        // Leap years come every four years: so the marks stay on one day.
        let years = [4.0, 8.0, 20.0, 40.0, 100.0, 200.0, 400.0].into_iter().find(|years| years * 365.25 >= need);
        chart.tick_interval = Some(format!("{}day", (years.unwrap_or(1000.0) * 365.25).round()));
    }
    // The labels under the axis are wider than it thinks.
    if chart.axis_format.is_some() || full {
        let format = chart.axis_format.get_or_insert("%Y-%m-%d".into());
        let room = format.matches('%').count();
        format.extend(std::iter::repeat_n(ROOM, room));
    }
    Ok(())
}

fn tasks(chart: &GanttDiagram) -> impl Iterator<Item = &GanttTask> {
    chart.sections.iter().flat_map(|section| &section.tasks)
}

fn tasks_mut(chart: &mut GanttDiagram) -> impl Iterator<Item = &mut GanttTask> {
    chart.sections.iter_mut().flat_map(|section| &mut section.tasks)
}

/// A plan whose first task has no date begins with the earliest one there is, or today; the crate would begin in 1970.
fn begin(chart: &mut GanttDiagram) {
    let format = chart.date_format.clone().unwrap_or_else(|| "YYYY-MM-DD".into());
    let dates = tasks(chart).filter_map(|task| match &task.start {
        TaskStart::Date(date) => Some((day(date, &format)?, date.clone())),
        _ => None,
    });
    let earliest = dates.min_by(|a, b| a.0.total_cmp(&b.0)).map(|found| found.1);
    let today = || {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        (format == "YYYY-MM-DD").then(|| write(now.as_millis() as f64, "%Y-%m-%d", false))
    };
    let Some(date) = earliest.or_else(today) else { return };
    if let Some(first) = tasks_mut(chart).next()
        && !matches!(&first.start, TaskStart::Date(date) if day(date, &format).is_some())
    {
        first.start = TaskStart::Date(date);
    }
}

/// How many days of a week nobody works.
fn days_off(chart: &GanttDiagram) -> u32 {
    let days = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let mut off = 0u32;
    for word in chart.excludes.iter().flat_map(|line| line.split([',', ' '])).map(str::to_lowercase) {
        if word.starts_with("weekend") {
            off |= if chart.weekend.as_deref() == Some("friday") { 0b011_0000 } else { 0b110_0000 };
        } else if let Some(day) = days.iter().position(|day| word.starts_with(day)) {
            off |= 1 << day;
        }
    }
    off.count_ones()
}

/// The first day of a plan, counted from 1970, and how many days it has. With free days a task takes `share` times as
/// long.
fn span(chart: &GanttDiagram, share: f64) -> (f64, f64) {
    let format = chart.date_format.as_deref().unwrap_or("YYYY-MM-DD");
    let (mut least, mut most, mut last) = (f64::MAX, f64::MIN, 0.0);
    let mut known: HashMap<&str, (f64, f64)> = HashMap::new();
    for task in tasks(chart) {
        let start = match &task.start {
            TaskStart::Date(date) => day(date, format).unwrap_or(last),
            TaskStart::AfterId(ids) => {
                let ends = ids.iter().filter_map(|id| Some(known.get(id.as_str())?.1));
                ends.reduce(f64::max).unwrap_or(last)
            }
            _ => last,
        };
        let long = match &task.end {
            TaskEnd::Duration(days) => days * share,
            TaskEnd::Date(date) => day(date, format).map_or(1.0, |end| end - start),
            TaskEnd::UntilId(id) => known.get(id.as_str()).map_or(1.0, |other| other.0 - start),
            _ => 1.0,
        };
        last = start + long.max(0.0);
        if let Some(id) = &task.id {
            known.insert(id, (start, last));
        }
        (least, most) = (least.min(start), most.max(last));
    }
    if least <= most { (least, most - least) } else { (0.0, 0.0) }
}

/// A date as the crate reads it: numbers in the order of the letters of the format, whatever is between them.
fn day(text: &str, format: &str) -> Option<f64> {
    const PARTS: [&[char]; 7] = [&['Y', 'y'], &['M'], &['D', 'd'], &['H', 'h'], &['m'], &['s'], &['S']];
    let mut order: Vec<(usize, usize)> =
        PARTS.iter().enumerate().filter_map(|(part, letters)| Some((format.find(*letters)?, part))).collect();
    order.sort_unstable();
    let mut order: Vec<usize> = order.into_iter().map(|(_, part)| part).collect();
    let dated = (0..3).all(|part| order.contains(&part));
    if !dated && order.iter().all(|part| *part < 3) {
        order = vec![0, 1, 2];
    }
    let numbers: Option<Vec<i64>> = text
        .split(|letter: char| !letter.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().ok())
        .collect();
    let numbers = numbers?;
    let needed = match order.iter().filter(|part| **part < 3).count() {
        0 => order.len(),
        count => count,
    };
    if numbers.len() < needed {
        return None;
    }
    let mut parts = [0, 1, 1, 0, 0, 0, 0];
    for (part, number) in order.into_iter().zip(numbers) {
        parts[part] = number.min(1_000_000);
    }
    let [year, month, date, hour, minute, second, tick] = parts;
    let time = hour as f64 / 24.0 + minute as f64 / 1440.0 + second as f64 / 86_400.0 + tick as f64 / DAY;
    Some(midnight(year, month, date) / DAY + time)
}

/// `2week` in days.
fn step(text: &str) -> Option<f64> {
    let text = text.trim();
    let (count, unit) = text.split_at(text.find(|letter: char| !letter.is_ascii_digit())?);
    let days = match unit.trim().to_ascii_lowercase().as_str() {
        "d" | "day" | "days" => 1.0,
        "w" | "week" | "weeks" => 7.0,
        "month" | "months" => 30.0,
        _ => return None,
    };
    Some((count.parse::<f64>().ok()? * days).max(1.0))
}

#[cfg(test)]
mod tests {
    use mermaid_svg::ast::Diagram;

    use super::*;
    use crate::{Kind, draw, tests::light};

    fn plan(text: &str) -> GanttDiagram {
        match mermaid_svg::parse(text).unwrap() {
            Diagram::Gantt(mut chart) => {
                calm(&mut chart, &Tools::new(&light())).unwrap();
                chart
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn dates_in_any_order() {
        assert_eq!(day("2024-02-01", "YYYY-MM-DD"), Some(19_754.0));
        assert_eq!(day("01.02.2024", "DD.MM.YYYY"), Some(19_754.0));
        assert_eq!(day("2024-02-01 06:00", "YYYY-MM-DD HH:mm"), Some(19_754.25));
        assert_eq!(day("2024-02", "YYYY-MM-DD"), None);
        assert_eq!(day("soon", "YYYY-MM-DD"), None);
    }

    #[test]
    fn a_plan_begins_where_its_dates_do() {
        let chart = plan("gantt\nsection a\nfirst: 3d\nsecond: 2024-02-01, 5d");
        assert_eq!(span(&chart, 1.0), (19_754.0, 5.0));
        let chart = plan("gantt\nsection a\nfirst: 3d\nsecond: 5d");
        assert!(span(&chart, 1.0).0 > 20_000.0, "today, not 1970");
    }

    #[test]
    fn marks_do_not_lie_on_each_other() {
        for (line, days, least) in [
            ("tickInterval 1day", 400, 30.0),
            ("tickInterval 1week", 20, 7.0),
            ("todayMarker off", 9000, 1461.0),
            ("todayMarker off", 100_000, 1461.0),
        ] {
            let until = write((19_754 + days) as f64 * DAY, "%Y-%m-%d", false);
            let source = format!("gantt\ndateFormat YYYY-MM-DD\n{line}\nsection a\nx: 2024-02-01, {until}");
            let chart = plan(&source);
            let picked = chart.tick_interval.as_deref().and_then(step);
            assert!(picked.is_none_or(|picked| picked >= least), "{line} over {days}: {picked:?}");
        }
    }

    #[test]
    fn weekends_of_many_years_are_not_drawn_one_by_one() {
        let source = "gantt\nexcludes weekends\nsection a\nx: 2024-01-01, 3000d\ny: 3000d";
        let svg = draw(Kind::Mermaid, source, &light()).unwrap().svg;
        assert!(svg.matches("<rect").count() < 20, "{}", svg.matches("<rect").count());
    }
}
