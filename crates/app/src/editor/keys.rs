//! The commands of the editor and the keys they stand on.

use gpui_kit::{App, KeyBinding, actions};

use crate::commands::{Bindings, here, here_for_good};

actions!(
    editor,
    [
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        RowStart,
        RowEnd,
        PageUp,
        PageDown,
        TextStart,
        TextEnd,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectRowStart,
        SelectRowEnd,
        SelectPageUp,
        SelectPageDown,
        SelectTextStart,
        SelectTextEnd,
        SelectAll,
        SelectLine,
        SelectWord,
        SelectSame,
        SelectEverySame,
        CaretAbove,
        CaretBelow,
        CaretInEveryLine,
        ScrollUp,
        ScrollDown,
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteRowStart,
        DeleteLine,
        NewLine,
        PlainNewLine,
        LineBelow,
        LineAbove,
        Indent,
        Outdent,
        IndentLines,
        OutdentLines,
        MoveLineUp,
        MoveLineDown,
        CopyLineUp,
        CopyLineDown,
        ToggleComment,
        Undo,
        Redo,
        Cut,
        Copy,
        Paste,
        PastePlain,
        FoldSection,
        FoldAll,
        UnfoldAll,
        Strong,
        Emphasis,
        Strike,
        InlineCode,
        InsertLink,
        Heading1,
        Heading2,
        Heading3,
        Heading4,
        Heading5,
        Heading6,
        Paragraph,
        BulletList,
        NumberList,
        TaskList,
        Quote,
        CodeBlock,
        InsertTable,
        TableFromText,
        InsertRule,
        ToggleTask,
        Underline,
        Superscript,
        Subscript,
        Highlight,
        InlineMath,
        InsertImage,
        ClearFormat,
        Promote,
        Demote,
        SectionUp,
        SectionDown,
        MathBlock,
        HtmlBlock,
        FrontMatter,
        LooseList,
        FinishedDown,
        AlertNote,
        AlertTip,
        AlertImportant,
        AlertWarning,
        AlertCaution,
        DuplicateBlock,
        CreateParagraph,
        DeleteBlock,
        ParagraphBefore,
        ParagraphAfter,
        CopyRich,
        CopyHtml,
        CopyTable,
        CopyMarkdown,
        Cancel
    ]
);

/// The keys that move and write. They are the same in every program and stand in no list; those of the commands are
/// in `commands`.
pub fn bind(cx: &mut App) {
    let editor = Some("Editor");
    macro_rules! keys {
        ($($key:literal => $action:ident),* $(,)?) => {
            cx.bind_keys([$(KeyBinding::new(here_for_good($key), $action, editor)),*])
        };
    }
    keys!(
        "left" => Left, "right" => Right, "up" => Up, "down" => Down,
        "ctrl-left" => WordLeft, "ctrl-right" => WordRight,
        "home" => RowStart, "end" => RowEnd, "pageup" => PageUp, "pagedown" => PageDown,
        "ctrl-home" => TextStart, "ctrl-end" => TextEnd,
        "shift-left" => SelectLeft, "shift-right" => SelectRight, "shift-up" => SelectUp, "shift-down" => SelectDown,
        "ctrl-shift-left" => SelectWordLeft, "ctrl-shift-right" => SelectWordRight,
        "shift-home" => SelectRowStart, "shift-end" => SelectRowEnd,
        "shift-pageup" => SelectPageUp, "shift-pagedown" => SelectPageDown,
        "ctrl-shift-home" => SelectTextStart, "ctrl-shift-end" => SelectTextEnd,
        "ctrl-up" => ScrollUp, "ctrl-down" => ScrollDown,
        "backspace" => Backspace, "shift-backspace" => Backspace, "delete" => Delete,
        "ctrl-backspace" => DeleteWordLeft, "ctrl-delete" => DeleteWordRight,
        "enter" => NewLine, "shift-enter" => PlainNewLine, "ctrl-enter" => LineBelow, "ctrl-shift-enter" => LineAbove,
        "tab" => Indent, "shift-tab" => Outdent,
        "escape" => Cancel,
    );
    // What every text on a Mac does besides; the later ones win.
    #[cfg(target_os = "macos")]
    keys!(
        "cmd-left" => RowStart, "cmd-right" => RowEnd, "cmd-up" => TextStart, "cmd-down" => TextEnd,
        "cmd-shift-left" => SelectRowStart, "cmd-shift-right" => SelectRowEnd,
        "cmd-shift-up" => SelectTextStart, "cmd-shift-down" => SelectTextEnd,
        "cmd-backspace" => DeleteRowStart,
    );
    bind_signs(cx);
    super::tools::bind(cx);
}

/// The keys with signs on them, for the keyboard that is on now.
pub fn bind_signs(cx: &mut App) {
    let mut bindings = Bindings::default();
    bindings.put(&here("ctrl-]"), &IndentLines, "Editor", cx);
    bindings.put(&here("ctrl-["), &OutdentLines, "Editor", cx);
    bindings.bind(cx);
}
