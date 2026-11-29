use crate::views::image_memory::preview as scaled_preview;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use teams_core::LinkPreview;

use super::widgets::icon;
use crate::app_state::AppHandle;
use crate::data::Directory;
use crate::theme;

const CARD_WIDTH: f32 = 360.;
const THUMB_WIDTH: f32 = 112.;
const THUMB_WIDTH_COMPACT: f32 = 72.;
const THUMB_MAX_WIDTH_RATIO: f32 = 0.4;
const THUMB_MIN_HEIGHT: f32 = 48.;
const THUMB_MAX_HEIGHT: f32 = 112.;
const THUMB_RADIUS: f32 = 6.;
const CLOSE_SIZE: f32 = 28.;
const JOIN_CHIP_HEIGHT: f32 = 24.;

pub type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

pub fn thumbnail_size(
    declared: Option<(u32, u32)>,
    loaded: Option<(u32, u32)>,
    width: f32,
) -> (f32, f32) {
    let aspect = declared
        .or(loaded)
        .filter(|(width, height)| *width > 0 && *height > 0)
        .map_or(0.6, |(image_width, image_height)| {
            image_height as f32 / image_width as f32
        });
    (
        width,
        (width * aspect)
            .clamp(THUMB_MIN_HEIGHT, THUMB_MAX_HEIGHT)
            .round(),
    )
}

fn thumbnail(
    preview: &LinkPreview,
    id: &str,
    directory: &Directory,
    width: f32,
) -> Option<AnyElement> {
    let image = preview.image()?;
    let entry = directory.image(&image.url);
    let (width, height) = thumbnail_size(
        image.width.zip(image.height),
        entry.and_then(|entry| entry.size),
        width,
    );
    let frame = div()
        .id(ElementId::Name(format!("{id}-thumbnail").into()))
        .w(px(width))
        .h(px(height))
        .flex_none()
        .max_w(relative(THUMB_MAX_WIDTH_RATIO))
        .rounded(px(THUMB_RADIUS))
        .overflow_hidden()
        .bg(theme::background());
    Some(match entry {
        Some(entry) => frame
            .child(
                img(scaled_preview(entry.path.clone()))
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .into_any_element(),
        None => frame
            .flex()
            .items_center()
            .justify_center()
            .child(icon(IconName::Image, 18., theme::text_muted()))
            .into_any_element(),
    })
}

pub fn link_preview_card(
    preview: &LinkPreview,
    id: String,
    directory: &Directory,
    compact: bool,
    close: Option<CloseHandler>,
) -> AnyElement {
    let thumb_width = if compact {
        THUMB_WIDTH_COMPACT
    } else {
        THUMB_WIDTH
    };
    let url = preview.url.clone();
    let title = preview.title.clone().unwrap_or_else(|| preview.domain());
    let close_button = close.map(|close| {
        div()
            .id(ElementId::Name(format!("{id}-close").into()))
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .size(px(CLOSE_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .cursor_pointer()
            .hover(|button| button.bg(theme::popup_hover()))
            .child(icon(IconName::Close, 14., theme::text_muted()))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                close(window, cx);
            })
    });
    h_flex()
        .id(ElementId::Name(id.clone().into()))
        .relative()
        .overflow_hidden()
        .w_full()
        .when(!compact, |card| card.max_w(px(CARD_WIDTH)))
        .gap(px(12.))
        .p(px(8.))
        .items_start()
        .rounded(px(10.))
        .bg(theme::surface())
        .cursor_pointer()
        .hover(|card| card.bg(theme::row_hover()))
        .children(thumbnail(preview, &id, directory, thumb_width))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .when(close_button.is_some(), |column| column.pr(px(CLOSE_SIZE)))
                .child(
                    div()
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_strong())
                        .child(title),
                )
                .children(preview.description.clone().map(|description| {
                    div()
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(description)
                }))
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(theme::text_muted())
                        .child(preview.domain()),
                ),
        )
        .children(close_button)
        .on_click(move |_, _, cx| app_ui_kit::render::hooks::open_link(&url, cx))
        .into_any_element()
}

pub fn meeting_join_chip(id: String, url: String) -> AnyElement {
    h_flex()
        .id(ElementId::Name(id.into()))
        .flex_none()
        .self_start()
        .h(px(JOIN_CHIP_HEIGHT))
        .px(px(12.))
        .gap(px(4.))
        .items_center()
        .rounded_full()
        .bg(theme::accent())
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::on_accent())
        .cursor_pointer()
        .hover(|chip| chip.opacity(0.85))
        .child(icon(IconName::Video, 13., theme::on_accent()))
        .child("Join")
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            let Some(handle) = cx.try_global::<AppHandle>() else {
                return;
            };
            let app = handle.0.clone();
            app.update(cx, |state, cx| state.join_meeting_link(&url, cx));
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{THUMB_MAX_HEIGHT, THUMB_MIN_HEIGHT, thumbnail_size};

    #[test]
    fn thumbnails_keep_the_aspect_within_bounds() {
        assert_eq!(thumbnail_size(Some((320, 160)), None, 112.), (112., 56.));
        assert_eq!(
            thumbnail_size(Some((100, 400)), None, 112.),
            (112., THUMB_MAX_HEIGHT)
        );
        assert_eq!(
            thumbnail_size(Some((400, 20)), None, 112.),
            (112., THUMB_MIN_HEIGHT)
        );
        assert_eq!(thumbnail_size(None, Some((200, 100)), 100.), (100., 50.));
        assert_eq!(thumbnail_size(None, None, 100.), (100., 60.));
    }
}
