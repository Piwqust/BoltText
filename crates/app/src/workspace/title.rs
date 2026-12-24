//! The bar at the top: tabs, and the buttons of the window. Empty parts of it move the window.

use gpui_kit::{
    MouseButton, ScrollHandle, WindowControlArea,
    assets::IconName,
    component::{Icon, Sizable as _, tooltip::Tooltip},
};

use super::*;
use crate::ui::{file_icon, icon, tool};

const HEIGHT: f32 = 42.0;

/// A tab on its way to another place.
#[derive(Clone)]
struct Dragged(usize, SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = look(cx);
        div()
            .px(u(12.0))
            .h(u(30.0))
            .flex()
            .items_center()
            .rounded(u(8.0))
            .bg(look.raised)
            .border_1()
            .border_color(look.line)
            .text_size(u(13.0))
            .text_color(look.ink)
            .child(self.1.clone())
    }
}

impl Workspace {
    pub(super) fn title_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let drag = |id: &'static str| div().id(id).h_full().window_control_area(WindowControlArea::Drag);
        let scroll = window.use_keyed_state("tabs-scroll", cx, |_, _| ScrollHandle::new()).read(cx).clone();
        let tabs: Vec<AnyElement> = (0..self.tabs.len()).map(|at| self.tab(at, cx).into_any_element()).collect();
        let panel = if cx.global::<Settings>().sidebar { IconName::PanelLeftClose } else { IconName::PanelLeft };
        div()
            .h(u(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .child(
                div().px(u(8.0)).child(
                    tool("panel", panel, t("Side panel", "Боковая панель"), &ToggleSidebar)
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                ),
            )
            .child(
                div()
                    .id("tabs")
                    .flex()
                    .items_center()
                    .gap(u(3.0))
                    .min_w_0()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .children(tabs),
            )
            .child(
                div().pl(u(4.0)).flex_none().child(
                    tool("new", IconName::Plus, t("New document", "Новый документ"), &New)
                        .on_click(cx.listener(|this, _, window, cx| this.new_page(window, cx))),
                ),
            )
            .child(drag("drag").flex_1().min_w(u(48.0)))
            .child(self.tools(cx))
            .child(window_buttons(window, cx))
    }

    fn tab(&self, at: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = look(cx).clone();
        let tab = &self.tabs[at];
        let (id, active, changed, title) = (tab.id, at == self.active, tab.is_changed(cx), tab.title(cx));
        let path = tab.path(cx);
        let kind = match (&path, &tab.page) {
            (Some(path), _) => FileKind::of(path),
            _ => FileKind::Markdown,
        };
        let hint: SharedString = path.map_or_else(|| title.clone(), |p| p.display().to_string().into());
        let group: SharedString = format!("tab-{id}").into();
        div()
            .id(("tab", id))
            .group(group.clone())
            .flex_none()
            .h(u(30.0))
            .max_w(u(220.0))
            .pl(u(10.0))
            .pr(u(5.0))
            .flex()
            .items_center()
            .gap(u(7.0))
            .rounded(u(8.0))
            .text_size(u(13.0))
            .when(active, |tab| tab.bg(look.paper).text_color(look.ink).border_1().border_color(look.line))
            .when(!active, |tab| {
                tab.text_color(look.soft)
                    .border_1()
                    .border_color(gpui_kit::transparent_black())
                    .hover(|tab| tab.bg(look.hover))
            })
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| this.show(at, window, cx)))
            // The menu is about the tab in front.
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, window, cx| this.show(at, window, cx)))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |this, _, window, cx| this.close(at, window, cx)))
            .on_drag(Dragged(id, title.clone()), |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<Dragged>({
                let ground = look.pressed;
                move |style, _, _, _| style.bg(ground)
            })
            .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                if let Some(from) = this.tabs.iter().position(|t| t.id == dragged.0) {
                    let tab = this.tabs.remove(from);
                    this.tabs.insert(at.min(this.tabs.len()), tab);
                    this.show(at, window, cx);
                }
            }))
            .tooltip(move |window, cx| Tooltip::new(hint.clone()).build(window, cx))
            .child(icon(file_icon(kind), 14.0).text_color(if active { look.accent } else { look.faint }))
            .child(div().min_w_0().truncate().child(title))
            .child(
                div()
                    .id(("close", id))
                    .size(u(20.0))
                    .flex_none()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(u(5.0))
                    .hover(|close| close.bg(look.pressed))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| this.close(at, window, cx)))
                    // A dot says that something is not saved; under the pointer it turns into the cross.
                    .when(changed, |close| {
                        close.child(
                            div()
                                .absolute()
                                .size(u(7.0))
                                .rounded_full()
                                .bg(look.accent)
                                .group_hover(group.clone(), |dot| dot.opacity(0.0)),
                        )
                    })
                    .child(
                        div()
                            .when(changed || !active, |cross| {
                                cross.opacity(0.0).group_hover(group, |cross| cross.opacity(1.0))
                            })
                            .child(icon(IconName::X, 13.0).text_color(look.soft)),
                    ),
            )
            .context_menu(menu::tab_menu)
    }

    fn tools(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(u(2.0))
            .pr(u(6.0))
            .child(
                tool("find", IconName::Search, t("Find", "Найти"), &Find)
                    .on_click(cx.listener(|this, _, window, cx| this.open_find(false, window, cx))),
            )
            .child(
                tool("theme", IconName::Palette, t("Theme", "Тема"), &PickTheme)
                    .on_click(cx.listener(|this, _, window, cx| this.open_palette(Mode::Themes, window, cx))),
            )
            .child(
                tool("commands", IconName::Command, t("All commands", "Все команды"), &ShowCommands)
                    .on_click(cx.listener(|this, _, window, cx| this.open_palette(Mode::Commands, window, cx))),
            )
    }
}

/// Windows asks where these are and does the rest itself, the layouts on hover included.
fn window_buttons(window: &Window, cx: &App) -> impl IntoElement + use<> {
    let look = look(cx).clone();
    let middle = if window.is_maximized() { IconName::WindowRestore } else { IconName::WindowMaximize };
    let button = |id: &'static str, name: IconName, area: WindowControlArea| {
        let (ground, ink) = if area == WindowControlArea::Close {
            (gpui_kit::rgb(0xC42B1C).into(), gpui_kit::white())
        } else {
            (look.hover, look.ink)
        };
        div()
            .id(id)
            .w(px(46.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(look.soft)
            .hover(|button| button.bg(ground).text_color(ink))
            .window_control_area(area)
            .child(Icon::empty().path(name.path()).small())
    };
    div().flex().h_full().flex_none().when(cfg!(windows), |all| {
        all.child(button("minimize", IconName::WindowMinimize, WindowControlArea::Min))
            .child(button("maximize", middle, WindowControlArea::Max))
            .child(button("close-window", IconName::WindowClose, WindowControlArea::Close))
    })
}
