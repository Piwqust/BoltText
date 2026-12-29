//! The frame around our windows. The line at the top is ours on every system, and what stands in it differs:
//!
//! - Windows asks where the three buttons are and which part moves the window, and does the rest itself;
//! - a Mac draws its own three buttons over the left end of the line, which stays free for them;
//! - on Linux the desktop decides. Most let the window draw its frame: then our line has the buttons that the settings of the
//!   desktop name, on their side, and the kit draws a shadow around the window that belongs to it. Others (sway, Hyprland)
//!   keep the frame, and there are no buttons of ours.

use gpui_kit::{
    App, Decorations, Div, Edges, InteractiveElement as _, IntoElement, Pixels, Point, Size, Stateful, Styled as _,
    Window, div, point, px, size,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
}

/// What the cross does, where it is we who have to do it.
pub type Close = fn(&mut Window, &mut App);

/// Who draws the frame, as we ask for it.
pub fn decorations() -> Option<gpui_kit::WindowDecorations> {
    cfg!(target_os = "linux").then_some(gpui_kit::WindowDecorations::Client)
}

/// The room at the left end of the title line that a Mac's buttons take. A window that fills the screen has none.
#[cfg(target_os = "macos")]
pub fn lead(height: f32, window: &Window) -> f32 {
    crate::platform::place_lights(window, height);
    if window.is_fullscreen() { 8.0 } else { 78.0 }
}

#[cfg(not(target_os = "macos"))]
pub fn lead(_: f32, _: &Window) -> f32 {
    0.0
}

/// One button at the end of the line.
#[cfg(not(target_os = "macos"))]
fn button(id: &'static str, name: gpui_kit::assets::IconName, closes: bool, cx: &App) -> Stateful<Div> {
    use crate::motion::{Touch, sign};
    use gpui_kit::ParentElement as _;
    let look = crate::theme::look(cx).clone();
    let red: gpui_kit::Hsla = gpui_kit::rgb(0xC42B1C).into();
    let [ground, pressed, ink] = match closes {
        true => [red, red.opacity(0.86), gpui_kit::white()],
        false => [look.hover, look.pressed, look.ink],
    };
    div()
        .id(id)
        .occlude()
        .w(px(46.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(Touch::new([ground, pressed], 0.0))
        .child(sign(name, 14.0, look.soft, ink))
}

/// The buttons of the window at one end of the line. `all`: not only the cross.
#[cfg(windows)]
pub fn buttons(side: Side, all: bool, _: Close, window: &Window, cx: &App) -> Div {
    use gpui_kit::{ParentElement as _, WindowControlArea, assets::IconName, prelude::FluentBuilder as _};
    let middle = if window.is_maximized() { IconName::WindowRestore } else { IconName::WindowMaximize };
    let row = div().flex().h_full().flex_none();
    if side == Side::Left || window.is_fullscreen() {
        return row;
    }
    let button = |id: &'static str, name: IconName, area: WindowControlArea| {
        button(id, name, area == WindowControlArea::Close, cx).window_control_area(area)
    };
    row.when(all, |row| {
        row.child(button("minimize", IconName::WindowMinimize, WindowControlArea::Min)).child(button(
            "maximize",
            middle,
            WindowControlArea::Max,
        ))
    })
    .child(button("close-window", IconName::WindowClose, WindowControlArea::Close))
}

/// A Mac has its own.
#[cfg(target_os = "macos")]
pub fn buttons(_: Side, _: bool, _: Close, _: &Window, _: &App) -> Div {
    div()
}

#[cfg(target_os = "linux")]
pub fn buttons(side: Side, all: bool, close: Close, window: &Window, cx: &App) -> Div {
    use gpui_kit::{
        MouseButton, ParentElement as _, StatefulInteractiveElement as _, WindowButton, WindowButtonLayout,
        assets::IconName,
    };
    let layout = cx.button_layout().unwrap_or_else(WindowButtonLayout::linux_default);
    let there = if window.is_fullscreen() {
        Vec::new()
    } else {
        let wanted = if side == Side::Left { layout.left } else { layout.right };
        shown(wanted, all, window.window_decorations(), window.window_controls())
    };
    let middle = if window.is_maximized() { IconName::WindowRestore } else { IconName::WindowMaximize };
    div().flex().h_full().flex_none().children(there.into_iter().map(|which| {
        let (id, name) = match which {
            WindowButton::Minimize => ("minimize", IconName::WindowMinimize),
            WindowButton::Maximize => ("maximize", middle),
            WindowButton::Close => ("close-window", IconName::WindowClose),
        };
        button(id, name, which == WindowButton::Close, cx)
            // The line under it does not take this for the beginning of a move.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                match which {
                    WindowButton::Minimize => window.minimize_window(),
                    WindowButton::Maximize => window.zoom_window(),
                    WindowButton::Close => close(window, cx),
                }
            })
    }))
}

/// Of the buttons a desktop wants at one end, those it can do anything about. None at all if it draws the frame.
#[cfg(target_os = "linux")]
fn shown(
    wanted: [Option<gpui_kit::WindowButton>; gpui_kit::MAX_BUTTONS_PER_SIDE],
    all: bool,
    frame: Decorations,
    can: gpui_kit::WindowControls,
) -> Vec<gpui_kit::WindowButton> {
    use gpui_kit::WindowButton;
    if frame == Decorations::Server {
        return Vec::new();
    }
    let useful = |button: &WindowButton| match button {
        WindowButton::Minimize => all && can.minimize,
        WindowButton::Maximize => all && can.maximize,
        WindowButton::Close => true,
    };
    wanted.into_iter().flatten().filter(useful).collect()
}

/// Makes a part of the title line move the window. What stands on it and takes the pointer covers it.
#[cfg(windows)]
pub fn drag(line: Stateful<Div>, _: &mut Window, _: &mut App) -> Stateful<Div> {
    line.window_control_area(gpui_kit::WindowControlArea::Drag)
}

/// A press that travels moves the window, two clicks make it large, and on Linux the right button opens its menu.
#[cfg(not(windows))]
pub fn drag(line: Stateful<Div>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    use gpui_kit::{ClickEvent, MouseButton, MouseMoveEvent, StatefulInteractiveElement as _};
    // The line was pressed, and the pointer has not moved yet.
    let pressed = window.use_keyed_state("title-pressed", cx, |_, _| false);
    let (down, up, out, moved) = (pressed.clone(), pressed.clone(), pressed.clone(), pressed);
    let line = line
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            let free = !window.default_prevented();
            down.update(cx, |pressed, _| *pressed = free);
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| up.update(cx, |pressed, _| *pressed = false))
        .on_mouse_down_out(move |_, _, cx| out.update(cx, |pressed, _| *pressed = false))
        .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
            if moved.update(cx, |pressed, _| std::mem::take(pressed)) && event.pressed_button == Some(MouseButton::Left)
            {
                window.start_window_move();
            }
        })
        .on_click(|event: &ClickEvent, window, _| {
            if event.click_count() == 2 {
                // On a Mac the settings of the system say what this does.
                #[cfg(target_os = "macos")]
                window.titlebar_double_click();
                #[cfg(target_os = "linux")]
                window.zoom_window();
            }
        });
    #[cfg(target_os = "linux")]
    let line = line.on_mouse_down(MouseButton::Right, |event, window, _| {
        if window.window_controls().window_menu {
            window.show_window_menu(event.position);
        }
    });
    line
}

/// What the frame takes of a window around our views: its shadow and a thin line, on the sides that lie free. Nothing where
/// the system draws the frame.
fn insets(frame: Decorations, shadow: Pixels) -> Edges<Pixels> {
    let Decorations::Client { tiling } = frame else { return Edges::default() };
    let side = |tiled: bool| if tiled { px(0.0) } else { shadow + px(1.0) };
    Edges { top: side(tiling.top), right: side(tiling.right), bottom: side(tiling.bottom), left: side(tiling.left) }
}

pub fn around(window: &Window) -> Edges<Pixels> {
    // The kit's shadow, until it has drawn the first one.
    insets(window.window_decorations(), window.client_inset().unwrap_or(px(20.0)))
}

/// The part of the window our views fill. They ask for it instead of `viewport_size`.
pub fn room(window: &Window) -> Size<Pixels> {
    let (all, edges) = (window.viewport_size(), around(window));
    size(all.width - edges.left - edges.right, all.height - edges.top - edges.bottom)
}

/// A place of the window, as the pointer has it, counted from the corner of our views.
pub fn inside(at: Point<Pixels>, window: &Window) -> Point<Pixels> {
    let edges = around(window);
    point(at.x - edges.left, at.y - edges.top)
}

/// A free strip at the left end for the buttons of the system, or nothing.
pub fn strip(width: f32) -> Option<impl IntoElement> {
    (width > 0.0).then(|| div().flex_none().w(px(width)))
}

#[cfg(test)]
mod tests {
    use gpui_kit::Tiling;

    use super::*;

    #[test]
    fn the_frame_takes_room_only_where_the_window_lies_free() {
        let free = Decorations::Client { tiling: Tiling::default() };
        assert_eq!(insets(free, px(20.0)), Edges::all(px(21.0)));
        assert_eq!(insets(Decorations::Server, px(20.0)), Edges::default());
        let half = Decorations::Client { tiling: Tiling { left: true, top: true, bottom: true, right: false } };
        assert_eq!(insets(half, px(20.0)), Edges { right: px(21.0), ..Edges::default() });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_buttons_are_those_of_the_desktop() {
        use gpui_kit::{WindowButton::*, WindowButtonLayout, WindowControls};
        let free = Decorations::Client { tiling: Tiling::default() };
        let can = WindowControls::default();
        let layout = |text: &str| WindowButtonLayout::parse(text).unwrap();
        // GNOME out of the box has one, the old Ubuntu had them at the left.
        assert_eq!(shown(layout("appmenu:close").right, true, free, can), [Close]);
        assert_eq!(shown(layout("close,minimize,maximize:").left, true, free, can), [Close, Minimize, Maximize]);
        assert_eq!(shown(layout("close,minimize,maximize:").left, false, free, can), [Close]);
        assert_eq!(shown(layout(":minimize,maximize,close").right, true, Decorations::Server, can), []);
        let can = WindowControls { minimize: false, maximize: false, ..can };
        assert_eq!(shown(layout(":minimize,maximize,close").right, true, free, can), [Close]);
    }
}
