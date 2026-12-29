//! Small parts the views share.

use std::{
    borrow::Cow,
    sync::{Arc, OnceLock},
};

use gpui_kit::{
    AssetSource, Div, Image, ImageFormat, Img, IntoElement, ParentElement as _, Result, SharedString, Styled as _,
    assets::{Assets as Common, IconName, icon_assets},
    component::tooltip::Tooltip,
    div, img, svg,
};

use crate::theme::u;

icon_assets!(
    Own,
    [
        AArrowDown,
        AArrowUp,
        ALargeSmall,
        AppWindow,
        ArrowDown,
        ArrowDownNarrowWide,
        ArrowDownToLine,
        ArrowDownWideNarrow,
        ArrowLeft,
        ArrowLeftRight,
        ArrowRight,
        ArrowUp,
        ArrowUpToLine,
        Baseline,
        BetweenHorizontalEnd,
        BetweenHorizontalStart,
        BetweenVerticalEnd,
        BetweenVerticalStart,
        Binary,
        Bold,
        BookMarked,
        BookOpen,
        BookOpenText,
        Braces,
        Bug,
        CaseSensitive,
        ChartBar,
        ChartLine,
        Check,
        ChevronDown,
        ChevronUp,
        ChevronsDownUp,
        ChevronsLeftRight,
        ChevronsRightLeft,
        ChevronsUpDown,
        CircleQuestionMark,
        Clipboard,
        ClipboardPaste,
        ClipboardType,
        Clock,
        Code,
        CodeXml,
        Columns3,
        Command,
        Copy,
        CopyPlus,
        CircleCheck,
        CopyX,
        CornerDownLeft,
        CornerDownRight,
        Download,
        Ellipsis,
        EllipsisVertical,
        Eraser,
        ExternalLink,
        Eye,
        File,
        FileBraces,
        FileCode,
        FileCog,
        FileImage,
        FileInput,
        FileOutput,
        FilePlus,
        FileSearch,
        FileSliders,
        FileText,
        FileType,
        Files,
        Focus,
        FoldVertical,
        Folder,
        FolderInput,
        FolderOpen,
        FolderPlus,
        FolderTree,
        FolderX,
        GitCommitHorizontal,
        GitGraph,
        Grid3x3,
        GripVertical,
        Hash,
        Heading,
        Heading1,
        Heading2,
        Heading3,
        Heading4,
        Heading5,
        Heading6,
        Highlighter,
        Image,
        ImageOff,
        ImagePlus,
        ImageUp,
        ImageUpscale,
        Info,
        Italic,
        Keyboard,
        Languages,
        Lightbulb,
        Link,
        List,
        ListChecks,
        ListFilter,
        ListOrdered,
        ListTodo,
        ListTree,
        ListX,
        LogOut,
        Maximize,
        Menu,
        MessageSquareWarning,
        Minimize,
        Minus,
        Monitor,
        Moon,
        OctagonAlert,
        PaintBucket,
        Paintbrush,
        Palette,
        PanelBottom,
        PanelLeft,
        PanelRight,
        PanelRightClose,
        PanelTop,
        PenLine,
        Pencil,
        PencilLine,
        Pilcrow,
        Pin,
        Printer,
        Quote,
        Radical,
        Redo2,
        RefreshCw,
        Regex,
        RemoveFormatting,
        Replace,
        Rocket,
        RotateCcw,
        RotateCcwClock,
        Rows3,
        Save,
        SaveAll,
        SavePen,
        Scan,
        ScanText,
        Scissors,
        Search,
        Settings,
        Settings2,
        Sheet,
        Sigma,
        SlidersHorizontal,
        Sparkles,
        SpellCheck,
        SquareCheckBig,
        SquareDashed,
        SquareRadical,
        SquareX,
        Strikethrough,
        Subscript,
        Sun,
        SunMoon,
        Superscript,
        Table,
        TableOfContents,
        TableProperties,
        TextAlignCenter,
        TextAlignEnd,
        TextAlignStart,
        TextCursor,
        TextCursorInput,
        TextSearch,
        TextWrap,
        TimerReset,
        Trash,
        TrashOff,
        TriangleAlert,
        Type,
        Underline,
        Undo,
        Undo2,
        UnfoldVertical,
        Unlink,
        WholeWord,
        Workflow,
        X,
        ZoomIn,
        ZoomOut,
    ]
);

/// The kit's icons and the ones only BoltText needs.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Own.load(path)? {
            Some(found) => Ok(Some(found)),
            None => Common.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut all = Own.list(path)?;
        all.extend(Common.list(path)?);
        Ok(all)
    }
}

const DRAWN: [&str; 2] =
    [include_str!("../../../docs/media/logo-light.svg"), include_str!("../../../docs/media/logo-dark.svg")];

/// The name of the program with its second half selected, `high` points from the top of the ball to the other one.
pub fn name(high: f32, dark: bool) -> Img {
    static PICTURES: [OnceLock<Arc<Image>>; 2] = [const { OnceLock::new() }; 2];
    let svg = DRAWN[dark as usize];
    let picture = || Arc::new(Image::from_bytes(ImageFormat::Svg, svg.as_bytes().to_vec()));
    img(PICTURES[dark as usize].get_or_init(picture).clone()).h(u(high)).w(u(high * wide_to_high(svg)))
}

/// The same name while a hand selects its second half: `part` of the strip is there, and the second handle stands at its end.
fn name_selected(high: f32, dark: bool, part: f32) -> Div {
    static PICTURES: [OnceLock<Arc<Image>>; 2] = [const { OnceLock::new() }; 2];
    let svg = DRAWN[dark as usize];
    // The strip and the handles are plain enough to be boxes here; the letters are drawn over the one and under the other.
    let pieces: Vec<&str> = svg.match_indices("<path").map(|(at, _)| &svg[at..]).collect();
    let fill = |n: usize| {
        let hex = pieces.get(n).and_then(|piece| piece.split_once("fill=\"#")).map_or("000000", |(_, rest)| &rest[..6]);
        gpui_kit::rgb(u32::from_str_radix(hex, 16).unwrap_or_default())
    };
    let letters = || {
        let own = |n: usize| pieces.get(n).and_then(|piece| piece.split_once("/>")).map_or("", |(path, _)| path);
        let head = svg.split_once("<path").map_or("", |(head, _)| head);
        let words = format!("{head}{}/>{}/></svg>", own(0), own(2));
        Arc::new(Image::from_bytes(ImageFormat::Svg, words.into_bytes()))
    };
    // As they stand in the drawing: from where to where the strip goes, and the size of a handle.
    const VIEW: (f32, f32, f32) = (5.0, -98.78, 134.57);
    const STRIP: [f32; 4] = [190.84, 418.89, -83.5, 20.5];
    const BALL: f32 = 8.2;
    let share = high / VIEW.2;
    let at = |x: f32, y: f32, w: f32, h: f32| {
        let place = div().absolute().left(u((x - VIEW.0) * share)).top(u((y - VIEW.1) * share));
        place.w(u(w * share)).h(u(h * share))
    };
    let [left, right, top, bottom] = STRIP;
    let end = left + (right - left) * part;
    let ball = |x: f32, y: f32| at(x - BALL, y - BALL, BALL * 2.0, BALL * 2.0).rounded_full().bg(fill(3));
    let bar = |x: f32| at(x - 2.7, top, 5.4, bottom - top).bg(fill(3));
    div()
        .relative()
        .h(u(high))
        .w(u(high * wide_to_high(svg)))
        .child(at(left, top, end - left, bottom - top).bg(fill(1)))
        .child(img(PICTURES[dark as usize].get_or_init(letters).clone()).absolute().inset_0().size_full())
        .child(bar(left).opacity((part * 8.0).min(1.0)))
        .child(ball(left, top - 5.08).opacity((part * 8.0).min(1.0)))
        .child(bar(end).opacity((part * 8.0).min(1.0)))
        .child(ball(end, bottom + 5.08).opacity((part * 8.0).min(1.0)))
}

/// The name of the program, whose second half is selected as one looks. It is done once for every place that is new.
pub fn name_coming(id: &'static str, high: f32, dark: bool) -> impl IntoElement {
    crate::motion::once(id, 620, move |part| match part < 1.0 {
        // The hand comes to the word first.
        true => name_selected(high, dark, ((part - 0.22) / 0.78).max(0.0)).into_any_element(),
        false => name(high, dark).into_any_element(),
    })
}

/// How wide a drawing is for its height.
fn wide_to_high(svg: &str) -> f32 {
    let view = svg.split_once("viewBox=\"").and_then(|(_, rest)| rest.split_once('"')).map_or("", |(view, _)| view);
    match view.split(' ').filter_map(|part| part.parse::<f32>().ok()).collect::<Vec<_>>()[..] {
        [_, _, width, height] if height > 0.0 => width / height,
        _ => 1.0,
    }
}

pub fn icon(name: IconName, size: f32) -> gpui_kit::Svg {
    svg().path(name.path()).size(u(size)).flex_none()
}

/// The arrow beside something that opens: it turns from one side to the other.
pub fn arrow(
    id: impl Into<gpui_kit::ElementId>,
    open: bool,
    size: f32,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) -> gpui_kit::Svg {
    let part = crate::motion::share((id.into(), "turn"), open, window, cx);
    let turn = gpui_kit::Transformation::rotate(gpui_kit::percentage(part * 0.25));
    icon(IconName::ChevronRight, size).with_transformation(turn)
}

/// A hint that may be long, as a path is: it is broken into lines rather than cut off at the edge of the window.
pub fn long_hint(
    text: impl Into<SharedString>,
) -> impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) -> gpui_kit::AnyView + 'static {
    let text: SharedString = text.into();
    move |window, cx| {
        let home = home_folder().map(|home| home.display().to_string());
        let text = SharedString::from(paths_to_read(&text, home.as_deref()));
        Tooltip::element(move |_, _| div().max_w(u(460.0)).child(text.clone())).build(window, cx)
    }
}

/// Lines with paths: the home folder is "~", and a path may be broken where a folder ends, not in the middle of a name.
fn paths_to_read(text: &str, home: Option<&str>) -> String {
    let is_end = |rest: &str| rest.is_empty() || rest.starts_with(['/', '\\']);
    let short = |line: &str| match home.and_then(|home| line.strip_prefix(home)).filter(|rest| is_end(rest)) {
        Some(rest) => format!("~{rest}"),
        None => line.to_string(),
    };
    let text = text.split('\n').map(short).collect::<Vec<_>>().join("\n");
    // Nobody sees this letter, but a line may end after it.
    text.replace('\\', "\\\u{200B}").replace('/', "/\u{200B}")
}

/// The name of a language as the person reads it.
pub fn name_of_language(language: bolttext_core::syntax::Language) -> &'static str {
    if language.is_plain() { crate::i18n::t("Plain text", "Обычный текст") } else { language.name() }
}

/// The last part of a path, as a label.
pub fn name_of(path: &std::path::Path) -> SharedString {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned()).into()
}

pub fn home_folder() -> Option<std::path::PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(std::path::PathBuf::from)
}

/// The folder of a file, shortened: the home folder is "~".
pub fn place_of(path: &std::path::Path) -> SharedString {
    let folder = path.parent().unwrap_or(path);
    match home_folder().as_ref().and_then(|home| folder.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()).into(),
        None => folder.display().to_string().into(),
    }
}

/// Text with some of its letters in another colour.
pub fn marked(text: SharedString, places: &[usize], colour: gpui_kit::Hsla) -> impl IntoElement + use<> {
    let style = gpui_kit::HighlightStyle {
        color: Some(colour),
        font_weight: Some(gpui_kit::FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for at in places {
        let end = at + text[*at..].chars().next().map_or(1, char::len_utf8);
        match ranges.last_mut() {
            Some(last) if last.end == *at => last.end = end,
            _ => ranges.push(*at..end),
        }
    }
    gpui_kit::StyledText::new(text).with_highlights(ranges.into_iter().map(|r| (r, style)).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paths_are_broken_between_folders() {
        let read = |text: &str| paths_to_read(text, Some("C:\\Users\\me")).replace('\u{200B}', "|");
        assert_eq!(read("C:\\Users\\me\\notes\\a.md"), "~\\|notes\\|a.md");
        assert_eq!(read("C:\\Users\\me"), "~");
        assert_eq!(read("C:\\Users\\meg\\a.md"), "C:\\|Users\\|meg\\|a.md");
        assert_eq!(read("D:\\x\nC:\\Users\\me\\y"), "D:\\|x\n~\\|y");
        assert_eq!(paths_to_read("/home/me/a", Some("/home/me")), "~/\u{200B}a");
    }
}
