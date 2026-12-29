//! What floats over the text while one writes: lists of blocks, emoji and languages, the handle of a block, the bar over a
//! selection, the bars of tables, pictures and links.
//!
//! At most one thing is open at a time; what follows the mouse is apart from that. When nothing is shown no frame does any
//! work for it. Places are asked of the editor after it has laid out its lines, see `float`.

mod bar;
mod block;
mod carry;
mod float;
mod ghost;
mod link;
mod note;
mod pick;
mod picture;
mod size;
mod table;
#[cfg(test)]
mod tests;
mod words;

use std::{
    ops::Range,
    path::PathBuf,
    time::{Duration, Instant},
};

use bolttext_core::buffer::Lines as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, Context, Div, DragMoveEvent, ElementId, Entity,
    ExternalPaths, FocusHandle, InteractiveElement as _, IntoElement, KeyBinding, MouseMoveEvent, ParentElement as _,
    Pixels, Point, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Task, Window, actions,
    assets::IconName, component::tooltip::Tooltip, div, ease_out_quint, point, prelude::FluentBuilder as _, px, size,
};

pub(super) use self::pick::best_first;
use self::{carry::Carry, float::Side, pick::Pick, size::Size};
use super::{
    Editor,
    pictures::{Source, is_picture},
};
use crate::{
    commands,
    motion::{self, Touch, Touched as _, lit, sign},
    theme::{Look, look, u},
    ui::icon,
};

actions!(tools, [Next, Previous, Take, Leave]);

pub(super) fn bind(cx: &mut App) {
    let form = Some("ToolForm > Input");
    cx.bind_keys([
        KeyBinding::new("down", Next, form),
        KeyBinding::new("up", Previous, form),
        KeyBinding::new("enter", Take, form),
        KeyBinding::new("escape", Leave, form),
        KeyBinding::new("escape", Leave, Some("ToolForm")),
    ]);
}

#[derive(Clone)]
enum Open {
    /// A list under what is being typed.
    Pick(Pick),
    /// The menu of a block, by its lines.
    Menu(Range<usize>),
    /// How large a table is to be.
    Size(Size),
    /// The menu of a row or a column.
    Cells(table::Part),
    Note(note::Note),
    Picture(Entity<picture::Form>),
    Words(Entity<words::Form>),
}

#[derive(Default)]
pub(super) struct Tools {
    open: Option<Open>,
    /// The fields of the window that is open: the keys go there.
    fields: Vec<FocusHandle>,
    /// Grows with everything that is opened, so that each comes in anew.
    number: usize,
    /// The lines of the block under the mouse.
    block: Option<Range<usize>>,
    table: Option<table::Hover>,
    link: Option<link::Hover>,
    /// The bar over the selection is shown, and its colours.
    bar: bool,
    colours: bool,
    /// Where the bar was drawn last.
    bar_box: Bounds<Pixels>,
    /// The selection is being made with the keys: the bar waits until it is finished.
    by_keys: bool,
    waiting: Option<Task<()>>,
    /// Where the picture that was clicked begins in the text.
    picture: Option<usize>,
    carry: Option<Carry>,
    /// The height at which pictures from another program hang over the text.
    coming: Option<Pixels>,
    /// Where a list was closed with Esc: it does not come again there.
    refused: Option<usize>,
    /// The text the tools know.
    version: u64,
    ghost: ghost::Ghost,
    /// Where everything was drawn last.
    #[cfg(test)]
    cards: Vec<Bounds<Pixels>>,
}

impl Tools {
    /// Nothing is shown.
    fn is_quiet(&self) -> bool {
        self.open.is_none()
            && self.block.is_none()
            && self.table.is_none()
            && self.link.is_none()
            && !self.bar
            && self.picture.is_none()
            && self.carry.is_none()
            && self.coming.is_none()
    }
}

impl Editor {
    /// Tools belong to Markdown that is being written.
    fn has_tools(&self) -> bool {
        self.is_live() && !self.file.readonly && !self.reading && !self.filling && self.others.is_empty()
    }

    fn open_tool(&mut self, open: Open, cx: &mut Context<Self>) {
        self.tools.fields = match &open {
            Open::Picture(form) => form.read(cx).fields(cx),
            Open::Words(form) => form.read(cx).fields(cx),
            _ => std::mem::take(&mut self.tools.fields),
        };
        self.tools.open = Some(open);
        self.tools.number += 1;
        self.tools.link = None;
        self.tools.table = None;
        self.tools.bar = false;
        cx.notify();
    }

    /// Closes what Esc closes. False: nothing was open.
    pub(super) fn close_tools(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tools.carry.take().is_some() {
            self.drag = None;
        } else if let Some(open) = self.tools.open.take() {
            if let Open::Pick(pick) = open {
                self.tools.refused = Some(pick.from);
            }
        } else if self.tools.picture.take().is_none() && !std::mem::take(&mut self.tools.bar) {
            return false;
        }
        cx.notify();
        true
    }

    /// A window with fields may go because the text has changed, or is shown in another way: the keys come back then too.
    fn take_keys_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = matches!(self.tools.open, Some(Open::Picture(_) | Open::Words(_)));
        if self.tools.fields.is_empty() || form && self.has_tools() {
            return;
        }
        if form {
            self.tools.open = None;
        }
        let fields = std::mem::take(&mut self.tools.fields);
        if fields.iter().any(|field| field.is_focused(window)) {
            window.focus(&self.focus, cx);
        }
    }

    /// Closes a window with fields in it and gives the keys back to the text.
    fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tools.open = None;
        self.tools.fields.clear();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// A key that a tool may want for itself. `name` is that of the action. True: it was taken.
    pub(super) fn tool_key(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if name.starts_with("Select") {
            self.tools.by_keys = name != "SelectAll";
            self.tools.bar = false;
        }
        if name == "Cancel" {
            return false;
        }
        if self.tools.picture.is_some() && self.tools.open.is_none() {
            return self.picture_key(name, cx);
        }
        let taken = match &mut self.tools.open {
            None => return false,
            Some(Open::Pick(_)) => return self.pick_key(name, window, cx),
            Some(Open::Size(size)) => size.key(name),
            Some(_) => None,
        };
        match taken {
            Some(size::Done::Changed) => cx.notify(),
            Some(size::Done::Taken) => self.take_size(cx),
            None => {
                self.tools.open = None;
                cx.notify();
                return false;
            }
        }
        true
    }

    /// A letter that a tool may want for itself.
    pub(super) fn tool_letter(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        if self.tools.is_quiet() {
            return false;
        }
        if let Some(Open::Size(size)) = &mut self.tools.open
            && size.letter(text)
        {
            cx.notify();
            return true;
        }
        if text == "#" && self.take_for_heading(cx) {
            return true;
        }
        if !matches!(self.tools.open, Some(Open::Pick(_))) {
            self.tools.open = None;
        }
        if let Some((range, _)) = self.tools.picture.take().and_then(|at| self.picture_source(at)) {
            // One goes on writing after a picture that was clicked.
            self.selection = bolttext_core::Selection::caret(range.end);
        }
        false
    }

    /// The caret or the text has moved.
    pub(super) fn tools_follow(&mut self, cx: &mut Context<Self>) {
        let version = self.version();
        let changed = std::mem::replace(&mut self.tools.version, version) != version;
        if changed {
            // The mouse lies still while one types: what it stands on is of no interest now.
            self.tools.block = None;
            self.tools.table = None;
            self.tools.link = None;
            // What is in hand stood in the text as it was: its lines may not even be there any more.
            if self.tools.carry.take().is_some() {
                self.drag = None;
            }
        }
        if self.selection.is_empty() {
            (self.tools.bar, self.tools.colours) = (false, false);
        } else if self.tools.by_keys && self.drag.is_none() {
            self.bar_later(cx);
        }
        self.tools.by_keys = false;
        match &self.tools.open {
            Some(Open::Pick(_)) => self.refresh_pick(cx),
            Some(_) if changed => self.tools.open = None,
            Some(Open::Note(_) | Open::Menu(_) | Open::Cells(_)) => self.tools.open = None,
            _ => {}
        }
        if changed {
            self.tools.picture = None;
        }
    }

    /// The text is moving under its tools: they are not to swim about.
    pub(super) fn tools_scrolled(&mut self) {
        if self.tools.is_quiet() {
            return;
        }
        let carry = self.tools.carry.take();
        let (number, version, picture) = (self.tools.number, self.tools.version, self.tools.picture);
        let fields = std::mem::take(&mut self.tools.fields);
        let refused = match &self.tools.open {
            Some(Open::Pick(pick)) => Some(pick.from),
            _ => self.tools.refused,
        };
        // A window with fields stays: what was written in it would be lost.
        let open = self.tools.open.take().filter(|o| matches!(o, Open::Picture(_)));
        // Nothing is seen going while the text moves.
        self.tools = Tools { carry, open, fields, number, version, refused, picture, ..Tools::default() };
    }

    /// The mouse goes over the text with no button down.
    pub(super) fn tools_hover(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button.is_some() || self.drag.is_some() {
            return;
        }
        if !self.has_tools() {
            return self.leave(cx);
        }
        if self.tools.open.is_some() {
            return;
        }
        self.hover_block(event.position, cx);
        self.hover_table(event.position, window, cx);
        self.hover_link(event.position, window, cx);
    }

    /// The mouse is not over the text any more.
    fn leave(&mut self, cx: &mut Context<Self>) {
        let tools = &mut self.tools;
        if tools.block.is_some() || tools.table.is_some() || tools.link.is_some() {
            if !matches!(tools.open, Some(Open::Menu(_))) {
                tools.block = None;
            }
            (tools.table, tools.link) = (None, None);
            cx.notify();
        }
    }

    pub(super) fn tools_left(&mut self, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        // The tools themselves lie over the text: going to one of them is no leaving.
        if !over && !self.frame.bounds.contains(&window.mouse_position()) {
            self.leave(cx);
        }
    }

    /// The button goes down in the text: what is open closes.
    pub(super) fn tools_pressed(&mut self) {
        let tools = &mut self.tools;
        (tools.bar, tools.colours, tools.picture, tools.link) = (false, false, None, None);
        if !matches!(tools.open, Some(Open::Pick(_))) {
            tools.open = None;
        }
    }

    /// A plain press on something that has a tool of its own, or on selected text. True: the caret stays where it is.
    pub(super) fn press_tool(
        &mut self,
        at: usize,
        point: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.has_tools() {
            return false;
        }
        if let Some(picture) = self.picture_at(point).filter(|p| self.picture_source(p.range.start).is_some()) {
            if picture.is_frame {
                self.ask_for_picture(Some(picture.range), window, cx);
                // The keys go to the window that has opened, not to the text that was pressed.
                window.prevent_default();
            } else {
                self.choose_picture(picture.range.start, cx);
            }
            return true;
        }
        if let Some(line) = self.code_name_at(point) {
            self.ask_for_language(line, window, cx);
            window.prevent_default();
            return true;
        }
        if self.take_text(at, point, cx) {
            return true;
        }
        // The caret goes there all the same.
        self.note_at(at, cx);
        false
    }

    /// Whether these files would become a part of the text and not be opened.
    pub fn takes_pictures(&self, files: &[PathBuf]) -> bool {
        self.has_tools() && files.iter().any(|file| is_picture(file))
    }

    /// Files from another program are over the text: a line shows where pictures would go.
    pub(super) fn dragged(&mut self, event: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        let pictures = event.drag(cx).paths().iter().any(|p| is_picture(p));
        let at = event.event.position;
        let coming = (pictures && self.has_tools() && event.bounds.contains(&at)).then_some(at.y);
        if coming != self.tools.coming {
            self.tools.coming = coming;
            cx.notify();
        }
    }

    /// Files from another program were let go. Pictures over a Markdown text become a part of it; false: they are for
    /// others to open.
    pub fn dropped(&mut self, files: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) -> bool {
        let coming = self.tools.coming.take();
        let at = window.mouse_position();
        let pictures: Vec<Source> = files.iter().filter(|p| is_picture(p)).map(|p| Source::File(p.clone())).collect();
        if pictures.is_empty() || !self.has_tools() || !self.frame.bounds.contains(&at) {
            return false;
        }
        let line = self.drop_line(coming.unwrap_or(at.y));
        self.drop_pictures(pictures, line, cx);
        window.focus(&self.focus, cx);
        true
    }

    // ---- places --------------------------------------------------------------------------------

    /// The left edge of the column of text in the window, and how wide it is.
    fn column(&self) -> (Pixels, f32) {
        let room = self.setting.as_ref().map_or(0.0, |s| s.room);
        (self.frame.bounds.left() + px(self.frame.left - self.scroll.x), room)
    }

    /// Where the lines of a block are in the window, as far as they are on the screen.
    fn box_of(&self, lines: &Range<usize>) -> Option<Bounds<Pixels>> {
        let (left, room) = self.column();
        let mut inside = self.frame.lines.iter().filter(|p| lines.contains(&p.number));
        let first = inside.next()?;
        let last = inside.next_back().unwrap_or(first);
        let top = self.frame.bounds.top();
        let (from, to) = (first.y as f32, last.y as f32 + last.layout.height);
        Some(Bounds::new(point(left, top + px(from)), size(px(room), px(to - from))))
    }

    /// The line at this height.
    fn line_at(&self, y: Pixels) -> Option<usize> {
        let y = f32::from(y - self.frame.bounds.top()) as f64;
        let placed = self.frame.lines.iter().find(|p| p.y <= y && y < p.y + p.layout.height as f64)?;
        Some(placed.number)
    }

    // ---- drawing -------------------------------------------------------------------------------

    /// Everything that floats now.
    pub(super) fn tools(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all = Vec::new();
        #[cfg(test)]
        self.tools.cards.clear();
        self.take_keys_back(window, cx);
        self.pick_hint(&mut all, window, cx);
        if self.tools.is_quiet() && !self.has_ghost() {
            return all;
        }
        let look = look(cx).clone();
        self.draw_ghost(&look, &mut all, window, cx);
        if self.tools.is_quiet() || !self.has_tools() {
            return all;
        }
        if !cx.has_active_drag() {
            self.tools.coming = None;
        }
        self.draw_shapes(&look, &mut all, cx);
        if self.tools.carry.is_some() {
            return all;
        }
        self.draw_handle(&look, &mut all, cx);
        self.draw_no_name(&look, &mut all, cx);
        self.draw_table(&look, &mut all, cx);
        self.draw_cards(&look, &mut all, window, cx);
        all
    }

    /// Whatever is a card of its own: one at most.
    fn draw_cards(&mut self, look: &Look, all: &mut Vec<AnyElement>, window: &mut Window, cx: &mut Context<Self>) {
        self.draw_picture(look, all, cx);
        self.draw_link(look, all, cx);
        self.draw_bar(look, all, cx);
        match &self.tools.open {
            Some(Open::Pick(_)) => self.draw_pick(look, all, window, cx),
            Some(Open::Menu(_)) => self.draw_menu(look, all, cx),
            Some(Open::Size(_)) => self.draw_size(look, all, cx),
            Some(Open::Cells(_)) => self.draw_cells(look, all, cx),
            Some(Open::Note(_)) => self.draw_note(look, all, cx),
            Some(Open::Picture(form)) => {
                let form = form.clone();
                self.draw_form(form, all, cx);
            }
            Some(Open::Words(form)) => {
                let form = form.clone();
                self.draw_words(form, all, cx);
            }
            None => {}
        }
    }

    /// A card comes in softly, and goes softly. It comes from what it belongs to: `Side` says where it stands.
    fn fade<E>(&self, number: usize, side: Side, card: E) -> AnyElement
    where
        E: gpui_kit::Styled + gpui_kit::ParentElement + IntoElement + 'static,
    {
        let way = if side == Side::Above { 5.0 } else { -5.0 };
        match self.tools.ghost.part {
            None => motion::appear(("tool", number), way, card).into_any_element(),
            Some(part) => {
                let shield = div().absolute().inset_0().occlude();
                card.opacity(part).top(px(way * 0.6 * (1.0 - part))).child(shield).into_any_element()
            }
        }
    }

    /// How tall a menu may be: the window may be a low one.
    fn tallest(&self) -> Pixels {
        (self.frame.bounds.size.height - px(18.0)).max(px(90.0))
    }
}

// ---- the parts all of them are made of -----------------------------------------------------------

/// The ground of everything that floats.
fn card(look: &Look) -> Div {
    div()
        .occlude()
        .bg(look.raised)
        .border_1()
        .border_color(look.line)
        .rounded(u(10.0))
        .shadow(look.shadow())
        .text_size(u(13.0))
        .text_color(look.ink)
}

/// What a button or a line answers the pointer with. What throws away answers in red.
fn answer(away: bool, look: &Look) -> Touch {
    let inks = if away { [look.red.opacity(0.11), look.red.opacity(0.2)] } else { [look.hover, look.pressed] };
    Touch::new(inks, 6.0)
}

fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui_kit::AnyView + 'static {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// Whatever has the bin for its picture turns red under the pointer.
fn throws_away(name: &IconName) -> bool {
    matches!(name, IconName::Trash)
}

/// A small button with a picture. `on`: what it does is in force already.
fn button(id: impl Into<ElementId>, name: IconName, on: bool, look: &Look) -> Stateful<Div> {
    div()
        .id(id)
        .size(u(28.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(u(6.0))
        .when(on, |b| b.bg(look.accent.opacity(0.13)))
        .child(answer(throws_away(&name), look))
        .map(|b| {
            let [rests, under] = match on {
                true => [look.accent; 2],
                false => [look.ink.opacity(0.78), if throws_away(&name) { look.red } else { look.ink }],
            };
            b.child(sign(name, 15.0, rests, under))
        })
}

/// The same for a command: its name and its key are in the tooltip.
fn command_button(id: &'static str, on: bool, look: &Look, cx: &App) -> Stateful<Div> {
    let command = commands::by_id(id).expect("a command that exists");
    let key = commands::shown_key(command, cx);
    let text = if key.is_empty() { command.title().to_string() } else { format!("{}  {key}", command.title()) };
    button(id, command.icon, on, look).tooltip(tip(text))
}

/// A line of a menu.
fn row(id: impl Into<ElementId>, name: Option<IconName>, title: &str, key: SharedString, look: &Look) -> Stateful<Div> {
    let away = name.as_ref().is_some_and(throws_away);
    let under = if away { look.red } else { look.ink };
    let sign = name.map(|name| sign(name, 14.0, look.soft, under).into_any_element());
    signed_row(id, sign, away, title, key, look)
}

/// The same with anything for a sign. `away`: it throws something away.
fn signed_row(
    id: impl Into<ElementId>,
    sign: Option<AnyElement>,
    away: bool,
    title: &str,
    key: SharedString,
    look: &Look,
) -> Stateful<Div> {
    let title = lit(title.to_string()).ink(look.ink, if away { look.red } else { look.ink });
    div()
        .id(id)
        .h(u(30.0))
        .px(u(9.0))
        .flex()
        .items_center()
        .gap(u(10.0))
        .rounded(u(6.0))
        .child(answer(away, look))
        .children(sign)
        .child(div().flex_1().min_w_0().truncate().child(title))
        .when(!key.is_empty(), |r| {
            r.child(div().flex_none().pl(u(14.0)).text_size(u(12.0)).text_color(look.soft).child(key))
        })
}

/// A thin line between the lines of a menu.
fn line(look: &Look) -> Div {
    div().h(px(1.0)).my(u(4.0)).mx(u(4.0)).bg(look.line)
}

/// A thin line between buttons.
fn bar_line(look: &Look) -> Div {
    div().w(px(1.0)).h(u(16.0)).mx(u(3.0)).flex_none().bg(look.line)
}

fn is_near(a: Point<Pixels>, b: Point<Pixels>) -> bool {
    (a.x - b.x).abs() < px(4.0) && (a.y - b.y).abs() < px(4.0)
}
