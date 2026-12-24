use super::*;

macro_rules! reads {
    ($($html:expr => $markdown:expr),* $(,)?) => { $(assert_eq!(markdown($html), $markdown, "{}", $html);)* };
}

#[test]
fn words_and_their_marks() {
    reads! {
        "<p>a <b>b</b> <i>c</i> <s>d</s> <code>e</code></p>" => "a **b** *c* ~~d~~ `e`",
        "a<b> b </b>c" => "a **b** c",
        "<b>a</b><b>b</b><span><b> c</b></span>" => "**ab c**",
        "<b>a <i>b</i></b>" => "**a *b***",
        "<i>a <b>b</b> c</i>" => "*a **b** c*",
        "<u>a</u> <mark>b</mark> H<sub>2</sub>O x<sup>2</sup>" => "<u>a</u> ==b== H<sub>2</sub>O x<sup>2</sup>",
        "<code>a`b</code> <code>`</code>" => "``a`b`` `` ` ``",
        "one<br>two<br><br>three<br>" => "one  \ntwo\n\nthree",
        "<p>a\n   b&nbsp;&nbsp; c</p><p>&nbsp;</p>" => "a b c",
        "в&nbsp;доме" => "в\u{A0}доме",
        "" => "",
    }
}

#[test]
fn headings_rules_and_quotes() {
    reads! {
        "<h1>A</h1><h3><b>B</b> c</h3><p>d</p>" => "# A\n\n### B c\n\nd",
        "<h2>a<br>b</h2>" => "## a b",
        "a<hr>b" => "a\n\n---\n\nb",
        "<blockquote><p>a</p><p>b</p><blockquote>c</blockquote></blockquote>" => "> a\n>\n> b\n>\n> > c",
        "<dl><dt>a</dt><dd>b</dd></dl>" => "**a**\n\nb",
        "<div><div>a</div><div>b</div></div>" => "a\n\nb",
    }
}

#[test]
fn links_and_pictures() {
    reads! {
        "<a href=\"https://a.b/c\">x <b>y</b></a>z" => "[x **y**](https://a.b/c)z",
        "<b><a href=\"/a b\"> x </a></b>" => "**[x](</a b>)**",
        "<a href=\"https://a.b/c_d\">https://a.b/c_d</a> <a href=\"https://a.b/\">a.b</a>" => "https://a.b/c_d https://a.b/",
        "<a href=\"mailto:a@b.c\">a@b.c</a>" => "<a@b.c>",
        "<a href=\"javascript:x()\">a</a><a name=\"b\">b</a><a href=\"#c\"></a>" => "ab",
        "<a href=\"x(1\">a</a>" => "[a](<x(1>)",
        "<img src=\"a.png\" alt=\"b [c]\" title='d \"e\"'>" => "![b \\[c\\]](a.png \"d \\\"e\\\"\")",
        "<a href=\"u\"><img src=\"a.png\"></a>" => "[![](a.png)](u)",
        "<a href=\"u\"><h3>t</h3><p>p</p></a>" => "### [t](u)\n\n[p](u)",
        "<img alt=\"🎉\" src=\"emoji.png\">" => "🎉",
    }
    let huge = format!("a <img alt=\"b\" src=\"data:image/png;base64,{}\">", "A".repeat(5000));
    assert_eq!(markdown(&huge), "a b");
}

#[test]
fn lists() {
    reads! {
        "<ul><li>a</li><li>b<ul><li>c</li></ul></li></ul>" => "- a\n- b\n  - c",
        "<ol start=\"9\"><li>a</li><li>b<ul><li>c</li></ul></li></ol>" => "9. a\n10. b\n    - c",
        "<ul><li>a</li><ul><li>b</li></ul><li>c</li></ul>" => "- a\n  - b\n- c",
        "<ul><li><p>a</p><p>b</p></li><li>c</li></ul>" => "- a\n\n  b\n\n- c",
        "<ul><li><p>a</p></li><li><p>b</p></li></ul>" => "- a\n- b",
        "<ul><li><input type=\"checkbox\" checked> a</li><li><p><input type=\"checkbox\"> b</p></li></ul>" => "- [x] a\n- [ ] b",
        "<ul><li>☑ a</li><li>☐ b</li></ul>" => "- [x] a\n- [ ] b",
        "<ul><li>x<ul><li><input type=\"checkbox\">y</li></ul></li></ul>" => "- x\n  - [ ] y",
        "<ul><li><pre>a\nb</pre></li></ul>" => "- ```\n  a\n  b\n  ```",
        "<ul><li>a</li></ul><ul><li>b</li></ul>" => "- a\n\n<!-- -->\n\n- b",
    }
}

#[test]
fn what_a_page_says_is_not_always_sane() {
    reads! {
        "<ol start=\"18446744073709551615\"><li>a</li><li>b</li></ol>" => "1. a\n2. b",
        "<ol start=\"-3\"><li>a</li></ol>" => "1. a",
        // A line end inside of the word does not hide it.
        "<a href=\"java&#10;script:x()\">a</a> <a href=\"data:text/html,x\">b</a>" => "a b",
        "&amp;CounterClockwiseContourIntegral; &amp;; a &amp; b; &amp;#39;" => "\\&CounterClockwiseContourIntegral; &; a & b; \\&#39;",
    }
    let start = std::time::Instant::now();
    let row = "<tr>".to_string() + &"<td colspan=1000 rowspan=1000>a</td>".repeat(3000) + "</tr>";
    let text = markdown(&format!("<table>{}</table>", row.repeat(3)));
    assert!(text.matches('a').count() == 9000 && text.len() < 40_000_000, "{}", text.len());
    markdown(&format!("<p>{}</p>", "&amp;[*_$".repeat(40_000)));
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

#[test]
fn code_blocks_know_their_language() {
    reads! {
        "<pre><code class=\"hljs language-rust\">fn a() {\n    b\n}\n</code></pre>" => "```rust\nfn a() {\n    b\n}\n```",
        "<div class=\"highlight highlight-source-python\"><pre>a<br>b</pre></div>" => "```python\na\nb\n```",
        "<pre lang=\"js\">```\n</pre>" => "````js\n```\n````",
        "<div class=\"language-toml\"><pre>a</pre><pre>b</pre></div>" => "```\na\n```\n\n```\nb\n```",
        "<pre><div>a</div><div>b</div></pre>" => "```\na\nb\n```",
        "<pre>a &lt; b &amp;&amp; *c*</pre>" => "```\na < b && *c*\n```",
    }
}

#[test]
fn tables() {
    reads! {
        "<table><tr><th>a</th><th align=\"right\">b</th></tr><tr><td>1|2</td><td><b>3</b></td></tr></table>"
            => "| a | b |\n| --- | ---: |\n| 1\\|2 | **3** |",
        "<table><thead><tr><td><b>a</b></td><td style=\"text-align:center\">b</td></tr></thead><tbody><tr><td><p>1</p><p>2</p></td></tr></tbody></table>"
            => "| a | b |\n| --- | :---: |\n| 1<br>2 |  |",
        "<table><tr><td colspan=\"2\">a</td><td>b</td></tr><tr><td rowspan=\"2\">c</td><td>d</td><td>e</td></tr><tr><td>f</td><td>g</td></tr></table>"
            => "| a |  | b |\n| --- | --- | --- |\n| c | d | e |\n|  | f | g |",
        "<table><tr><td><p>only</p><ul><li>a</li></ul></td></tr></table>" => "only\n\n- a",
        "<table><tr><td>a</td><td><ul><li>x</li><li>y</li></ul></td></tr></table>" => "| a | • x<br>• y |\n| --- | --- |",
    }
}

#[test]
fn signs_that_are_no_marks_stay_signs() {
    reads! {
        "2 * 3 * 4 and a*b" => "2 * 3 * 4 and a\\*b",
        "*a*" => "\\*a\\*",
        "snake_case_name and _x_" => "snake_case_name and \\_x\\_",
        "<p># a</p><p>- b</p><p>1. c</p><p>&gt; d</p><p>---</p><p>2026. Год</p>" => "\\# a\n\n\\- b\n\n1\\. c\n\n\\> d\n\n\\---\n\n2026\\. Год",
        "#tag -5 1.5" => "#tag -5 1.5",
        "&lt;b&gt; a &lt; b &amp;amp; R&amp;D" => "\\<b> a < b \\&amp; R&D",
        "[a](b) [c] [^1]" => "\\[a](b) [c] \\[^1]",
        "a\\*b C:\\dir" => "a\\\\*b C:\\dir",
        "from $5 to $6; $x$" => "from \\$5 to \\$6; \\$x\\$",
    }
    // And they read back as what they were.
    for text in ["*a*", "_x_ `b` `c`", "# a", "1. b", "<i>", "[a](b)", "~~x~~ ==y==", "\\*", "&copy;", "+ a", "$a$ $b$"]
    {
        let mut html = String::new();
        crate::html::escape(text, &mut html);
        let back = crate::html::piece(&markdown(&format!("<p>{html}</p>")), &crate::html::Body::default());
        assert_eq!(back.trim(), format!("<p>{}</p>", html.replace("&quot;", "\"")), "{text}");
    }
}

#[test]
fn nothing_of_the_machinery_comes_along() {
    reads! {
        "<html><head><title>t</title><style>p{}</style></head><body><script>x()</script><!-- c --><p>a</p><svg><text>b</text></svg><button>c</button></body></html>" => "a",
        "<p>a<span style=\"display: none\">b</span></p><p hidden>c</p>" => "a",
        "<h2 id=\"x\"><a class=\"anchor\" href=\"#x\"><svg></svg></a>T</h2>" => "## T",
    }
}

#[test]
fn a_page_from_the_browser() {
    let html = "<html>\r\n<body>\r\n<!--StartFragment--><h2 style=\"box-sizing: border-box; font-weight: 600;\">Заголовок</h2><p style=\"margin: 0px 0px 16px; color: rgb(31, 35, 40); font-style: normal; font-weight: 400;\">Текст с<span> </span><strong style=\"font-weight: 600;\">жирным</strong><span> </span>и<span> </span><a href=\"https://e.org/\" style=\"color: blue;\">ссылкой</a>.</p><!--EndFragment-->\r\n</body>\r\n</html>";
    assert_eq!(richer(html).as_deref(), Some("## Заголовок\n\nТекст с **жирным** и [ссылкой](https://e.org/)."));
}

#[test]
fn google_docs() {
    let html = r#"<meta charset='utf-8'><b style="font-weight:normal;" id="docs-internal-guid-1"><h1 dir="ltr"><span style="font-size:20pt;font-weight:400;">Title</span></h1><p dir="ltr"><span style="font-weight:400;font-style:normal;">plain </span><span style="font-weight:700;">bold</span><span style="font-weight:400;font-style:italic;"> slanted</span></p><ul style="margin-top:0;"><li dir="ltr" aria-level="1"><p dir="ltr" role="presentation"><span style="font-weight:400;">one</span></p></li><ul><li dir="ltr" aria-level="2"><p><span style="font-weight:400;text-decoration:line-through;">two</span></p></li></ul></ul><ul><li role="checkbox" aria-checked="true"><img src="data:image/png;base64,AAAA" aria-roledescription="checkbox"><p><span>done</span></p></li><li role="checkbox" aria-checked="false"><img src="data:image/png;base64,AAAA"><p><span>not done</span></p></li></ul></b><br class="Apple-interchange-newline">"#;
    let text = "# Title\n\nplain **bold** *slanted*\n\n- one\n  - ~~two~~\n\n<!-- -->\n\n- [x] done\n- [ ] not done";
    assert_eq!(richer(html).as_deref(), Some(text));
}

#[test]
fn word() {
    let html = r#"<html xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:w="urn:schemas-microsoft-com:office:word"><head><!--[if gte mso 9]><xml><w:WordDocument></w:WordDocument></xml><![endif]--><style><!-- p.MsoNormal {margin:0cm;} --></style></head><body lang=RU><!--StartFragment-->
<p class=MsoTitle>Отчёт<o:p></o:p></p>
<h2>Раздел<o:p></o:p></h2>
<p class=MsoNormal><b style='mso-bidi-font-weight:normal'>Важно</b>:
просто <i>текст</i>.<o:p></o:p></p>
<p class=MsoListParagraphCxSpFirst style='text-indent:-18.0pt;mso-list:l0 level1 lfo1'><![if !supportLists]><span style='font-family:Symbol'><span style='mso-list:Ignore'>·<span style='font:7.0pt "Times New Roman"'>&nbsp;&nbsp;&nbsp;&nbsp; </span></span></span><![endif]>раз<o:p></o:p></p>
<p class=MsoListParagraphCxSpMiddle style='mso-list:l0 level2 lfo1'><![if !supportLists]><span><span style='mso-list:Ignore'>1.<span>&nbsp;&nbsp; </span></span></span><![endif]>внутри<o:p></o:p></p>
<p class=MsoListParagraphCxSpMiddle style='mso-list:l0 level2 lfo1'><![if !supportLists]><span><span style='mso-list:Ignore'>2.<span>&nbsp;&nbsp; </span></span></span><![endif]>ещё<o:p></o:p></p>
<p class=MsoListParagraphCxSpLast style='mso-list:l0 level1 lfo1'><![if !supportLists]><span><span style='mso-list:Ignore'>·<span>&nbsp;&nbsp; </span></span></span><![endif]>два<o:p></o:p></p>
<p class=MsoNormal><o:p>&nbsp;</o:p></p>
<!--EndFragment--></body></html>"#;
    let text = "# Отчёт\n\n## Раздел\n\n**Важно**: просто *текст*.\n\n- раз\n  1. внутри\n  2. ещё\n- два";
    assert_eq!(richer(html).as_deref(), Some(text));
}

#[test]
fn excel() {
    let html = r#"<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><meta name=ProgId content=Excel.Sheet><style><!--table {mso-displayed-decimal-separator:"\,";} .xl65 {mso-number-format:Standard;}--></style></head><body link="blue"><table border=0 cellpadding=0 style='border-collapse:collapse;width:144pt'><!--StartFragment--><col width=64 span=3 style='width:48pt'><tr height=20 style='height:15.0pt'><td height=20 width=64>Имя</td><td width=64>Цена</td><td></td></tr><tr height=20><td height=20>Чай</td><td class=xl65 align=right>1&nbsp;200,50</td><td></td></tr><tr><td></td><td></td><td></td></tr><!--EndFragment--></table></body></html>"#;
    assert_eq!(richer(html).as_deref(), Some("| Имя | Цена |\n| --- | --- |\n| Чай | 1\u{A0}200,50 |"));
}

#[test]
fn code_out_of_an_editor_stays_plain() {
    let code = r#"<html><body><!--StartFragment--><div style="color: #d4d4d4;background-color: #1e1e1e;font-family: Consolas, 'Courier New', monospace;font-weight: normal;font-size: 14px;line-height: 19px;white-space: pre;"><div><span style="color: #569cd6;">let</span><span style="color: #d4d4d4;"> a;</span></div></div><!--EndFragment--></body></html>"#;
    assert_eq!(richer(code), None);
    let jetbrains = r#"<html><head><meta charset="UTF-8"></head><body><pre style="background-color:#1e1f22;color:#bcbec4;font-family:'JetBrains Mono',monospace;font-size:9.8pt;"><span style="color:#cf8e6d;">fun </span>a</pre></body></html>"#;
    assert_eq!(richer(jetbrains), None);
    // A raw file shown by the browser: Markdown already.
    assert_eq!(richer("<pre style=\"word-wrap: break-word; white-space: pre-wrap;\"># a\n*b*</pre>"), None);
    // Code out of a page is a block of code.
    let page = "<pre class=\"x\" style=\"font-family: monospace; white-space: pre\"><code class=\"language-c\">int a;</code></pre>";
    assert_eq!(richer(page).as_deref(), Some("```c\nint a;\n```"));
}

#[test]
fn plain_words_are_left_to_the_plain_text() {
    assert_eq!(richer("<meta charset='utf-8'><span style=\"color: red\">a * b *c*</span>"), None);
    assert_eq!(richer("<p># Not a heading yet</p><p>b</p>"), None);
    assert_eq!(richer(""), None);
    assert_eq!(richer("<p>a <b>b</b></p>").as_deref(), Some("a **b**"));
}

#[test]
fn formulas_come_back_as_their_source() {
    let katex = r#"a <span class="katex"><span class="katex-mathml"><math><semantics><mrow><mi>x</mi></mrow><annotation encoding="application/x-tex">x^2</annotation></semantics></math></span><span class="katex-html" aria-hidden="true">x2</span></span> b"#;
    assert_eq!(markdown(katex), "a $x^2$ b");
    let shown = format!("<span class=\"katex-display\">{}</span>", katex.replace("a <", "<").replace("> b", ">"));
    assert_eq!(markdown(&shown), "$$x^2$$");
    let wikipedia = r#"<span class="mwe-math-element"><span style="display: none;"><math alttext="{\displaystyle E=mc^{2}}"><mi>E</mi></math></span><img src="u.svg" class="mwe-math-fallback-image-inline" alt="{\displaystyle E=mc^{2}}"></span>"#;
    assert_eq!(markdown(wikipedia), "$E=mc^{2}$");
}

#[test]
fn our_own_html_comes_back() {
    use crate::html::{Body, piece};
    let text = "# A *b*\n\nText **bold** and `code`, [link](https://e.org).\n\n- [x] a\n- [ ] b\n  - c\n\n1. x\n2. y\n\n> quote\n\n| a | b |\n| --- | ---: |\n| 1 | 2 |\n\n```rust\nlet a = 1;\n```\n\n---\n\nEnd.";
    let source = Body { purpose: crate::html::Purpose::Source, ..Body::default() };
    assert_eq!(markdown(&piece(text, &source)), text);
}

#[test]
fn a_page_of_nonsense_does_no_harm() {
    let deep = "<div>".repeat(5000) + "x" + &"</div>".repeat(5000);
    assert!(markdown(&deep).contains('x'));
    let deep = "<ul><li>".repeat(2000) + "x";
    assert!(markdown(&deep).contains('x'));
    for html in [
        "<",
        "<table><tr>",
        "<table></table>",
        "<li>a",
        "</p>",
        "<ol><p>a</p></ol>",
        "\0<b>",
        "<a href>x</a>",
        "<table><tr><td rowspan=99999 colspan=0>a</td><td>b",
    ] {
        markdown(html);
    }
}
