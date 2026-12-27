use super::*;

fn made(text: &str) -> String {
    piece(text, &Body::default())
}

#[test]
fn a_page_has_the_text_and_coloured_code() {
    let text = "---\nsecret: 1\n---\n# Привет\n\n```rust\nlet a = \"<\";\n```\n\n| a |\n|---|\n| 1 |\n";
    let page = page(text, &Body::default(), &Page { title: "a < b".into(), ..Page::default() });
    assert!(page.contains("<title>a &lt; b</title>") && page.contains("<h1 id=\"привет\">Привет</h1>"), "{page}");
    assert!(page.contains("<table>") && page.contains("<span class=\"k\">let</span>") && page.contains("&lt;"));
    assert!(!page.contains("secret"));
    // Nothing is fetched from anywhere, and nothing in the text runs.
    let addresses = page.replace("http://www.w3.org/2000/svg", "");
    assert!(!addresses.contains("http://") && !addresses.contains("https://") && page.contains("script-src 'none'"));
}

#[test]
fn marks_beyond_plain_markdown() {
    assert_eq!(made("a ==b **c** d== e"), "<p>a <mark>b <strong>c</strong> d</mark> e</p>\n");
    assert_eq!(made("a == b and c==d"), "<p>a == b and c==d</p>\n", "a comparison is no marker");
    assert_eq!(made("**a ==b** c=="), "<p><strong>a ==b</strong> c==</p>\n", "the two must stand in one piece");
    assert_eq!(made(":tada: \\:tada: 10:30:15 `:tada:`"), "<p>🎉 :tada: 10:30:15 <code>:tada:</code></p>\n");
    let with = Body { marks: Marks { sub_sup: true, ..Marks::default() }, ..Body::default() };
    assert_eq!(piece("H~2~O x^2^ ~~no~~", &with), "<p>H<sub>2</sub>O x<sup>2</sup> <del>no</del></p>\n");
    assert_eq!(piece("2^3 and 4^5 ~a b~ e^*x*^", &with), "<p>2^3 and 4^5 <sub>a b</sub> e<sup><em>x</em></sup></p>\n");
    assert_eq!(made("x^2^"), "<p>x^2^</p>\n");
    let without = Body { marks: Marks { highlight: false, html: false, ..Marks::default() }, ..Body::default() };
    assert_eq!(piece("==a== <b>x</b>", &without), "<p>==a== &lt;b&gt;x&lt;/b&gt;</p>\n");
}

#[test]
fn bare_addresses_lead_somewhere() {
    let html = made("see https://a.b/c_d_(e)). And www.x.org, `https://no.no` [t](https://y.z)");
    assert!(html.contains("<a href=\"https://a.b/c_d_(e)\">https://a.b/c_d_(e)</a>). And"), "{html}");
    assert!(html.contains("<a href=\"https://www.x.org\">www.x.org</a>,"), "{html}");
    assert!(html.contains("<code>https://no.no</code>") && html.contains("<a href=\"https://y.z\">t</a>"), "{html}");
}

#[test]
fn notes_called_by_name_are_links() {
    for (text, html) in [
        ("[[План]]", "<a href=\"План.md\">План</a>"),
        ("[[a b#Два слова|сюда]]!", "<a href=\"a%20b.md#два-слова\">сюда</a>!"),
        ("[[#Два слова]]", "<a href=\"#два-слова\">#Два слова</a>"),
        ("![[схема.png]]", "<img src=\"схема.png\" alt=\"схема.png\" />"),
        ("![[План]] :tada:", "<a href=\"План.md\">План</a> 🎉"),
        // Words in brackets of their own, and what only looks like a name.
        ("[[1]](https://a.b/c)", "<a href=\"https://a.b/c\">[1]</a>"),
        (
            "[[1]](https://a.b/c \"x\") `[[2]](d.md)`",
            "<a href=\"https://a.b/c\" title=\"x\">[1]</a> <code>[[2]](d.md)</code>",
        ),
        ("[[Да]](так думаю)", "<a href=\"Да.md\">Да</a>(так думаю)"),
        ("[[1, 2], [3, 4]]", "[[1, 2], [3, 4]]"),
        ("[[1], [2|*x*]]", "[[1], [2|<em>x</em>]]"),
    ] {
        // The writer of the parser puts letters beyond the Latin ones into codes.
        let made = links_as_written(&made(text));
        assert_eq!(made, format!("<p>{html}</p>\n"), "{text}");
    }
    let without = Body { marks: Marks { wiki: false, ..Marks::default() }, ..Body::default() };
    assert_eq!(piece("[[a]] [[1]](b.md)", &without), "<p>[[a]] <a href=\"b.md\">[1]</a></p>\n");
    let dir = tempfile::tempdir().unwrap();
    let whole = piece("[[a b#C]]", &Body { folder: Some(dir.path().into()), ..Body::default() });
    assert!(whole.contains("<a href=\"file:///") && whole.contains("/a%20b.md#c\">a b#C</a>"), "{whole}");
    let (text, _) = for_pandoc("==[[a|b]]== [[c#D e]] ![[f.png]] ![[g|]] [[1, 2], [3]] [[1]](h.md)", &Marks::default());
    assert_eq!(text, "[[b](a.md)]{.mark} [c#D e](c.md#d-e) ![f.png](f.png) [g](g.md) [[1, 2], [3]] [[1]](h.md)");
}

fn links_as_written(html: &str) -> String {
    let mut out = String::new();
    for (at, part) in html.split('"').enumerate() {
        out.push_str(if at > 0 { "\"" } else { "" });
        // `a%20b` stays: only what is no letter of the address itself was put in codes.
        let plain = plain(&part.replace("%20", "%2520"));
        out.push_str(&plain);
    }
    out
}

#[test]
fn notes_are_gathered_at_the_end() {
    let html = made("One[^b] two[^a] again[^b].\n\n[^a]: first\n[^b]: second *b*\n[^c]: nobody\n\nLast.");
    let notes = html.find("<section class=\"notes\">").expect("notes");
    assert!(html.find("Last.").unwrap() < notes);
    assert!(html.contains("One<sup class=\"note\"><a href=\"#note-1\" id=\"note-back-1\">1</a></sup>"), "{html}");
    assert!(
        html.contains("<li id=\"note-1\"><p>second <em>b</em> <a class=\"back\" href=\"#note-back-1\">↩</a>"),
        "{html}"
    );
    assert!(html.contains("#note-back-1-2") && html.contains("<li id=\"note-3\"><p>nobody"), "{html}");
}

#[test]
fn alerts_tasks_and_breaks() {
    let html = made("> [!WARNING]\n> Hot\n\n- [x] a\n- [ ] b\n");
    assert!(
        html.contains("<blockquote class=\"alert warning\">\n<p class=\"title\"><strong>Warning</strong></p>"),
        "{html}"
    );
    assert!(html.contains("checked=\"\"/>"), "{html}");
    assert_eq!(made("a\nb"), "<p>a\nb</p>\n");
    assert_eq!(piece("a\nb", &Body { breaks: true, ..Body::default() }), "<p>a<br />\nb</p>\n");
}

#[test]
fn headings_have_names_and_numbers() {
    let body = Body {
        numbers: true,
        contents: Some(Contents { title: "Оглавление".into(), first_level: false }),
        ..Body::default()
    };
    let html = piece("# T\n\n[TOC]\n\n## A\n### B `c`\n## A\n#### D\n", &body);
    assert!(html.contains("<h1 id=\"t\">T</h1>"), "{html}");
    assert!(html.contains("<h2 id=\"a\"><span class=\"number\">1.</span> A</h2>"), "{html}");
    assert!(html.contains("<h3 id=\"b-c\"><span class=\"number\">1.1</span> B <code>c</code></h3>"), "{html}");
    assert!(html.contains("<h2 id=\"a-1\"><span class=\"number\">2.</span> A</h2>"), "{html}");
    assert!(html.contains("<h4 id=\"d\"><span class=\"number\">2.1.1</span> D</h4>"), "{html}");
    let nav = "<nav class=\"contents\">\n<p class=\"title\">Оглавление</p>\n<ul>\n<li><a href=\"#a\">1. A</a><ul>\n<li><a href=\"#b-c\">1.1 B c</a></li>\n</ul>\n</li>\n<li><a href=\"#a-1\">2. A</a><ul>\n<li><a href=\"#d\">2.1.1 D</a></li>\n</ul>\n</li>\n</ul>\n</nav>";
    assert!(html.contains(nav), "{html}");
    assert!(made("[TOC]").contains("[TOC]"), "without a table of contents the line stays");
}

#[test]
fn front_matter_of_all_kinds() {
    let shown = Body { front_matter: true, ..Body::default() };
    for text in ["---\na: 1\n---\n\nx", "+++\na = 1\n+++\n\nx", ";;;\n{\"a\": 1}\n;;;\n\nx", "{\n\"a\": 1\n}\n\nx"] {
        assert_eq!(made(text), "<p>x</p>\n", "{text}");
        let html = piece(text, &shown);
        assert!(
            html.starts_with("<pre class=\"front\">") && html.contains('1') && html.ends_with("<p>x</p>\n"),
            "{html}"
        );
    }
}

#[test]
fn formulas_are_drawn_and_bring_their_letters() {
    let text = "a $x^2$ b\n\n$$\n\\frac{1}{2}\n$$\n\n```math\n\\sqrt{x}\n```\n\n$\\bad{x}$";
    let page = page(text, &Body::default(), &Page::default());
    assert_eq!(page.matches("<svg class=\"math\"").count(), 3, "{page}");
    assert_eq!(page.matches("<span class=\"formula\">").count(), 2);
    assert!(page.contains("@font-face { font-family: KaTeX_Math") && !page.contains("KaTeX_Fraktur"));
    assert!(page.contains("<code class=\"bad\""));
    // Two roots on a page do not share the names of their parts.
    let two = made("$\\sqrt{x}$ $\\sqrt{y}$");
    assert!(two.contains("id=\"m1c1\"") && two.contains("id=\"m2c1\""), "{two}");
    // Elsewhere the source stays: there are no letters to draw with.
    let of = |purpose| piece("$x^2$", &Body { purpose, ..Body::default() });
    assert_eq!(of(Purpose::Paste), "<p>$x^2$</p>\n");
    assert_eq!(of(Purpose::Source), "<p><span class=\"math inline\">\\(x^2\\)</span></p>\n");
    let off = Body { marks: Marks { math: false, ..Marks::default() }, ..Body::default() };
    assert_eq!(piece("$x$", &off), "<p>$x$</p>\n");
}

/// Texts of strangers that try to run something.
const HOSTILE: &str = "a <script>alert(1)</script> <b onclick=\"alert(1)\" OnMouseOver=x>b</b>\n\n\
<img src=\"x.png\"\nonerror=\"alert(1)\" alt=\"c\">\n\n<SCRIPT\nsrc=\"//e.org/x.js\">\n\nalert(1)\n</SCRIPT>\n\n\
<svg onload=alert(1)><a xlink:href=\"javascript:alert(1)\"><text>d</text></a></svg>\n\n\
<a href=\" jAva&#10;script:alert(1)\">e</a> <iframe srcdoc=\"&lt;script>alert(1)&lt;/script>\" src=\"https://e.org\"></iframe>\n\n\
<base href=\"https://e.org\"><meta http-equiv=\"refresh\" content=\"0;url=https://e.org\"> <object data=\"x.svg\">f</object>\n\n\
[g](javascript:alert(1)) [h](<JavaScript:alert(1)>) <javascript:alert(1)> [i][j] ![k](javascript:alert(1))\n\n\
[j]: vbscript:x \"title\"\n\n[l](data:text/html;base64,PHNjcmlwdD4=) [m](https://e.org/javascript:x)\n\n\
```\" onclick=\"alert(1)\n<script>alert(1)</script>\n```\n\n# \" onclick=alert(1) <script>alert(1)</script>\n";

#[test]
fn nothing_in_a_text_runs() {
    for purpose in [Purpose::Paste, Purpose::Source, Purpose::Page] {
        let body =
            Body { purpose, contents: Some(Contents { title: "C".into(), first_level: true }), ..Body::default() };
        let html = piece(&format!("[TOC]\n\n{HOSTILE}"), &body);
        // Words may look like anything: only what is in a tag counts.
        let tags: Vec<String> = html.split('<').skip(1).map(|t| t.split('>').next().unwrap().to_lowercase()).collect();
        assert!(!tags.iter().any(|t| t.starts_with("a href=\"javascript") || t.contains("vbscript:")), "{html}");
        assert!(html.contains("https://e.org/javascript:x") && html.contains('g') && html.contains('l'), "{html}");
        assert!(!tags.iter().any(|t| t.starts_with("base") || t.starts_with("meta")), "{html}");
        if purpose == Purpose::Page {
            // The rest the page itself forbids.
            continue;
        }
        for bad in ["script", "base", "meta", "object", "/script"] {
            assert!(!tags.iter().any(|t| t.split([' ', '\n']).next() == Some(bad)), "<{bad}> in {html}");
        }
        for tag in &tags {
            assert!(!tag.contains(" on") || tag.contains("id=\""), "<{tag}> in {html}");
            assert!(!tag.contains("srcdoc") && !tag.contains("=\"javascript") && !tag.contains("data:text"), "{tag}");
        }
        for word in ["b</b>", "alt=\"c\"", "<text>d</text>", ">e</a>", "https://e.org\"></iframe>"] {
            assert!(html.contains(word), "{word} stays: {html}");
        }
    }
    let page = page(HOSTILE, &Body::default(), &Page::default());
    let rule = page.find("script-src 'none'; base-uri 'none'").unwrap();
    assert!(rule < page.find("<title>").unwrap() && rule < page.find("alert").unwrap());
    // A text without tags of its own is written as it always was.
    let source = Body { purpose: Purpose::Source, ..Body::default() };
    assert_eq!(piece("a  \nb & *c*", &source), "<p>a<br />\nb &amp; <em>c</em></p>\n");
}

#[test]
fn a_page_does_not_send_its_reader_away() {
    let of = |text: &str| {
        let page = page(text, &Body::default(), &Page::default());
        page.split_once("<article>").unwrap().1.to_string()
    };
    for bad in [
        "<META http-equiv=refresh content='0;url=https://e.org'>",
        "words <meta\nhttp-equiv=\"refresh\"\ncontent=\"0;url=https://e.org\"> words",
        "<div>\n<meta http-equiv=\"refresh\"\n content=\"0;url=https://e.org\">\n</div>",
        "<base\nhref=\"https://e.org/\">",
        "<noscript><meta http-equiv=refresh content='0;url=https://e.org'></noscript>",
        "<svg><desc><meta http-equiv=refresh content='0;url=https://e.org'></desc></svg>",
    ] {
        let text =
            format!("# A\n\n[a](#a) $\\sqrt{{x}}$\n\n{bad}\n\n<b title=\"b\">c</b><br>\n\n```rust\nlet a;\n```\n");
        let html = of(&text);
        assert!(!html.contains("e.org") && !clean::leads_away(&html), "{bad}: {html}");
        for stays in ["<h1 id=\"a\">A</h1>", "href=\"#a\"", " viewBox=\"", "<b title=\"b\">c</b><br>", ">let</span>"] {
            assert!(html.contains(stays), "{stays} beside {bad}: {html}");
        }
    }
    // The words alone are no tags, and a page without such tags is left as it is.
    assert!(of("`<meta>` and \\<base href=x>").contains("&lt;meta&gt;"));
    assert!(of("<object data=\"a.pdf\"></object><br/>").contains("<object data=\"a.pdf\"></object><br/>"));
}

#[test]
fn codes_in_addresses() {
    for (address, wanted) in [
        ("a%20b%2Fc %D0%B0", "a b/c а"),
        ("100%", "100%"),
        ("%zz%4", "%zz%4"),
        ("50%+1", "50%+1"),
        ("%ж", "%ж"),
        ("%FF", "%FF"),
        ("", ""),
    ] {
        assert_eq!(plain(address), wanted, "{address}");
    }
}

#[test]
fn addresses_that_run_something() {
    for bad in [
        "javascript:x",
        " JavaScript:x",
        "java\nscript:x",
        "\u{1}vbscript:x",
        "data:text/html,x",
        "DATA:image/svg+xml,x",
    ] {
        assert!(is_script(bad), "{bad:?}");
    }
    for good in ["", "https://a.b/javascript:x", "javascript.md", "data:image/png;base64,x", "#javascript:"] {
        assert!(!is_script(good), "{good:?}");
    }
}

#[test]
fn a_formula_is_one_whatever_its_lines_begin_with() {
    let source = |text: &str| piece(text, &Body { purpose: Purpose::Source, ..Body::default() });
    let of = |tex: &str| format!("<span class=\"math display\">\\[{tex}\\]</span>");
    let text = "a\n$$\nx\n- b\n\n# c\n= d\n$$\ne\n";
    assert_eq!(source(text), format!("<p>a\n{}\ne</p>\n", of("x\n- b\n\n# c\n= d")));
    let quote = source("> $$\n> y\n>\n> + z\n> $$\n> f\n");
    assert_eq!(quote, format!("<blockquote>\n<p>{}\nf</p>\n</blockquote>\n", of("y\n\n+ z")));
    let list = source("- $$\n  u\n\n  - v\n  $$\n- $$w$$\n");
    assert!(list.contains(&of("u\n\n- v")) && list.contains(&of("w")), "{list}");
    assert_eq!(
        (list.matches("<li>").count(), list.matches("<p>").count()),
        (2, list.matches("</p>").count()),
        "{list}"
    );
    // Two of them, one right after the other.
    assert_eq!(source("$$\na\n$$\n$$\nb\n$$"), format!("<p>{}\n{}</p>\n", of("a"), of("b")));
    // In code and in HTML nothing is a formula.
    assert_eq!(source("a\n\n    $$\n    b\n    $$\n"), "<p>a</p>\n<pre><code>$$\nb\n$$\n</code></pre>\n");
    assert!(made("<div>\n$$\nc\n$$\n</div>\n").contains("<div>\n$$\nc\n$$\n</div>"));
    let off = Body { marks: Marks { math: false, ..Marks::default() }, ..Body::default() };
    assert_eq!(piece("$$\na\n$$", &off), "<p>$$\na\n$$</p>\n");
    assert_eq!(for_pandoc("==a==\n\n$$\n==b==\n$$", &Marks::default()).0, "[a]{.mark}\n\n$$\n==b==\n$$");
}

#[test]
fn a_text_between_two_rules_is_not_lost() {
    // Properties stand at the very beginning only.
    let text = "One.\n\n---\nTwo: words\n---\n\n+++\nThree\n+++\n\nFour.";
    for text in [text.to_string(), format!("---\na: 1\n---\n{text}")] {
        for front_matter in [false, true] {
            let html = piece(&text, &Body { front_matter, ..Body::default() });
            for word in ["One.", "Two: words", "Three", "Four."] {
                assert!(html.contains(word), "{word} in {html}");
            }
        }
    }
    assert_eq!(made("---\na: 1\n...\nx"), "<p>x</p>\n");
}

#[test]
fn headings_and_notes_with_one_name() {
    let html = made("# A\n# A\n# A-1\n# A\n\nx[^1] y[^1]\n\n[^1]: first\n\n[^1]: second\n");
    let names: Vec<&str> = html.split(" id=\"").skip(1).map(|t| t.split('"').next().unwrap()).collect();
    assert_eq!(names[..4], ["a", "a-1", "a-1-1", "a-2"], "{html}");
    assert!(html.contains("<p>first") && !html.contains("second"), "{html}");
}

#[test]
fn a_letter_gets_its_colours_at_every_word() {
    let of = |purpose| piece("```rust\nlet a = 1;\n```\n\n|a|\n|-|\n\n- [x] b", &Body { purpose, ..Body::default() });
    let paste = of(Purpose::Paste);
    assert!(
        paste.contains("<span style=\"color: #a6266e\">let</span>") && paste.contains("<table border=\"1\""),
        "{paste}"
    );
    assert!(paste.contains("<li>☑ b"), "{paste}");
    let source = of(Purpose::Source);
    assert!(source.contains("<pre><code class=\"language-rust\">let a = 1;\n</code></pre>"), "{source}");
}

#[test]
fn files_beside_the_text_are_found() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("мои картинки")).unwrap();
    std::fs::write(dir.path().join("мои картинки/a b.png"), [1, 2, 3]).unwrap();
    let text = "![x](<мои картинки/a b.png>) ![y](мои%20картинки/a%20b.png?raw=true) ![z](https://e.org/a.png)\n\n<img src=\"мои картинки/a b.png\" width=\"20\">\n\n[other](b.md#part) [here](#x) [mail](mailto:a@b.c)";
    let mut body = Body { folder: Some(dir.path().into()), ..Body::default() };
    let html = piece(text, &body);
    let folder = file_address(dir.path());
    assert!(folder.starts_with("file:///"), "{folder}");
    let picture = format!("{folder}/%D0%BC%D0%BE%D0%B8%20%D0%BA%D0%B0%D1%80%D1%82%D0%B8%D0%BD%D0%BA%D0%B8/a%20b.png");
    assert!(html.matches(&picture).count() >= 2, "{html}");
    assert!(html.contains("src=\"https://e.org/a.png\"") && html.contains(&format!("{folder}/b.md#part")), "{html}");
    assert!(html.contains("href=\"#x\"") && html.contains("mailto:a@b.c"));
    body.pictures_inside = true;
    let html = piece(text, &body);
    assert_eq!(html.matches("data:image/png;base64,AQID").count(), 3, "{html}");
    assert!(html.contains("width=\"20\""));
}

#[test]
fn a_sheet_has_its_size_and_its_running_lines() {
    let header =
        Running { parts: ["{title}".into(), String::new(), "{page} / {pages} \"x\"".into()], size: 12.0, line: true };
    let paper =
        Paper { size: Some((210.0, 297.0)), margins: [20.0, 15.0, 20.0, 15.0], header, footer: Running::default() };
    let style = Page { title: "Т\\</style>".into(), paper: Some(paper), print_at_once: true, ..Page::default() };
    let page = page("<script>alert(1)</script>", &Body::default(), &style);
    assert!(page.contains("@page { size: 210mm 297mm; margin: 20mm 15mm 20mm 15mm;"), "{page}");
    assert!(
        page.contains("@top-right { content: \"\" counter(page) \" / \" counter(pages) \" \\22 x\\22 \""),
        "{page}"
    );
    assert!(!page.contains("@bottom") && page.contains("content: \"Т\\5c \\3c /style>\""), "{page}");
    // Our own line may run, that of the text may not.
    let word = page.split("'nonce-").nth(1).unwrap().split('\'').next().unwrap();
    assert!(page.contains(&format!("<script nonce=\"{word}\">addEventListener")) && word.len() == 16);
    assert!(page.contains("<script>alert(1)"));
}

#[test]
fn the_looks_and_the_own_style() {
    for look in [Look::Plain, Look::Book, Look::Compact] {
        let page = page("x", &Body::default(), &Page { look, ..Page::default() });
        assert!(!page.contains("/*=") && !page.contains("prefers-color-scheme: dark"), "{page}");
        assert_eq!(page.matches("</style>").count(), 1);
    }
    let own = Page {
        look: Look::Book,
        follows_dark: true,
        letters: Some(Letters { font: "Arial\"</style>".into(), size: 15.0, line_height: 1.4 }),
        css: "p { color: red } </style>".into(),
        ..Page::default()
    };
    let page = page("x", &Body::default(), &own);
    assert!(page.contains("prefers-color-scheme: dark") && page.contains("--size: 15px; --leading: 1.4;"), "{page}");
    assert!(page.contains("p { color: red }") && page.matches("</style>").count() == 1, "{page}");
}

#[test]
fn pandoc_gets_what_it_knows() {
    let read = |text: &str| for_pandoc(text, &Marks::default());
    assert_eq!(read("a ==b *c*== `==d==`\n\n[TOC]\n\nx"), ("a [b *c*]{.mark} `==d==`\n\n\nx".into(), true));
    assert_eq!(read("+++\na = 1\n+++\nx == y"), ("\nx == y".into(), false));
    assert_eq!(read("---\ntitle: a\n---\nx").0, "---\ntitle: a\n---\nx");
    assert_eq!(read("&amp; ==a==").0, "&amp; ==a==", "never a sign in the wrong place");
}
