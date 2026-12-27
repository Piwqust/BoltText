//! Small parts the views share.

use std::{
    borrow::Cow,
    sync::{Arc, OnceLock},
};

use gpui_kit::{
    AssetSource, Image, ImageFormat, Img, IntoElement, ParentElement as _, Result, SharedString, Styled as _,
    assets::{Assets as Common, IconName, icon_assets},
    component::tooltip::Tooltip,
    div, img, svg,
};

use crate::theme::u;

icon_assets!(
    Own,
    [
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
        Clock,
        Code,
        CodeXml,
        Columns3,
        Command,
        Copy,
        CopyPlus,
        CornerDownLeft,
        Download,
        Ellipsis,
        EllipsisVertical,
        Eraser,
        ExternalLink,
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
        Folder,
        FolderInput,
        FolderOpen,
        FolderPlus,
        FolderTree,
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
        RotateCcwClock,
        Rows3,
        Save,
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
        Trash,
        TrashOff,
        TriangleAlert,
        Type,
        Underline,
        Undo,
        Undo2,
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

/// The name of the program with its second half selected, `high` points from the top of the ball to the other one.
pub fn name(high: f32, dark: bool) -> Img {
    static PICTURES: [OnceLock<Arc<Image>>; 2] = [const { OnceLock::new() }; 2];
    const DRAWN: [&str; 2] =
        [include_str!("../../../docs/media/logo-light.svg"), include_str!("../../../docs/media/logo-dark.svg")];
    let svg = DRAWN[dark as usize];
    let picture = || Arc::new(Image::from_bytes(ImageFormat::Svg, svg.as_bytes().to_vec()));
    img(PICTURES[dark as usize].get_or_init(picture).clone()).h(u(high)).w(u(high * wide_to_high(svg)))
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
