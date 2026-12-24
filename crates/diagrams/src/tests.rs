//! Over all kinds at once: the sources of the gallery, whole, half-typed and spoilt.

use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::Arc,
    time::Instant,
};

use resvg::usvg;

use crate::{Drawing, Kind, Mistake, Style, draw, paint_one};

pub fn light() -> Style {
    Style {
        dark: false,
        paper: [0xFD, 0xFC, 0xFA],
        panel: [0xF6, 0xF3, 0xEE],
        ink: [0x2A, 0x28, 0x25],
        soft: [0x6E, 0x69, 0x62],
        line: [0xE6, 0xE1, 0xD9],
        accent: [0xBC, 0x52, 0x29],
        font: "Inter".into(),
        font_size: 14.0,
    }
}

fn gallery() -> Vec<(String, Kind, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/gallery");
    let mut all: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|file| {
            let path = file.unwrap().path();
            let kind = match path.extension().and_then(|end| end.to_str()) {
                Some("mmd") => Kind::Mermaid,
                Some("flow") => Kind::Flowchart,
                Some("seq") => Kind::Sequence,
                Some("puml") => Kind::PlantUml,
                _ => Kind::VegaLite,
            };
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, kind, fs::read_to_string(&path).unwrap().replace("\r\n", "\n"))
        })
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(all.len() > 40);
    all
}

/// Without the net under it, so that a panic is seen, but with the same room to go deep.
fn bare(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(256 << 20).spawn(work).unwrap().join().unwrap();
}

fn try_one(name: &str, kind: Kind, source: &str) -> Result<Drawing, Mistake> {
    let start = Instant::now();
    let drawn = paint_one(kind, source, &light());
    assert!(start.elapsed().as_secs_f32() < 3.0, "{name} took {:?}:\n{source}", start.elapsed());
    if let Ok(drawing) = &drawn {
        for bad in ["NaN", "inf\"", "foreignObject", "<style", "<script", "<image", " href=", "\u{200B}"] {
            assert!(!drawing.svg.contains(bad), "{name}: {bad} in the drawing of\n{source}");
        }
        assert!(drawing.width >= 1.0 && drawing.height >= 1.0);
    }
    if let Err(mistake) = &drawn {
        let last = source.lines().count();
        assert!(mistake.line.is_none_or(|line| line < last.max(1)), "{name}: {mistake:?} of {last} lines");
        assert!(!mistake.text.is_empty());
    }
    drawn
}

/// The fonts of the program, if they are there.
fn fonts() -> Option<usvg::Options<'static>> {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/assets/fonts");
    let mut options = usvg::Options::default();
    Arc::make_mut(&mut options.fontdb).load_fonts_dir(&fonts);
    fonts.exists().then_some(options)
}

#[test]
fn everything_is_drawn_and_can_be_read() {
    let own = fonts();
    let known = own.is_some();
    let options = own.unwrap_or_default();
    for (name, kind, source) in gallery() {
        for (font, size) in [("Inter", 14.0), ("Noto Serif", 18.0), ("JetBrains Mono", 14.0)] {
            let style = Style { font: font.into(), font_size: size, dark: size > 14.0, ..light() };
            let drawing = draw(kind, &source, &style).unwrap_or_else(|mistake| panic!("{name}: {mistake:?}"));
            let tree = usvg::Tree::from_str(&drawing.svg, &options).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!((tree.size().width(), tree.size().height()), (drawing.width, drawing.height), "{name}");
            if known {
                inside(&name, tree.root(), &drawing);
            }
        }
    }
}

#[test]
fn letters_are_as_wide_as_we_think() {
    let Some(options) = fonts() else { return };
    for font in ["Inter", "Noto Serif", "JetBrains Mono"] {
        for text in ["Открыть файл и сохранить", "How are you, John?", "ЖУРНАЛ №5: 1 234,56 ₽", "«Щёлк» — fjord"]
        {
            for weight in ["normal", "bold"] {
                let svg = format!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"999\" height=\"99\"><text y=\"50\" font-size=\"20\" \
                     font-family=\"{font}\" font-weight=\"{weight}\" text-decoration=\"underline\">{text}</text></svg>"
                );
                let tree = usvg::Tree::from_str(&svg, &options).unwrap();
                let real = tree.root().abs_bounding_box().width();
                let ours = crate::text::Face::of(font).width(text, 20.0, weight == "bold");
                assert!((0.98..1.05).contains(&(ours / real)), "{font} {weight} \"{text}\": {ours} for {real}");
            }
        }
    }
}

/// No text may go over the edge.
fn inside(name: &str, group: &usvg::Group, drawing: &Drawing) {
    for one in group.children() {
        match one {
            usvg::Node::Group(group) => inside(name, group, drawing),
            usvg::Node::Text(text) => {
                let place = text.abs_bounding_box();
                let fits = place.left() >= -1.0
                    && place.top() >= -1.0
                    && place.right() <= drawing.width + 1.0
                    && place.bottom() <= drawing.height + 1.0;
                let words: String = text.chunks().iter().map(|chunk| chunk.text()).collect();
                assert!(fits, "{name}: \"{words}\" at {place:?} of {}x{}", drawing.width, drawing.height);
            }
            _ => {}
        }
    }
}

#[test]
fn half_typed_sources_do_no_harm() {
    bare(|| {
        for (name, kind, source) in gallery() {
            for (at, _) in source.char_indices() {
                _ = try_one(&name, kind, &source[..at]);
            }
        }
    });
}

#[test]
fn spoilt_sources_do_no_harm() {
    bare(|| {
        let mut seed = 7 + rounds() as u64;
        let mut next = move |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below.max(1)
        };
        let mut bad: Vec<String> = Vec::new();
        const BITS: [&str; 24] = [
            "\"", "(", ")", "[", "]", "{", "}", "-->", ":", ";", "\n", " ", "<", ">", "|", "end\n", "#", "-", "0",
            "1e309", "Ж", "日本", "🙂", "\t",
        ];
        for (name, kind, source) in gallery() {
            let letters: Vec<char> = source.chars().collect();
            for _ in 0..rounds() {
                let mut spoilt = letters.clone();
                for _ in 0..1 + next(4) {
                    let (from, long) = (next(spoilt.len()), next(12));
                    let to = (from + long).min(spoilt.len());
                    match next(3) {
                        0 => drop(spoilt.drain(from..to)),
                        1 => {
                            let part = spoilt[from..to].to_vec();
                            let at = next(spoilt.len());
                            spoilt.splice(at..at, part);
                        }
                        _ => drop(spoilt.splice(from..from, BITS[next(BITS.len())].chars())),
                    }
                }
                let spoilt = spoilt.into_iter().collect::<String>();
                let done = catch_unwind(AssertUnwindSafe(|| _ = try_one(&name, kind, &spoilt)));
                if done.is_err() {
                    bad.push(format!("{name}:\n{spoilt}"));
                }
            }
        }
        assert!(bad.is_empty(), "{} of them, the first is {}", bad.len(), bad[0]);
    });
}

/// Lines of one example between those of another, as somebody has them who puts two together.
#[test]
fn mixed_sources_do_no_harm() {
    bare(|| {
        let mut seed = 11 + rounds() as u64;
        let mut next = move |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below.max(1)
        };
        let all = gallery();
        let mut bad: Vec<String> = Vec::new();
        for (name, kind, source) in &all {
            let same: Vec<&String> = all.iter().filter(|other| other.1 == *kind).map(|other| &other.2).collect();
            for _ in 0..rounds() {
                let mut lines: Vec<&str> = source.lines().collect();
                let other: Vec<&str> = same[next(same.len())].lines().collect();
                for _ in 0..1 + next(6) {
                    let (from, long) = (next(other.len()), 1 + next(3));
                    // The first line says what it is.
                    let at = 1 + next(lines.len());
                    let some = other[from..(from + long).min(other.len())].iter().copied();
                    lines.splice(at.min(lines.len())..at.min(lines.len()), some);
                }
                let mixed = lines.join("\n");
                if catch_unwind(AssertUnwindSafe(|| _ = try_one(name, *kind, &mixed))).is_err() {
                    bad.push(format!("{name}:\n{mixed}"));
                }
            }
        }
        assert!(bad.is_empty(), "{} of them, the first is {}", bad.len(), bad[0]);
    });
}

/// `DIAGRAM_ROUNDS=5000` looks longer for trouble.
fn rounds() -> usize {
    std::env::var("DIAGRAM_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(60)
}

#[test]
fn nothing_is_too_deep_or_too_long() {
    let many = |text: &str, count: usize| text.repeat(count);
    let cases = [
        (Kind::Mermaid, format!("sequenceDiagram\n{}", many("loop a\n", 5000))),
        (Kind::Mermaid, format!("sequenceDiagram\n{}A->>B: x\n{}", many("alt a\n", 3000), many("end\n", 3000))),
        (Kind::Mermaid, format!("flowchart TD\n{}", many("subgraph a\n", 4000))),
        (Kind::Mermaid, format!("flowchart TD\n{}", many("A[", 20_000))),
        (Kind::Mermaid, format!("stateDiagram-v2\n{}", many("state a {\n", 4000))),
        (Kind::Mermaid, (0..300).map(|n| format!("{}x\n", many(" ", n))).fold("mindmap\n".into(), |a, b| a + &b)),
        (
            Kind::Mermaid,
            (0..900).map(|n| format!("a{n} --> a{}\n", n * 7 % 90)).fold("graph LR\n".into(), |a, b| a + &b),
        ),
        (Kind::Mermaid, format!("zenuml\n{}", many("a.b() {\n", 5000))),
        (Kind::Mermaid, format!("block-beta\n{}", many("block:a\n", 5000))),
        (Kind::VegaLite, many("[", 100_000)),
        (Kind::VegaLite, many("{\"layer\":[", 1000)),
        (Kind::PlantUml, format!("start\n{}", many("if (a) then (b)\n", 5000))),
        (Kind::PlantUml, format!("start\n{}", many("if (a) then (b)\nelseif (c) then (d)\n", 1500))),
        (Kind::PlantUml, format!("start\n{}", many("fork\n", 5000))),
        (Kind::PlantUml, format!("class A\n{}", many("package x {\n", 5000))),
        (Kind::PlantUml, format!("[A] --> [B]\n{}", many("node x {\n", 5000))),
        (Kind::PlantUml, format!("@startmindmap\n{}", (1..200).map(|n| many("*", n) + " a\n").collect::<String>())),
        (Kind::Sequence, many("A->B: x\n", 5000)),
        (Kind::Flowchart, format!("a=>start: x\n{}", many("a->a\n", 5000))),
    ];
    for (kind, source) in cases {
        let start = Instant::now();
        let drawn = draw(kind, &source, &light());
        let head: String = source.chars().take(30).collect();
        assert!(start.elapsed().as_secs() < 7, "{kind:?} {head}");
        if let Err(mistake) = drawn {
            assert_ne!(mistake.text, "this diagram cannot be drawn", "{kind:?} {head}");
        }
    }
}

#[test]
fn wrong_sources_say_why() {
    for (kind, source, line) in [
        (Kind::Mermaid, "", None),
        (Kind::Mermaid, "  \n ", None),
        (Kind::Mermaid, "flowchart", None),
        (Kind::Mermaid, "\nfoo\n A-->B", Some(1)),
        (Kind::Mermaid, "pie\n\"a\" : x", Some(1)),
        (Kind::Mermaid, "---\ntitle: x\n---\npie\n\"a\" : x", Some(4)),
        (Kind::Mermaid, "%%{init: {}}%%\n%%{init: {\n}}%%\npie\n\"a\" : x", Some(4)),
        (Kind::Mermaid, "architecture\nservice a]b[", Some(1)),
        (Kind::Mermaid, "radar\naxis a[\"x\"], b\"], c[\"y", Some(1)),
        (Kind::Flowchart, "", None),
        (Kind::Flowchart, "st=>nothing: x", Some(0)),
        (Kind::Sequence, "A->B: x\n???", Some(1)),
        (Kind::PlantUml, "@startuml\n@enduml", None),
        (Kind::PlantUml, "@startgantt\nx", Some(0)),
        (Kind::VegaLite, "{\n\"mark\": bar", Some(1)),
        (Kind::VegaLite, "{}", None),
        (Kind::VegaLite, "[]", None),
        (Kind::VegaLite, "{\"mark\":\"bar\",\"data\":{\"url\":\"https://example.com/x.json\"}}", None),
    ] {
        let mistake = draw(kind, source, &light()).expect_err(source);
        assert_eq!(mistake.line, line, "{source:?}: {}", mistake.text);
        println!("{kind:?}: {}", mistake.text);
    }
}

#[test]
fn odd_styles_do_no_harm() {
    for (font, size) in [("\"Fancy\" & <Co>", 14.0), ("", 0.0), ("JetBrains Mono", f32::NAN), ("x", 1e9)] {
        let style = Style { font: font.into(), font_size: size, ..light() };
        let drawing = draw(Kind::Mermaid, "graph TD\nA-->B", &style).unwrap();
        usvg::Tree::from_str(&drawing.svg, &usvg::Options::default()).unwrap();
    }
}

#[test]
fn what_somebody_writes_stays_text() {
    let source = "sequenceDiagram\nA->>B: <script>alert(1)</script> & \"x\"\nNote over A: <img src=x onerror=y>";
    let drawing = draw(Kind::Mermaid, source, &light()).unwrap();
    assert!(!drawing.svg.contains("<script") && !drawing.svg.contains("<img"));
    let source = "graph TD\nA[\"<a href='http://x'>l</a>\"]\nclick A \"http://y\"\nstyle A fill:url(http://z)";
    let drawing = draw(Kind::Mermaid, source, &light()).unwrap();
    assert!(!drawing.svg.replace("http://www.w3.org", "").contains("http"));
}

/// Whatever a source talks the drawing into, an exported page must not run it or load it.
#[test]
fn nothing_reaches_out_of_a_drawing() {
    let own = "\"/><script>boo()</script><image href='file:///c:/x.png'/><rect x=\"";
    for source in [
        format!("C4Context\nPerson(a, \"A\")\nUpdateElementStyle(a, $bgColor={own}, $fontColor=\"url(http://x/y)\")"),
        "C4Context\nPerson(a, \"A\")\nUpdateElementStyle(a, $bgColor=\"url(http://x/y)\", $borderColor=\"url(//x/y)\")"
            .into(),
        format!("gantt\ntodayMarker stroke:url(http://x);{own}\nsection a\nb: 3d"),
        format!("flowchart LR\nA[<span style='color:url(http://x)'>a</span>] --> B[{own}]\nstyle A fill:{own}"),
        format!("sankey-beta\na,b,1\n%%{{init: {{'sankey': {{'linkColor': '{own}'}}}}}}%%"),
        "---\nconfig:\n  sankey:\n    linkColor: 'url(http://x/y)'\n---\nsankey-beta\na,b,1".into(),
        format!("block-beta\na[\"x\"]\nstyle a fill:{own}"),
    ] {
        let Ok(drawing) = draw(Kind::Mermaid, &source, &light()) else { continue };
        let svg = drawing.svg.replace("http://www.w3.org", "").to_lowercase();
        for bad in ["<script", "<image", " href=", "=\"url(http", "=\"url(//", " onload", "javascript:"] {
            assert!(!svg.contains(bad), "{bad} in the drawing of\n{source}\n{svg}");
        }
    }
}

/// An exported page has all drawings in it, and `url(#…)` finds the first thing of that name on the page.
#[test]
fn two_drawings_share_no_names() {
    let names = |source: &str| -> Vec<String> {
        let svg = draw(Kind::Mermaid, source, &light()).unwrap().svg;
        let names: Vec<String> =
            svg.split(" id=\"").skip(1).map(|rest| rest.split('"').next().unwrap().to_string()).collect();
        for name in svg.split("=\"url(#").skip(1).map(|rest| rest.split(')').next().unwrap()) {
            assert!(names.iter().any(|own| own == name), "{name} is nowhere in {svg}");
        }
        names
    };
    let (one, two) = (names("sankey-beta\na,b,1\nb,c,1"), names("sankey-beta\nx,y,1\ny,z,1"));
    assert!(!one.is_empty() && one.iter().all(|name| !two.contains(name)), "{one:?} {two:?}");
}

/// A few kilobytes that would fill the memory, or go through all names for each name.
#[test]
fn many_small_things_take_neither_room_nor_time() {
    let people: String = (0..5000).map(|n| format!("actor a{n}\n")).collect();
    let rows: Vec<String> = (0..20_000).map(|n| format!("{{\"a\":\"n{n}\",\"b\":{n}}}")).collect();
    let rows = rows.join(",");
    let field = |name: &str, kind: &str| format!("{{\"field\":\"{name}\",\"type\":\"{kind}\"}}");
    let chart = format!(
        "{{\"data\":{{\"values\":[{rows}]}},\"mark\":\"bar\",\"encoding\":{{\"x\":{},\"y\":{},\"color\":{}}}}}",
        field("a", "nominal"),
        field("b", "quantitative"),
        field("a", "nominal")
    );
    let numbers =
        format!("{{\"data\":{{\"values\":[{}1]}},\"mark\":\"bar\",\"encoding\":{{}}}}", "1,".repeat(1_500_000));
    for (kind, source) in [
        (Kind::PlantUml, format!("{people}{}", "...\n".repeat(10_000))),
        (Kind::Sequence, "A->B: x\n".repeat(200_000)),
        (Kind::Flowchart, "a=>start: x\n".repeat(100_000)),
        (Kind::PlantUml, format!("class A\n{}", "package x {\nclass B\n".repeat(4000))),
        (Kind::VegaLite, chart),
        (Kind::VegaLite, numbers),
    ] {
        let start = Instant::now();
        let drawn = draw(kind, &source, &light());
        let head: String = source.chars().take(40).collect();
        if let Err(mistake) = &drawn {
            assert!(!mistake.text.contains("takes too long"), "{kind:?} {head}");
        }
        assert!(start.elapsed().as_secs_f32() < 3.0, "{kind:?} {head}: {:?}", start.elapsed());
    }
}

/// Letters of icon fonts stand for boxes and figures while a drawing is made; somebody may have them in his text.
#[test]
fn icons_of_fonts_are_no_figures() {
    let drawing = draw(Kind::Mermaid, "flowchart LR\nA[\u{E100} person] --> B[\u{E200}]", &light()).unwrap();
    assert!(drawing.svg.contains("person"), "{}", drawing.svg);
}

#[test]
fn kinds_by_their_words() {
    assert_eq!(Kind::of(" Mermaid "), Some(Kind::Mermaid));
    assert_eq!(Kind::of("vega-lite"), Some(Kind::VegaLite));
    assert_eq!(Kind::of("puml"), Some(Kind::PlantUml));
    assert_eq!(Kind::of("rust"), None);
}
