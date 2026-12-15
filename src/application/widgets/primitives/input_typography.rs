// Copyright 2026 the Runebender Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Match Masonry's separate placeholder label to our UI font and retain themed input ink.
//!
//! The pinned Xilem `TextInput` view rebuilds `ContentColor` on its outer input,
//! although Masonry reads that property from the inner `TextArea`.
//! Bridge that update here without replacing the editor or its selection and focus.
//!
//! The wrapper also gives every field two habits of number fields in design tools.
//! A field that takes focus from the keyboard selects its whole text, so typing replaces it.
//! A field with a [`NumberStep`] changes its number with Arrow Up and Arrow Down.

use masonry::accesskit::{Node, Role};
use masonry::app::RenderRoot;
use masonry::core::keyboard::{Key, KeyState, KeyboardEvent, NamedKey};
use masonry::core::{
    AccessCtx, ChildrenIds, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, PointerEvent,
    PropertiesMut, PropertiesRef, RegisterCtx, StyleProperty, TextEvent, Update, UpdateCtx, Widget,
    WidgetId, WidgetMut, WidgetPod, WidgetRef,
};
use masonry::kurbo::{Axis, Point, Size};
use masonry::layout::{LenReq, Length};
use masonry::peniko::Color;
use masonry::properties::ContentColor;
use masonry::widgets::{Label, TextArea, TextInput};
use xilem::core::{MessageCtx, MessageResult, Mut, View, ViewMarker};
use xilem::{Pod, ViewCtx, WidgetView};

fn style_placeholder(mut input: WidgetMut<'_, TextInput>, size: f32) {
    let mut label = TextInput::placeholder_mut(&mut input);
    Label::insert_style(
        &mut label,
        StyleProperty::FontFamily(crate::application::design::UI_FONT_FAMILY.into()),
    );
    Label::insert_style(&mut label, StyleProperty::FontSize(size));
}

/// Set the ink of the editable text, only when it differs.
fn color_input(input: &mut WidgetMut<'_, TextInput>, text_color: Color) {
    let mut text = TextInput::text_mut(input);
    if text.get_prop::<ContentColor>().color != text_color {
        text.insert_prop(ContentColor::new(text_color));
    }
}

fn set_field_name(input: &mut WidgetMut<'_, TextInput>, name: Option<&'static str>) {
    // The stock editable TextArea exposes a semantic placeholder. Its visible caption is separate.
    TextInput::set_placeholder(input, name.unwrap_or_default());
    Label::set_text(&mut TextInput::placeholder_mut(input), "");
}

fn style_input(
    mut input: WidgetMut<'_, TextInput>,
    text_color: Color,
    size: f32,
    name: Option<&'static str>,
) {
    TextArea::insert_style(
        &mut TextInput::text_mut(&mut input),
        crate::application::design::typography::tabular_numerals(),
    );
    color_input(&mut input, text_color);
    if name.is_some() {
        set_field_name(&mut input, name);
    }
    size_input(input, size);
}

fn size_input(mut input: WidgetMut<'_, TextInput>, size: f32) {
    TextArea::insert_style(
        &mut TextInput::text_mut(&mut input),
        StyleProperty::FontSize(size),
    );
    style_placeholder(input, size);
}

/// How Arrow Up and Arrow Down change the number in a field.
///
/// A plain arrow changes the number by 1 and Shift makes that 10, as in Figma. The new number
/// is committed as if the person had typed it and pressed Enter. Text after the number, such
/// as a percent sign, stays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NumberStep {
    /// The smallest number the arrows reach.
    pub(crate) min: Option<f64>,
    /// The largest number the arrows reach.
    pub(crate) max: Option<f64>,
}

impl NumberStep {
    /// The field text after adding `delta` to its number, or `None` when it holds no number.
    fn stepped(self, text: &str, delta: f64) -> Option<String> {
        let trimmed = text.trim();
        let digits = trimmed.trim_end_matches(|c: char| !(c.is_ascii_digit() || c == '.'));
        let suffix = &trimmed[digits.len()..];
        let value = digits.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
        let mut next = value + delta;
        if let Some(min) = self.min {
            next = next.max(min);
        }
        if let Some(max) = self.max {
            next = next.min(max);
        }
        // Fields show at most one decimal, and adding zero avoids a negative zero.
        let next = (next * 10.0).round() / 10.0 + 0.0;
        Some(if next.fract() == 0.0 {
            format!("{next:.0}{suffix}")
        } else {
            format!("{next:.1}{suffix}")
        })
    }
}

/// The widget tree operations that stepping a number needs, so that tests can run it too.
trait StepHost {
    fn focused(&self) -> Option<WidgetId>;
    /// The text of the editable text area with this id.
    fn text_of(&self, id: WidgetId) -> Option<String>;
    /// The step of the field that holds the text area with this id.
    fn step_for(&self, id: WidgetId) -> Option<NumberStep>;
    fn select_all(&mut self, id: WidgetId, length: usize);
    fn text_event(&mut self, event: TextEvent);
}

impl StepHost for RenderRoot {
    fn focused(&self) -> Option<WidgetId> {
        self.focused_widget()
    }
    fn text_of(&self, id: WidgetId) -> Option<String> {
        text_of(self.get_widget(id)?)
    }
    fn step_for(&self, id: WidgetId) -> Option<NumberStep> {
        step_of(self.get_layer_root(0), id)
    }
    fn select_all(&mut self, id: WidgetId, length: usize) {
        if self.get_widget(id).is_some() {
            self.edit_widget(id, |mut widget| {
                TextArea::select_byte_range(&mut widget.downcast::<TextArea<true>>(), 0, length);
            });
        }
    }
    fn text_event(&mut self, event: TextEvent) {
        self.handle_text_event(event);
    }
}

fn text_of(widget: WidgetRef<'_, dyn Widget>) -> Option<String> {
    Some(widget.downcast::<TextArea<true>>()?.text().to_string())
}

/// Change the number in the focused field by `delta`, if that field steps with the arrow keys.
///
/// Returns whether the key was used. The stock text area consumes arrow keys before any
/// ancestor sees them, so the window calls this before it dispatches the key.
pub(crate) fn step_focused_number(root: &mut RenderRoot, delta: f64) -> bool {
    step_focused(root, delta)
}

fn step_focused(host: &mut impl StepHost, delta: f64) -> bool {
    let Some(focused) = host.focused() else {
        return false;
    };
    let Some(text) = host.text_of(focused) else {
        return false;
    };
    let Some(next) = host
        .step_for(focused)
        .and_then(|step| step.stepped(&text, delta))
    else {
        return false;
    };
    // Replacing the selection and pressing Enter reports the change as typing would.
    host.select_all(focused, text.len());
    host.text_event(TextEvent::ClipboardPaste(next.clone()));
    host.text_event(TextEvent::Keyboard(KeyboardEvent {
        state: KeyState::Down,
        key: Key::Named(NamedKey::Enter),
        ..Default::default()
    }));
    // The new number stays selected, so that the next arrow or a typed value replaces it.
    host.select_all(focused, next.len());
    true
}

/// The step of the field that holds the `focused` text area, if it has one.
fn step_of(widget: WidgetRef<'_, dyn Widget>, focused: WidgetId) -> Option<NumberStep> {
    fn holds(widget: WidgetRef<'_, dyn Widget>, id: WidgetId) -> bool {
        widget.id() == id || widget.children().into_iter().any(|child| holds(child, id))
    }
    if let Some(field) = widget.downcast::<InputTypography>() {
        return field.step.filter(|_| holds(widget, focused));
    }
    widget
        .children()
        .into_iter()
        .find_map(|child| step_of(child, focused))
}

pub(crate) struct InputTypography {
    child: WidgetPod<TextInput>,
    text_color: Color,
    size: f32,
    field_name: Option<&'static str>,
    /// Whether taking focus from the keyboard selects the whole text.
    select_on_focus: bool,
    /// Whether the pointer was pressed in the field, so that focus keeps the caret it placed.
    pointer_focus: bool,
    step: Option<NumberStep>,
}
impl InputTypography {
    fn child_mut<'a>(this: &'a mut WidgetMut<'_, Self>) -> WidgetMut<'a, TextInput> {
        this.ctx.get_mut(&mut this.widget.child)
    }
}
impl Widget for InputTypography {
    type Action = ();
    fn register_children(&mut self, ctx: &mut RegisterCtx<'_>) {
        ctx.register_child(&mut self.child);
    }
    fn update(&mut self, ctx: &mut UpdateCtx<'_>, _: &mut PropertiesMut<'_>, event: &Update) {
        if matches!(event, Update::WidgetAdded) {
            let text_color = self.text_color;
            let name = self.field_name;
            let size = self.size;
            ctx.mutate_child_later(&mut self.child, move |input| {
                style_input(input, text_color, size, name);
            });
        }
        match event {
            Update::ChildFocusChanged(true) if self.select_on_focus && !self.pointer_focus => {
                ctx.mutate_child_later(&mut self.child, |mut input| {
                    let mut text = TextInput::text_mut(&mut input);
                    let length = text.widget.text().to_string().len();
                    TextArea::select_byte_range(&mut text, 0, length);
                });
            }
            Update::ChildFocusChanged(false) => self.pointer_focus = false,
            _ => {}
        }
    }
    fn on_pointer_event(
        &mut self,
        _: &mut EventCtx<'_>,
        _: &mut PropertiesMut<'_>,
        event: &PointerEvent,
    ) {
        // The press reaches this wrapper before focus moves, so a click keeps its caret.
        if matches!(event, PointerEvent::Down(_)) {
            self.pointer_focus = true;
        }
    }
    fn measure(
        &mut self,
        ctx: &mut MeasureCtx<'_>,
        _: &PropertiesRef<'_>,
        axis: Axis,
        _: LenReq,
        cross: Option<Length>,
    ) -> Length {
        ctx.redirect_measurement(&mut self.child, axis, cross)
    }
    fn layout(&mut self, ctx: &mut LayoutCtx<'_>, _: &PropertiesRef<'_>, size: Size) {
        ctx.run_layout(&mut self.child, size);
        ctx.place_child(&mut self.child, Point::ORIGIN);
        ctx.derive_baselines(&self.child);
    }
    fn paint(
        &mut self,
        _: &mut PaintCtx<'_>,
        _: &PropertiesRef<'_>,
        _: &mut masonry::imaging::Painter<'_>,
    ) {
    }
    fn accessibility_role(&self) -> Role {
        if self.field_name.is_some() {
            Role::Group
        } else {
            Role::GenericContainer
        }
    }
    fn accessibility(&mut self, _: &mut AccessCtx<'_>, _: &PropertiesRef<'_>, node: &mut Node) {
        if let Some(name) = self.field_name {
            node.set_label(name);
        }
    }
    fn children_ids(&self) -> ChildrenIds {
        ChildrenIds::from_slice(&[self.child.id()])
    }
}

pub(crate) struct InputTypographyView<V> {
    input: V,
    text_color: Color,
    size: f32,
    field_name: Option<&'static str>,
    select_on_focus: bool,
    step: Option<NumberStep>,
}
pub(crate) fn input_typography<V>(
    input: V,
    pal: &crate::application::design::theme::Palette,
) -> InputTypographyView<V> {
    InputTypographyView {
        input,
        text_color: pal.text,
        size: pal.typography.body_size,
        field_name: None,
        select_on_focus: true,
        step: None,
    }
}
impl<V> InputTypographyView<V> {
    /// Name a stock editable field that already has a visible caption beside it.
    pub(crate) fn field_name(mut self, name: &'static str) -> Self {
        self.field_name = Some(name);
        self
    }

    /// Keep the caret where it was when the field takes focus from the keyboard, for fields
    /// that hold longer writing.
    pub(crate) fn keep_caret_on_focus(mut self) -> Self {
        self.select_on_focus = false;
        self
    }

    /// Let Arrow Up and Arrow Down change the field's number.
    pub(crate) fn step(mut self, step: Option<NumberStep>) -> Self {
        self.step = step;
        self
    }
}
impl<V> ViewMarker for InputTypographyView<V> {}
impl<V, State: 'static> View<State, (), ViewCtx> for InputTypographyView<V>
where
    V: WidgetView<State, Widget = TextInput>,
{
    type Element = Pod<InputTypography>;
    type ViewState = V::ViewState;
    fn build(&self, ctx: &mut ViewCtx, state: &mut State) -> (Self::Element, Self::ViewState) {
        let (child, state) = self.input.build(ctx, state);
        (
            ctx.create_pod(InputTypography {
                child: child.new_widget.to_pod(),
                text_color: self.text_color,
                size: self.size,
                field_name: self.field_name,
                select_on_focus: self.select_on_focus,
                pointer_focus: false,
                step: self.step,
            }),
            state,
        )
    }
    fn rebuild(
        &self,
        prev: &Self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
        app: &mut State,
    ) {
        element.widget.text_color = self.text_color;
        element.widget.size = self.size;
        element.widget.select_on_focus = self.select_on_focus;
        element.widget.step = self.step;
        if self.field_name != prev.field_name {
            element.widget.field_name = self.field_name;
            element.ctx.request_accessibility_update();
        }
        let mut child = InputTypography::child_mut(&mut element);
        self.input
            .rebuild(&prev.input, state, ctx, child.reborrow_mut(), app);
        if self.field_name != prev.field_name {
            set_field_name(&mut child, self.field_name);
        }
        if self.size != prev.size {
            size_input(child.reborrow_mut(), self.size);
        }
        color_input(&mut child, self.text_color);
    }
    fn teardown(
        &self,
        state: &mut Self::ViewState,
        ctx: &mut ViewCtx,
        mut element: Mut<'_, Self::Element>,
    ) {
        self.input
            .teardown(state, ctx, InputTypography::child_mut(&mut element));
    }
    fn message(
        &self,
        state: &mut Self::ViewState,
        message: &mut MessageCtx,
        mut element: Mut<'_, Self::Element>,
        app: &mut State,
    ) -> MessageResult<()> {
        self.input.message(
            state,
            message,
            InputTypography::child_mut(&mut element),
            app,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::design::theme::Palette;
    use masonry::properties::{ContentColor, PlaceholderColor};
    use masonry::widgets::TextArea;
    use masonry_testing::TestHarness;
    use std::sync::Arc;
    use xilem::core::{ProxyError, RawProxy, SendMessage, ViewId};
    use xilem::style::Style;

    #[derive(Debug)]
    struct NoProxy;
    impl RawProxy for NoProxy {
        fn send_message(&self, _: Arc<[ViewId]>, _: SendMessage) -> Result<(), ProxyError> {
            Ok(())
        }
        fn dyn_debug(&self) -> &dyn std::fmt::Debug {
            self
        }
    }

    fn context() -> ViewCtx {
        ViewCtx::new(
            Arc::new(NoProxy),
            Arc::new(
                tokio::runtime::Builder::new_current_thread()
                    .build()
                    .expect("create the input view's test runtime"),
            ),
        )
    }

    fn themed_input(
        pal: &Palette,
        contents: String,
    ) -> impl WidgetView<String, Widget = InputTypography> + use<> {
        input_typography(
            crate::application::views::text_input(contents, |value: &mut String, next| {
                *value = next;
            })
            .placeholder("Glyph name")
            .text_color(pal.text)
            .placeholder_color(pal.placeholder_ink())
            .background_color(pal.field())
            .border_color(pal.field_outline),
            pal,
        )
    }

    #[test]
    fn theme_rebuild_updates_input_ink_without_losing_editing_state() {
        for contents in ["zero 0030 680", ""] {
            let mut value = contents.to_owned();
            let mut ctx = context();
            let mut view = themed_input(&Palette::load("light-gray"), value.clone());
            let (pod, mut state) = view.build(&mut ctx, &mut value);
            let mut harness = TestHarness::create_with_size(
                crate::application::views::default_property_set(),
                pod.new_widget,
                (280, 28),
            );
            let (input_id, text_id) = harness.edit_root_widget(|mut wrapper| {
                let mut input = InputTypography::child_mut(&mut wrapper);
                (input.id(), TextInput::text_mut(&mut input).id())
            });
            harness.focus_on(Some(text_id));
            if !contents.is_empty() {
                harness.edit_root_widget(|mut wrapper| {
                    let mut input = InputTypography::child_mut(&mut wrapper);
                    TextArea::select_byte_range(&mut TextInput::text_mut(&mut input), 5, 9);
                });
            }
            let initial = harness.render();
            let selection = harness
                .access_node(text_id)
                .expect("the retained input has an accessibility node")
                .data()
                .text_selection()
                .copied();
            if !contents.is_empty() {
                assert!(selection.is_some(), "the test must retain a real selection");
            }

            let themes = runebender::ui::theme::BUILTIN_THEME_IDS;
            for theme in std::iter::once("dark")
                .chain(themes.iter().copied())
                .chain(themes.iter().rev().copied())
                .chain(std::iter::once("light-gray"))
            {
                let pal = Palette::load(theme);
                let next = themed_input(&pal, value.clone());
                harness.edit_root_widget(|root| {
                    next.rebuild(&view, &mut state, &mut ctx, root, &mut value);
                });
                view = next;
                let actual = harness.render();

                assert_eq!(harness.root_widget().children()[0].id(), input_id);
                let text = harness
                    .get_widget_with_id(text_id)
                    .downcast::<TextArea<true>>()
                    .expect("the original editable text area remains installed");
                assert_eq!(text.get_prop::<ContentColor>().color, pal.text);
                assert_eq!(text.inner().text().to_string(), contents);
                assert_eq!(harness.focused_widget_id(), Some(text_id));
                assert_eq!(
                    harness
                        .access_node(text_id)
                        .expect("the retained input stays accessible")
                        .data()
                        .text_selection()
                        .copied(),
                    selection,
                    "theme {theme} must preserve the current text selection"
                );

                // A retained input must match the fresh rendering in the new theme,
                // including real value ink, placeholder ink, selection and caret.
                let fresh = themed_input(&pal, value.clone());
                let mut fresh_ctx = context();
                let (fresh_pod, _) = fresh.build(&mut fresh_ctx, &mut value);
                let mut fresh_harness = TestHarness::create_with_size(
                    crate::application::views::default_property_set(),
                    fresh_pod.new_widget,
                    (280, 28),
                );
                let fresh_text_id = fresh_harness.edit_root_widget(|mut wrapper| {
                    let mut input = InputTypography::child_mut(&mut wrapper);
                    TextInput::text_mut(&mut input).id()
                });
                fresh_harness.focus_on(Some(fresh_text_id));
                if !contents.is_empty() {
                    fresh_harness.edit_root_widget(|mut wrapper| {
                        let mut input = InputTypography::child_mut(&mut wrapper);
                        TextArea::select_byte_range(&mut TextInput::text_mut(&mut input), 5, 9);
                    });
                }
                assert!(
                    actual == fresh_harness.render(),
                    "retained input rendering must match fresh {theme} rendering"
                );
                if theme == "light-gray" {
                    assert!(
                        actual == initial,
                        "the original input appearance must return"
                    );
                }
            }

            if !contents.is_empty() {
                harness.keyboard_type_chars("9999");
                assert_eq!(
                    harness
                        .get_widget_with_id(text_id)
                        .downcast::<TextArea<true>>()
                        .expect("the retained text area accepts edits")
                        .inner()
                        .text()
                        .to_string(),
                    "zero 9999 680",
                    "typing after the theme changes must replace the retained selection"
                );
            }
        }
    }

    impl StepHost for TestHarness<InputTypography> {
        fn focused(&self) -> Option<WidgetId> {
            self.focused_widget_id()
        }
        fn text_of(&self, id: WidgetId) -> Option<String> {
            text_of(self.try_get_widget(id)?)
        }
        fn step_for(&self, id: WidgetId) -> Option<NumberStep> {
            step_of(self.get_widget_with_id(self.root_id()), id)
        }
        fn select_all(&mut self, id: WidgetId, length: usize) {
            self.edit_widget_with_id(id, |mut widget| {
                TextArea::select_byte_range(&mut widget.downcast::<TextArea<true>>(), 0, length);
            });
        }
        fn text_event(&mut self, event: TextEvent) {
            self.process_text_event(event);
        }
    }

    /// A field that holds `contents`, with the id of its text area.
    fn field(
        contents: &str,
        step: Option<NumberStep>,
    ) -> (TestHarness<InputTypography>, WidgetId) {
        let mut value = contents.to_owned();
        let mut ctx = context();
        let pal = Palette::load("dark");
        let view = input_typography(
            crate::application::views::text_input(value.clone(), |value: &mut String, next| {
                *value = next;
            })
            .text_color(pal.text),
            &pal,
        )
        .step(step);
        let (pod, _) = view.build(&mut ctx, &mut value);
        let mut harness = TestHarness::create_with_size(
            crate::application::views::default_property_set(),
            pod.new_widget,
            (280, 28),
        );
        let text_id = harness.edit_root_widget(|mut wrapper| {
            let mut input = InputTypography::child_mut(&mut wrapper);
            TextInput::text_mut(&mut input).id()
        });
        (harness, text_id)
    }

    fn text(harness: &TestHarness<InputTypography>, text_id: WidgetId) -> String {
        text_of(harness.get_widget_with_id(text_id)).expect("an editable text area")
    }

    #[test]
    fn keyboard_focus_selects_the_whole_text_and_a_click_keeps_its_caret() {
        let (mut harness, text_id) = field("120", None);
        harness.focus_on(Some(text_id));
        harness.keyboard_type_chars("7");
        assert_eq!(
            text(&harness, text_id),
            "7",
            "typing replaces the selected value"
        );

        let (mut harness, text_id) = field("120", None);
        harness.mouse_click_on(text_id, None);
        assert_eq!(harness.focused_widget_id(), Some(text_id));
        harness.keyboard_type_chars("7");
        let typed = text(&harness, text_id);
        assert_eq!(typed.len(), 4, "a click places the caret: {typed}");
    }

    #[test]
    fn arrow_keys_step_and_commit_the_number_of_a_stepping_field() {
        let step = NumberStep {
            min: Some(0.0),
            max: Some(100.0),
        };
        let (mut harness, text_id) = field("40%", Some(step));
        harness.focus_on(Some(text_id));
        while harness.pop_action_erased().is_some() {}

        assert!(step_focused(&mut harness, 1.0));
        assert_eq!(text(&harness, text_id), "41%");
        let mut actions = Vec::new();
        while let Some((action, _)) = harness.pop_action::<masonry::widgets::TextAction>() {
            actions.push(action);
        }
        assert_eq!(
            actions,
            [
                masonry::widgets::TextAction::Changed("41%".into()),
                masonry::widgets::TextAction::Entered("41%".into()),
            ],
            "the step reports the change and commits it"
        );
        assert!(step_focused(&mut harness, 10.0));
        assert_eq!(text(&harness, text_id), "51%");
        assert!(step_focused(&mut harness, 100.0));
        assert_eq!(text(&harness, text_id), "100%", "the step stops at its limit");
        harness.keyboard_type_chars("7");
        assert_eq!(text(&harness, text_id), "7", "the new number stays selected");

        // A field without a step leaves the arrows to the caret.
        let (mut harness, text_id) = field("40", None);
        harness.focus_on(Some(text_id));
        assert!(!step_focused(&mut harness, 1.0));
        assert_eq!(text(&harness, text_id), "40");
    }

    #[test]
    fn number_steps_keep_units_and_decimals() {
        let free = NumberStep::default();
        assert_eq!(free.stepped("25.7", 1.0).as_deref(), Some("26.7"));
        assert_eq!(free.stepped(" 12 ", -10.0).as_deref(), Some("2"));
        assert_eq!(free.stepped("3°", -10.0).as_deref(), Some("-7°"));
        assert_eq!(free.stepped("", 1.0), None);
        assert_eq!(free.stepped("Mixed", 1.0), None);
        let floor = NumberStep {
            min: Some(0.0),
            max: None,
        };
        assert_eq!(floor.stepped("4", -10.0).as_deref(), Some("0"));
    }

    #[test]
    fn placeholder_and_typed_text_have_identical_ink_bounds() {
        let text = TextArea::new_editable("")
            .with_style(StyleProperty::FontFamily(
                crate::application::design::UI_FONT_FAMILY.into(),
            ))
            .with_style(StyleProperty::FontSize(
                runebender::ui::theme::Typography::default().body_size,
            ))
            .prepare()
            .with_props(ContentColor::new(Color::BLACK));
        let input = TextInput::from_text_area(text)
            .with_placeholder("Search glyphs")
            .with_clip(true)
            .prepare()
            .with_props(PlaceholderColor::new(Color::BLACK));
        let mut harness = TestHarness::create_with_size(
            crate::application::views::default_property_set(),
            InputTypography {
                child: input.to_pod(),
                text_color: Color::BLACK,
                size: runebender::ui::theme::Typography::default().body_size,
                field_name: None,
                select_on_focus: true,
                pointer_focus: false,
                step: None,
            }
            .prepare(),
            (170, 28),
        );
        let placeholder = harness.render();
        harness.edit_root_widget(|mut wrapper| {
            let mut input = InputTypography::child_mut(&mut wrapper);
            TextArea::reset_text(&mut TextInput::text_mut(&mut input), "Search glyphs");
        });
        let typed = harness.render();
        harness.edit_root_widget(|mut wrapper| {
            TextInput::set_clip(&mut InputTypography::child_mut(&mut wrapper), false);
        });
        assert_eq!(
            typed,
            harness.render(),
            "clipping must not remove any glyph pixels"
        );
        assert_eq!(
            placeholder, typed,
            "placeholder typography and typed text must render identically"
        );
    }

    #[test]
    fn focused_descenders_and_numeric_text_fit_the_shared_control_height() {
        let contents = "gyp -123.45";
        let text = TextArea::new_editable(contents)
            .with_style(StyleProperty::FontFamily(
                crate::application::design::UI_FONT_FAMILY.into(),
            ))
            .with_style(StyleProperty::FontSize(
                runebender::ui::theme::Typography::default().body_size,
            ))
            .prepare()
            .with_props(ContentColor::new(Color::BLACK));
        let input = TextInput::from_text_area(text)
            .with_clip(true)
            .prepare()
            .with_props(PlaceholderColor::new(Color::BLACK));
        let mut harness = TestHarness::create_with_size(
            crate::application::views::default_property_set(),
            InputTypography {
                child: input.to_pod(),
                text_color: Color::BLACK,
                size: runebender::ui::theme::Typography::default().body_size,
                field_name: None,
                select_on_focus: true,
                pointer_focus: false,
                step: None,
            }
            .prepare(),
            (170, 28),
        );
        let mut text_id = None;
        harness.edit_root_widget(|mut wrapper| {
            let mut input = InputTypography::child_mut(&mut wrapper);
            let mut text = TextInput::text_mut(&mut input);
            text_id = Some(text.ctx.widget_id());
            TextArea::select_text(&mut text, contents);
        });
        harness.focus_on(text_id);
        let clipped = harness.render();
        harness.edit_root_widget(|mut wrapper| {
            TextInput::set_clip(&mut InputTypography::child_mut(&mut wrapper), false);
        });
        assert_eq!(
            clipped,
            harness.render(),
            "selection, caret, ascenders, and descenders fit without vertical clipping"
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn ui_input_font_fallback_distinguishes_arabic_glyphs() {
        let render = |contents: &str, suffix: &str| {
            let path = std::env::temp_dir().join(format!(
                "runebender-arabic-input-{}-{suffix}.png",
                std::process::id()
            ));
            let path_string = path.to_string_lossy().into_owned();
            crate::application::services::screenshot::render_to(
                Arc::new(Palette::load("gray")),
                Color::BLACK,
                |_| {
                    xilem::view::sized_box(crate::application::views::text_input(
                        contents.to_owned(),
                        |_, _| (),
                    ))
                    .width(Length::px(170.0))
                    .height(Length::px(28.0))
                },
                (170, 28),
                1.0,
                &path_string,
                false,
            );
            let image = std::fs::read(&path).expect("Arabic input screenshot should exist");
            std::fs::remove_file(path).expect("Arabic input screenshot should be removable");
            image
        };

        assert_ne!(
            render("\u{0628}", "beh"),
            render("\u{0627}", "alef"),
            "Arabic beh and alef need distinct fallback glyphs, not one tofu box"
        );
    }
}
