//! What stands on something that can be pressed answers together with its shade (`touch`): words and signs come out of the
//! quiet colour, a sign gives way a little under a press, and what is only there for the pointer comes in with it. All of it
//! reads one shade, so nothing runs ahead of anything else, and nobody has to listen twice.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};

use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, Hsla, InspectorElementId, IntoElement,
    LayoutId, ParentElement as _, Pixels, SharedString, Style, Styled as _, TextStyleRefinement, TransformationMatrix,
    Window, WindowId, assets::IconName, div, point, size,
};

use super::touch::Shade;
use crate::theme::{mix, u};

/// How much smaller a sign is while it is pressed.
const GIVES_WAY: f32 = 0.1;

/// The shades that others than their own box want to know of, by the name of the group they belong to.
#[derive(Default)]
pub(super) struct Lamps(HashMap<(WindowId, SharedString), Weak<RefCell<Shade>>>);

impl Global for Lamps {}

impl Lamps {
    /// This is the shade of the group from now on.
    pub(super) fn light(group: &SharedString, shade: &Rc<RefCell<Shade>>, window: &Window, cx: &mut App) {
        const MANY: usize = 400;
        let key = (window.window_handle().window_id(), group.clone());
        let lamps = &mut cx.default_global::<Self>().0;
        if lamps.len() > MANY {
            lamps.retain(|_, shade| shade.strong_count() > 0);
        }
        lamps.insert(key, Rc::downgrade(shade));
    }
}

/// Which shade is meant: that of the box this stands in, or that of a group around it.
#[derive(Clone, Default)]
enum Of {
    #[default]
    Box,
    Group(SharedString),
}

impl Of {
    /// 0: nobody points at it, 1: the pointer is over it, 2: it is pressed. As long as that changes a new picture is asked for.
    fn strength(&self, window: &mut Window, cx: &mut App) -> f32 {
        let shade = match self {
            Self::Box => window.with_global_id("touch".into(), |id, window| {
                window.with_element_state(id, |shade: Option<Rc<RefCell<Shade>>>, _| {
                    let shade = shade.unwrap_or_default();
                    (shade.clone(), shade)
                })
            }),
            Self::Group(name) => {
                let key = (window.window_handle().window_id(), name.clone());
                let Some(shade) = cx.default_global::<Lamps>().0.get(&key).and_then(Weak::upgrade) else { return 0.0 };
                shade
            }
        };
        let (shade, now) = (shade.borrow(), cx.background_executor().now());
        if shade.is_moving(now) {
            window.request_animation_frame();
        }
        shade.strength(now)
    }
}

/// A sign on something that is touched. To be put into its box after the shade.
pub struct Sign {
    path: SharedString,
    size: f32,
    /// At rest, and under the pointer.
    inks: [Hsla; 2],
}

pub fn sign(name: IconName, size: f32, rests: Hsla, under: Hsla) -> Sign {
    Sign { path: name.path(), size, inks: [rests, under] }
}

impl Element for Sign {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let side = u(self.size);
        let style = Style { size: size(side.into(), side.into()), flex_shrink: 0.0, ..Style::default() };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let strength = Of::Box.strength(window, cx);
        let [rests, under] = self.inks;
        let less = 1.0 - GIVES_WAY * (strength - 1.0).max(0.0);
        // Around its middle.
        let middle = bounds.center().scale(window.scale_factor());
        let pose = TransformationMatrix::unit()
            .translate(middle)
            .scale(size(less, less))
            .translate(point(-middle.x, -middle.y));
        let _ = window.paint_svg(bounds, self.path.clone(), None, pose, mix(under, rests, strength.min(1.0)), cx);
    }
}

/// Anything on something that is touched: words, or what is only there for the pointer.
pub struct Lit {
    child: Option<AnyElement>,
    inks: Option<[Hsla; 2]>,
    shows: Option<[f32; 2]>,
    of: Of,
}

pub fn lit(child: impl IntoElement) -> Lit {
    Lit { child: Some(child.into_any_element()), inks: None, shows: None, of: Of::Box }
}

impl Lit {
    /// The colour of its words at rest and under the pointer.
    pub fn ink(self, rests: Hsla, under: Hsla) -> Self {
        Self { inks: Some([rests, under]), ..self }
    }

    /// How much of it is seen at rest and under the pointer. It stands in a box of its own then.
    pub fn shows(self, rests: f32, under: f32) -> Self {
        Self { shows: Some([rests, under]), ..self }
    }

    pub fn of(self, group: impl Into<SharedString>) -> Self {
        Self { of: Of::Group(group.into()), ..self }
    }
}

impl Element for Lit {
    type RequestLayoutState = (AnyElement, Option<TextStyleRefinement>);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let part = self.of.strength(window, cx).min(1.0);
        let mut child = self.child.take().expect("it is laid out once");
        if let Some([rests, under]) = self.shows {
            child = div().size_full().opacity(rests + (under - rests) * part).child(child).into_any_element();
        }
        let ink = self.inks.map(|[rests, under]| mix(under, rests, part));
        let words = ink.map(|ink| TextStyleRefinement { color: Some(ink), ..TextStyleRefinement::default() });
        let layout = window.with_text_style(words.clone(), |window| child.request_layout(window, cx));
        (layout, (child, words))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (child, words): &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_text_style(words.clone(), |window| child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (child, words): &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_text_style(words.clone(), |window| child.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::{Context, InteractiveElement as _, Modifiers, Render, TestAppContext, px, test::TestWindowExt as _};

    use super::*;
    use crate::motion::Touch;

    struct Buttons;

    impl Render for Buttons {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let ink = gpui_kit::black();
            let shade = || Touch::new([ink.opacity(0.1), ink.opacity(0.2)], 4.0);
            let inner = div().id("inner").size(px(10.0)).child(lit(div()).shows(0.0, 1.0).of("row"));
            div().size_full().child(
                div()
                    .id("row")
                    .h(px(20.0))
                    .child(shade().named("row"))
                    .child(lit("слово").ink(ink.opacity(0.5), ink))
                    .child(sign(IconName::X, 12.0, ink, ink))
                    .child(inner),
            )
        }
    }

    #[gpui_kit::test]
    fn what_stands_on_a_button_goes_with_its_shade(cx: &mut TestAppContext) {
        cx.update(crate::theme::init);
        let (_, cx) = cx.add_window_view(|_, _| Buttons);
        // In the beginning the pointer is in the corner, and so is the row.
        cx.simulate_mouse_move(point(px(5.0), px(300.0)), None, Modifiers::default());
        let mut picture = |later: u64| {
            cx.executor().advance_clock(Duration::from_millis(later));
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
                let goes_on = window.simulate_next_frame(cx) > 0;
                let key = (window.window_handle().window_id(), SharedString::from("row"));
                let shade = cx.default_global::<Lamps>().0.get(&key).and_then(Weak::upgrade).expect("it is lit");
                let strength = shade.borrow().strength(cx.background_executor().now());
                (strength, goes_on)
            })
        };
        picture(300);
        assert_eq!(picture(300), (0.0, false));
        cx.simulate_mouse_move(point(px(5.0), px(5.0)), None, Modifiers::default());
        let mut picture = |later: u64| {
            cx.executor().advance_clock(Duration::from_millis(later));
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
                window.simulate_next_frame(cx) > 0
            })
        };
        assert!(picture(20), "all of it is on its way");
        picture(200);
        assert!(!picture(20), "and then it rests, with the last picture as it is to stay");
    }
}
