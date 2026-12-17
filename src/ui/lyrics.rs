//! The words of the playing track, in a side panel that follows the song.

use egui::{Align, Color32, Frame, Layout, Margin, Rect, Sense, UiBuilder, pos2, vec2};

use crate::app::App;
use crate::i18n::{gettext, pgettext};
use crate::model::{Action, Loadable};
use crate::settings::{
    FullscreenAlbum, FullscreenAlign, FullscreenBackground, FullscreenInvert, FullscreenUpNext,
};
use crate::theme::{self, Icon};
use crate::util;

use super::widgets;

const LINE_SIZE: f32 = 19.0;
const LINE_GAP: f32 = 10.0;
/// The gap between lines in full screen, wider than the panel's.
const FULLSCREEN_LINE_GAP: f32 = 27.0;
/// Where the line being sung sits, as a fraction of the visible lyrics from
/// the top: high up, so the lines to come fill most of the view.
const SUNG_LINE_AT: f32 = 0.2;

/// How much bigger the line being sung is in full screen.
const SUNG_LINE_GROWTH: f32 = 1.15;

/// How far the top of a `line_height` row sits from the top of the view when
/// it is scrolled to where a sung line sits. A row too tall to rise that far
/// sits at the top instead.
fn above_sung_line(viewport: f32, line_height: f32) -> f32 {
    (viewport * SUNG_LINE_AT - line_height / 2.0).max(0.0)
}

/// Scrolls so the middle of `line` sits `SUNG_LINE_AT` of the way down the
/// visible lyrics.
fn show_sung_line(ui: &egui::Ui, line: Rect, animation: Option<egui::style::ScrollAnimation>) {
    let above = above_sung_line(ui.clip_rect().height(), line.height());
    let target = Rect::from_min_max(pos2(line.left(), line.top() - above), line.max);
    match animation {
        Some(animation) => ui.scroll_to_rect_animation(target, Some(Align::Min), animation),
        None => ui.scroll_to_rect(target, Some(Align::Min)),
    }
}

/// The empty room to leave past the last line so the line being sung can
/// rise to where a sung line sits. `content_below` runs from that line's
/// centre to the last line's bottom plus the gap after it: once it already
/// reaches that far, no room is needed, and none is needed when no line is
/// being sung. A row too tall to rise to that position uses the same clamped
/// target as `show_sung_line`.
fn room_after_sung_line(viewport: f32, line_height: f32, content_below: Option<f32>) -> f32 {
    content_below.map_or(0.0, |below| {
        (viewport - above_sung_line(viewport, line_height) - line_height / 2.0 - below).max(0.0)
    })
}

/// The room from the sung line's centre to the last line's bottom, plus the
/// gap the drawing loop leaves after the last line.
fn content_below_sung_line(
    sung_center: Option<f32>,
    last_bottom: f32,
    trailing_gap: f32,
) -> Option<f32> {
    sung_center.map(|center| (last_bottom - center).max(0.0) + trailing_gap)
}

/// The room to leave past the last lyric line. Timed words leave only what
/// the sung line still needs to rise; words without timing have no line to
/// raise, so they keep just this small floor.
const UNSYNCED_END_ROOM: f32 = 60.0;

fn end_room(viewport: f32, synced: bool, line_height: f32, content_below: Option<f32>) -> f32 {
    if synced {
        room_after_sung_line(viewport, line_height, content_below)
    } else {
        UNSYNCED_END_ROOM
    }
}

/// How long a line takes to light up or fade.
const LIGHT_UP_SECONDS: f32 = 0.22;

fn blend(from: egui::Color32, to: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    egui::Color32::from(egui::Rgba::from(from) * (1.0 - t) + egui::Rgba::from(to) * t)
}

/// What a line `grown` times its quiet size is drawn from: the size its
/// letters are laid out at, as a multiple of the quiet size, and how far
/// that picture is then scaled. Letters are only ever drawn at the quiet
/// and the sung size. The font atlas keeps every letter at every size it
/// was asked for until it is full, so a line growing through a size of its
/// own each frame fills it with letters used once, up to a gigabyte (#954).
fn drawn_from(grown: f32) -> (f32, f32) {
    if grown < (1.0 + SUNG_LINE_GROWTH) / 2.0 {
        (1.0, grown)
    } else {
        (SUNG_LINE_GROWTH, grown / SUNG_LINE_GROWTH)
    }
}

/// `galley` drawn `scale` times as large, from the letters it already has
/// in the font atlas.
fn scaled(galley: std::sync::Arc<egui::Galley>, scale: f32) -> std::sync::Arc<egui::Galley> {
    if scale == 1.0 {
        return galley;
    }
    let mut shape = egui::epaint::TextShape::new(pos2(0.0, 0.0), galley, Color32::TRANSPARENT);
    shape.transform(egui::emath::TSTransform::from_scaling(scale));
    // That scales the rows and their letters, and leaves each glyph where
    // and as large as it was laid out. The emoji plugin paints its pictures
    // from the glyphs, so they go along.
    for placed in &mut std::sync::Arc::make_mut(&mut shape.galley).rows {
        for glyph in &mut std::sync::Arc::make_mut(&mut placed.row).glyphs {
            glyph.pos *= scale;
            glyph.advance_width *= scale;
            glyph.line_height *= scale;
            glyph.font_ascent *= scale;
            glyph.font_height *= scale;
            glyph.font_face_ascent *= scale;
            glyph.font_face_height *= scale;
            glyph.uv_rect.offset *= scale;
            glyph.uv_rect.size *= scale;
        }
    }
    shape.galley
}

pub fn side_panel(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let fit = super::yielding_panel(
        ui,
        "lyrics-panel",
        theme::SIDE_PANEL_MIN_WIDTH..=640.0,
        app.settings.lyrics_width,
        ui.available_width() - super::topbar::least_width(ui.ctx()),
    );
    let panel = egui::Panel::right("lyrics-panel")
        .resizable(true)
        .default_size(app.settings.lyrics_width)
        .size_range(fit.range.clone())
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::symmetric(12, 12)),
        );
    let response = panel.show(ui, |ui| {
        let window_controls = super::window_controls_reservation(
            ui.ctx(),
            app.show_queue_panel,
            app.show_lyrics_panel,
            ui.available_width(),
        );
        ui.add_space(window_controls.lyrics_top);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            theme::text(
                ui,
                gettext(app.locale, "Lyrics"),
                theme::bold(18.0),
                palette.text,
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(
                    ui,
                    Icon::X,
                    18.0,
                    palette.secondary,
                    palette.text,
                    &gettext(app.locale, "Close"),
                )
                .clicked()
                {
                    app.actions.push(Action::ToggleLyricsPanel);
                }
                if theme::icon_button(
                    ui,
                    Icon::Expand,
                    18.0,
                    palette.secondary,
                    palette.text,
                    &gettext(app.locale, "Full screen lyrics"),
                )
                .clicked()
                {
                    app.actions.push(Action::SetLyricsFullscreen(true));
                }
                let loaded = matches!(&app.lyrics, Loadable::Loaded(Some(_)));
                if loaded
                    && !app.lyrics_following
                    && theme::pill_button(
                        ui,
                        &palette,
                        &pgettext(app.locale, "lyrics", "Follow"),
                        false,
                    )
                    .clicked()
                {
                    app.lyrics_following = true;
                    app.lyrics_line_shown = None;
                }
            });
        });
        ui.add_space(8.0);
        contents(app, ui);
    });
    let current_width = response.response.rect.width();
    if (app.settings.lyrics_width - current_width).abs() > 1.0
        && super::panel_width_chosen(ui, "lyrics-panel", &fit)
    {
        app.settings.lyrics_width = current_width;
        app.actions.push(Action::SettingsChanged);
    }
}

fn contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let Some(now) = app.now_playing() else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Mic,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Play a song to see its lyrics."),
        );
        return;
    };
    let lyrics = match &app.lyrics {
        Loadable::NotLoaded | Loadable::Loading => {
            if !app.network_reachable {
                widgets::empty_state(
                    ui,
                    &palette,
                    Icon::WifiOff,
                    &gettext(app.locale, "You're offline"),
                    &gettext(
                        app.locale,
                        "Spotifast will reconnect automatically when your connection returns.",
                    ),
                );
            } else {
                widgets::loading_row(ui, &palette, app.locale);
            }
            return;
        }
        Loadable::Failed(error) => {
            if !app.network_reachable {
                widgets::empty_state(
                    ui,
                    &palette,
                    Icon::WifiOff,
                    &gettext(app.locale, "You're offline"),
                    &gettext(
                        app.locale,
                        "Spotifast will reconnect automatically when your connection returns.",
                    ),
                );
                return;
            }
            let message = gettext(
                app.locale,
                // Translators: Keep {error} unchanged. It is the original failure detail.
                "Couldn't fetch the lyrics: {error}",
            )
            .replace("{error}", error);
            ui.add_space(8.0);
            theme::text(ui, message, theme::regular(13.0), palette.secondary);
            ui.add_space(8.0);
            if theme::pill_button(ui, &palette, &gettext(app.locale, "Try again"), false).clicked()
            {
                app.request_lyrics();
            }
            return;
        }
        Loadable::Loaded(None) => {
            widgets::empty_state(
                ui,
                &palette,
                Icon::Mic,
                &gettext(app.locale, "No lyrics"),
                &gettext(app.locale, "No lyrics found for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) if lyrics.instrumental => {
            widgets::empty_state(
                ui,
                &palette,
                Icon::Music,
                &gettext(app.locale, "Instrumental"),
                &gettext(app.locale, "No timed lyrics for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) => lyrics.clone(),
    };

    let active = lyrics.active_line(now.position_ms);
    let follow = app.lyrics_following && app.lyrics_line_shown != Some(active);
    // The line being sung is bold and in the accent colour; every other
    // line is quiet, regular text, the same before and after it has been
    // sung. A line takes 220 ms to light up or fade, as in omarchy-lyrics.
    let quiet = palette.text.gamma_multiply(0.45);
    let scroll = crate::autoscroll::show(
        ui,
        "lyrics-scroll",
        egui::ScrollArea::vertical().auto_shrink([false, false]),
        egui::Vec2b::new(false, true),
        |ui| {
            // Before the first line there is nothing to highlight, so the
            // panel sits at the top rather than wherever it was left.
            if follow && lyrics.synced && active.is_none() {
                let top = ui.cursor().min;
                ui.scroll_to_rect(
                    egui::Rect::from_min_size(top, egui::vec2(1.0, 1.0)),
                    Some(Align::Min),
                );
            }
            ui.add_space(12.0);
            // Where the line being sung and the last line end, for the room
            // the last line needs below it.
            let mut sung_center = None;
            let mut sung_height = 0.0;
            let mut last_bottom = 0.0;
            for (index, line) in lyrics.lines.iter().enumerate() {
                let is_active = active == Some(index);
                let lit = ui.ctx().animate_bool_with_time(
                    egui::Id::unique("lyric-line").with(index),
                    is_active,
                    crate::motion::seconds(ui.ctx(), LIGHT_UP_SECONDS),
                );
                let color = blend(quiet, palette.accent, lit);
                let font = if lit > 0.5 {
                    theme::bold(LINE_SIZE)
                } else {
                    theme::regular(LINE_SIZE)
                };
                // A timed line with no words is the band playing on.
                let text = if line.text.is_empty() && lyrics.synced {
                    "\u{266a}"
                } else {
                    line.text.as_str()
                };
                let sense = if lyrics.synced {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let response = if crate::bidi::is_rtl(text) {
                    let galley = crate::bidi::layout(
                        ui.painter(),
                        text,
                        font,
                        color,
                        ui.available_width(),
                        usize::MAX,
                        None,
                    );
                    ui.add(egui::Label::new(galley).sense(sense))
                } else {
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).font(font).color(color))
                            .sense(sense),
                    )
                };
                crate::autoscroll::row(ui, &response);
                let rect = response.rect;
                if is_active {
                    sung_center = Some(rect.center().y);
                    sung_height = rect.height();
                }
                last_bottom = rect.bottom();
                if lyrics.synced
                    && response.clicked()
                    && let Some(at_ms) = line.at_ms
                {
                    app.actions.push(Action::Seek(at_ms));
                    app.lyrics_following = true;
                }
                if is_active && follow {
                    show_sung_line(ui, rect, None);
                }
                ui.add_space(LINE_GAP);
            }
            // Words without timing can only be followed by the clock: sit
            // at the part of the text the song is probably at.
            if app.lyrics_following && !lyrics.synced && now.duration_ms > 0 {
                let fraction =
                    (f64::from(now.position_ms) / f64::from(now.duration_ms)).clamp(0.0, 1.0);
                let content = ui.min_rect();
                let y = content.top() + content.height() * fraction as f32;
                ui.scroll_to_rect(
                    egui::Rect::from_min_max(
                        egui::pos2(content.left(), y),
                        egui::pos2(content.right(), y + 1.0),
                    ),
                    Some(Align::Center),
                );
            }
            // Room for the last line to rise to where a sung line sits, only
            // as far as the line being sung still has to rise.
            ui.add_space(end_room(
                ui.clip_rect().height(),
                lyrics.synced,
                sung_height,
                content_below_sung_line(sung_center, last_bottom, LINE_GAP),
            ));
        },
    );
    crate::autoscroll::lyrics(ui, scroll.id);
    // Scrolling by hand means the reader wants to look elsewhere; the
    // Follow button in the header picks the song back up.
    if ui.rect_contains_pointer(scroll.inner_rect)
        && ui.input(|input| input.smooth_scroll_delta.y != 0.0)
    {
        app.lyrics_following = false;
    }
    app.lyrics_line_shown = Some(active);
}

pub fn fullscreen(app: &mut App, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(theme::Palette::dark().window))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            background(app, ui, rect);
            // The empty space is the backdrop's switch, as the player bar's
            // is its visualizer's. Everything drawn after this takes its own
            // clicks, and a drag is no click.
            #[cfg(feature = "milkdrop")]
            if ui
                .interact(rect, ui.scope_id().with("lyrics-backdrop"), Sense::click())
                .clicked()
            {
                app.actions.push(Action::ToggleLyricsMilkdrop);
            }
            let top = theme::titlebar_inset(ui.ctx()) + 24.0;
            overlays(app, ui, rect, top);
            if app.now_playing().is_some()
                && (rect.width() >= COVER_BESIDE_MIN_WIDTH || !app.fullscreen_options().lyrics)
            {
                with_cover(app, ui, rect, top);
                return;
            }
            let width = fullscreen_content_width(rect.width());
            let region = Rect::from_min_max(
                pos2(rect.center().x - width / 2.0, rect.top() + top),
                pos2(rect.center().x + width / 2.0, rect.bottom()),
            );
            let mut content = ui.new_child(UiBuilder::new().max_rect(region));
            fullscreen_header(app, &mut content);
            content.add_space(20.0);
            track_heading(app, &mut content);
            content.add_space(16.0);
            fullscreen_contents(app, &mut content);
        });
}

/// The widest the lyrics get beside the cover, so lines stay easy to read.
const LYRICS_BESIDE_WIDTH: f32 = 640.0;

/// The narrowest window that shows the cover beside the lyrics; narrower
/// ones keep a single column with a small cover in the heading.
const COVER_BESIDE_MIN_WIDTH: f32 = 900.0;

/// Full screen with the cover large: beside the lyrics when there are
/// words to follow, and alone in the middle when there are none, a calm
/// view of what is playing.
fn with_cover(app: &mut App, ui: &mut egui::Ui, rect: Rect, top: f32) {
    let outer = Rect::from_min_max(
        pos2(rect.left() + 48.0, rect.top() + top),
        pos2(rect.right() - 48.0, rect.bottom() - 40.0),
    );
    let mut header = ui.new_child(UiBuilder::new().max_rect(outer));
    fullscreen_header(app, &mut header);
    let below = Rect::from_min_max(
        pos2(outer.left(), header.min_rect().bottom() + 24.0),
        outer.max,
    );
    // The cover moves aside only for words to read. While they load it
    // stays in the middle, so a song that turns out to have none never
    // moves at all.
    let options = app.fullscreen_options();
    let info = cover_info_height(&options);
    let lyrics_layout = Layout::top_down(match options.lyrics_align {
        FullscreenAlign::Left => Align::Min,
        FullscreenAlign::Center => Align::Center,
        FullscreenAlign::Right => Align::Max,
    });
    let words = options.lyrics
        && matches!(&app.lyrics, Loadable::Loaded(Some(lyrics)) if !lyrics.instrumental);
    // The queue docks right while its flag is on, in both arrangements.
    // Without it the room below is untouched, preserving the stock layout.
    let gap = 64.0;
    let queue_width = if app.show_queue_panel {
        // Shared with the side panel's persisted width; the column's drag
        // strip below writes the same field.
        app.settings.queue_width.clamp(
            super::queue::FULLSCREEN_COLUMN_MIN,
            super::queue::FULLSCREEN_COLUMN_MAX,
        )
    } else {
        0.0
    };
    let queue_gap = if app.show_queue_panel { gap } else { 0.0 };
    let lyrics_end = below.right() - queue_width - queue_gap;
    if app.show_queue_panel {
        let queue_rect = Rect::from_min_max(
            pos2(below.right() - queue_width, below.top()),
            pos2(below.right(), below.bottom()),
        );
        let mut queue_ui = ui.new_child(UiBuilder::new().max_rect(queue_rect));
        super::queue::fullscreen_column(app, &mut queue_ui);
    }
    if words {
        if app.show_queue_panel {
            // The cover docks left; the lyrics take the middle that remains.
            let room = lyrics_end - below.left();
            let side = (room * 0.42).min(below.height() - info).clamp(160.0, 520.0);
            let column = Rect::from_min_size(
                pos2(below.left(), below.center().y - (side + info) / 2.0),
                vec2(side, side + info),
            );
            big_cover(app, ui, column, Align::Min);
            let lyrics_avail = lyrics_end - column.right() - gap;
            let lyrics_width = lyrics_avail.clamp(80.0, LYRICS_BESIDE_WIDTH);
            // Centre the block between the cover and the queue when there is
            // room to spare; it hugs the cover on narrow windows.
            let lyrics_x = column.right() + gap + (lyrics_avail - lyrics_width).max(0.0) / 2.0;
            let lyrics = Rect::from_min_max(
                pos2(lyrics_x, below.top()),
                pos2(lyrics_x + lyrics_width, below.bottom()),
            );
            let mut content = ui.new_child(UiBuilder::new().max_rect(lyrics).layout(lyrics_layout));
            fullscreen_contents(app, &mut content);
        } else {
            // The cover and the lyrics are one group, centred in the window.
            let side = (below.width() * 0.38)
                .min(below.height() - info)
                .clamp(200.0, 520.0);
            let lyrics_width = (below.width() - side - gap).min(LYRICS_BESIDE_WIDTH);
            let left = below.center().x - (side + gap + lyrics_width) / 2.0;
            let column = Rect::from_min_size(
                pos2(left, below.center().y - (side + info) / 2.0),
                vec2(side, side + info),
            );
            big_cover(app, ui, column, Align::Min);
            let lyrics = Rect::from_min_max(
                pos2(column.right() + gap, below.top()),
                pos2(column.right() + gap + lyrics_width, below.bottom()),
            );
            let mut content = ui.new_child(UiBuilder::new().max_rect(lyrics).layout(lyrics_layout));
            fullscreen_contents(app, &mut content);
        }
    } else {
        let span = Rect::from_min_max(
            pos2(below.left(), below.top()),
            pos2(lyrics_end, below.bottom()),
        );
        // Without the queue the span is the whole room, matching the stock
        // centred cover exactly.
        let min_side = if app.show_queue_panel { 160.0 } else { 200.0 };
        let side = (span.height() - info - 50.0)
            .min(span.width() * 0.5)
            .clamp(min_side, 560.0);
        let column = Rect::from_center_size(span.center(), vec2(side, side + info));
        big_cover(app, ui, column, Align::Center);
        if !options.lyrics || options.auto_hide_lyrics {
            return;
        }
        // Why there are no words, quietly, under the song, or that they
        // are still being fetched.
        let (heading, detail) = match &app.lyrics {
            Loadable::Loaded(Some(_)) => (
                gettext(app.locale, "Instrumental"),
                gettext(app.locale, "No timed lyrics for this track."),
            ),
            Loadable::Loaded(None) => (
                gettext(app.locale, "No lyrics"),
                gettext(app.locale, "No lyrics found for this track."),
            ),
            Loadable::Failed(error) => (
                gettext(
                    app.locale,
                    // Translators: Keep {error} unchanged. It is the original failure detail.
                    "Couldn't fetch the lyrics: {error}",
                )
                .replace("{error}", error)
                .into(),
                Default::default(),
            ),
            Loadable::NotLoaded | Loadable::Loading => {
                (gettext(app.locale, "Loading…"), Default::default())
            }
        };
        let heading = ui.painter().text(
            pos2(column.center().x, column.bottom() + 8.0),
            egui::Align2::CENTER_TOP,
            heading,
            theme::semibold(13.0),
            ink(ui, 200),
        );
        if matches!(app.lyrics, Loadable::Failed(_)) {
            let retry = Rect::from_center_size(
                pos2(column.center().x, heading.bottom() + 24.0),
                vec2(column.width(), 32.0),
            );
            let mut retry_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(retry)
                    .layout(Layout::top_down(Align::Center)),
            );
            let label = gettext(app.locale, "Try again");
            if theme::pill_button(&mut retry_ui, &fs_palette(ui), &label, false).clicked() {
                app.actions.push(Action::RetryLyrics);
            }
            return;
        }
        ui.painter().text(
            pos2(column.center().x, heading.bottom() + 4.0),
            egui::Align2::CENTER_TOP,
            detail,
            theme::regular(13.0),
            ink(ui, 170),
        );
    }
}

/// The playing song's cover filling the top of `column`, with its title and
/// artists beneath, aligned to its left edge or centred.
fn big_cover(app: &mut App, ui: &mut egui::Ui, column: Rect, align: Align) {
    let Some(uri) = app.now_playing().map(|now| now.uri) else {
        return;
    };
    if !app.fullscreen_options().song_change_animation {
        big_cover_at(app, ui, column, align);
        return;
    }
    // A new song's cover and words rise into place as they fade in.
    let id = egui::Id::unique("fullscreen-song-change");
    let time = ui.input(|input| input.time);
    let since = match ui.ctx().data(|data| data.get_temp::<(String, f64)>(id)) {
        Some((shown, at)) if shown == uri => time - at,
        Some(_) => {
            ui.ctx().data_mut(|data| data.insert_temp(id, (uri, time)));
            0.0
        }
        // Opening full screen shows the song as it is.
        None => {
            ui.ctx()
                .data_mut(|data| data.insert_temp(id, (uri, time - 1.0)));
            1.0
        }
    };
    let appear = (since as f32 / SONG_CHANGE_SECONDS).clamp(0.0, 1.0);
    let eased = appear * appear * (3.0 - 2.0 * appear);
    if appear < 1.0 {
        ui.ctx().request_repaint();
    }
    ui.scope(|ui| {
        ui.multiply_opacity(eased);
        big_cover_at(
            app,
            ui,
            column.translate(vec2(0.0, (1.0 - eased) * 24.0)),
            align,
        );
    });
}

/// How long a new song's cover takes to rise into place.
const SONG_CHANGE_SECONDS: f32 = 0.6;

fn big_cover_at(app: &mut App, ui: &mut egui::Ui, column: Rect, align: Align) {
    let Some(now) = app.now_playing() else {
        return;
    };
    let side = column.width();
    let cover = Rect::from_min_size(column.min, vec2(side, side));
    let radius = 10.0;
    ui.painter().add(
        egui::epaint::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: Color32::from_black_alpha(140),
        }
        .as_shape(cover, radius),
    );
    widgets::playing_cover(
        ui,
        &fs_palette(ui),
        app.backend.art(),
        "fullscreen-lyrics",
        now.art_url.as_deref().or(now.art_small.as_deref()),
        cover,
        radius,
    );
    let art = now.art_url.is_some() || now.art_small.is_some();
    cover_opens_immersive(app, ui, cover, art);
    let words = Rect::from_min_max(pos2(column.left(), cover.bottom() + 18.0), column.max);
    let mut text = ui.new_child(
        UiBuilder::new()
            .max_rect(words)
            .layout(Layout::top_down(align)),
    );
    text.spacing_mut().item_spacing.y = 4.0;
    let options = app.fullscreen_options();
    let title = if options.trim_title {
        trim_title(&now.title)
    } else {
        now.title.clone()
    };
    text.add(
        egui::Label::new(
            egui::RichText::new(title)
                .font(theme::semibold(22.0))
                .color(ink(ui, 255)),
        )
        .truncate(),
    );
    let artists = if options.show_all_artists || now.artists.is_empty() {
        now.subtitle.clone()
    } else {
        now.artists[0].name.clone()
    };
    text.add(
        egui::Label::new(
            egui::RichText::new(artists)
                .font(theme::regular(14.0))
                .color(ink(ui, 225)),
        )
        .truncate(),
    );
    let album = match options.show_album {
        FullscreenAlbum::Never => None,
        FullscreenAlbum::Always => Some(now.album_name.clone()),
        FullscreenAlbum::WithYear => Some(match app.now_playing_year() {
            Some(year) if !now.album_name.is_empty() => {
                format!("{} \u{2022} {year}", now.album_name)
            }
            _ => now.album_name.clone(),
        }),
    };
    if let Some(album) = album.filter(|album| !album.is_empty()) {
        text.add(
            egui::Label::new(
                egui::RichText::new(album)
                    .font(theme::regular(13.0))
                    .color(ink(ui, 170)),
            )
            .truncate(),
        );
    }
    if options.player_controls {
        text.add_space(6.0);
        cover_controls(app, &mut text, &now, column.width());
    }
    if options.progress_bar {
        text.add_space(4.0);
        cover_progress(app, &mut text, &now, column.width(), options.remaining_time);
    }
}

/// A lyric line laid out within `wrap`, its rows aligned as the column is:
/// the Full Screen extension can set the lyrics to the centre or the right.
fn aligned_line(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    wrap: f32,
) -> std::sync::Arc<egui::Galley> {
    let halign = ui.layout().horizontal_align();
    if halign == Align::Min || fastframe_ui::bidi::has_rtl(text) {
        return crate::bidi::layout(ui.painter(), text, font, color, wrap, usize::MAX, None);
    }
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, wrap);
    job.halign = halign;
    ui.painter().layout_job(job)
}

/// How much room the cover's column needs below the cover for what the
/// options show there.
fn cover_info_height(options: &crate::settings::FullscreenSettings) -> f32 {
    let mut height = 90.0;
    if options.show_album != FullscreenAlbum::Never {
        height += 20.0;
    }
    if options.player_controls {
        height += 40.0;
    }
    if options.progress_bar {
        height += 26.0;
    }
    height
}

/// A title without what versions add to it: "(Remastered 2011)",
/// "[Live]", "- Radio Edit" and the like.
fn trim_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut depth = 0usize;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let cut = match out.find(" - ") {
        Some(at) if at > 0 => &out[..at],
        _ => out.as_str(),
    };
    let cut = cut.split_whitespace().collect::<Vec<_>>().join(" ");
    if cut.is_empty() {
        title.to_owned()
    } else {
        cut
    }
}

/// Shuffle, previous, play or pause, next and repeat, in a row under the
/// song, as wide as the cover.
fn cover_controls(app: &mut App, ui: &mut egui::Ui, now: &crate::app::NowPlaying, width: f32) {
    let palette = fs_palette(ui);
    let quiet = ink(ui, 200);
    let (row, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    let locale = app.locale;
    let buttons: [(Icon, f32, Color32, String, Action); 5] = [
        (
            Icon::Shuffle,
            16.0,
            if now.shuffle { palette.accent } else { quiet },
            gettext(locale, "Shuffle").to_string(),
            Action::ToggleShuffle,
        ),
        (
            Icon::SkipBackFilled,
            18.0,
            ink(ui, 255),
            gettext(locale, "Previous").to_string(),
            Action::Previous,
        ),
        (
            if now.playing {
                Icon::PauseFilled
            } else {
                Icon::PlayFilled
            },
            24.0,
            ink(ui, 255),
            if now.playing {
                gettext(locale, "Pause").to_string()
            } else {
                gettext(locale, "Play").to_string()
            },
            Action::TogglePlay,
        ),
        (
            Icon::SkipForwardFilled,
            18.0,
            ink(ui, 255),
            gettext(locale, "Next").to_string(),
            Action::Next,
        ),
        (
            if now.repeat == crate::player::RepeatMode::Track {
                Icon::Repeat1
            } else {
                Icon::Repeat
            },
            16.0,
            if now.repeat == crate::player::RepeatMode::Off {
                quiet
            } else {
                palette.accent
            },
            gettext(locale, "Repeat").to_string(),
            Action::CycleRepeat,
        ),
    ];
    // Spread across the cover's width, the play button in the middle.
    let slot = width / buttons.len() as f32;
    for (index, (icon, size, color, tip, action)) in buttons.into_iter().enumerate() {
        let center = pos2(row.left() + slot * (index as f32 + 0.5), row.center().y);
        let side = theme::icon_button_side(ui.ctx(), size);
        let rect = Rect::from_center_size(center, vec2(side, side));
        let clicked = theme::icon_button_at(
            ui,
            ui.scope_id().with(("fullscreen-control", index)),
            rect,
            icon,
            size,
            color,
            ink(ui, 255),
            false,
            &tip,
        )
        .clicked();
        if clicked && now.can_control {
            app.actions.push(action);
        }
    }
}

/// The song's progress under it, with the time played and its length or
/// what is left; drag or click it to seek.
fn cover_progress(
    app: &mut App,
    ui: &mut egui::Ui,
    now: &crate::app::NowPlaying,
    width: f32,
    remaining: bool,
) {
    let palette = fs_palette(ui);
    let (row, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    let label_width = 40.0;
    let font = theme::regular(11.5);
    let color = ink(ui, 200);
    let position = app
        .seek_preview
        .map(|fraction| (fraction * now.duration_ms as f32) as u32)
        .unwrap_or(now.position_ms);
    ui.painter().text(
        pos2(row.left(), row.center().y),
        egui::Align2::LEFT_CENTER,
        util::format_duration_ms(position),
        font.clone(),
        color,
    );
    let end = if remaining {
        format!(
            "-{}",
            util::format_duration_ms(now.duration_ms.saturating_sub(position))
        )
    } else {
        util::format_duration_ms(now.duration_ms)
    };
    ui.painter().text(
        pos2(row.right(), row.center().y),
        egui::Align2::RIGHT_CENTER,
        end,
        font,
        color,
    );
    let bar = Rect::from_min_max(
        pos2(row.left() + label_width, row.top() + 2.0),
        pos2(row.right() - label_width, row.bottom() - 2.0),
    );
    let fraction = if now.duration_ms > 0 {
        position as f32 / now.duration_ms as f32
    } else {
        0.0
    };
    match widgets::thin_slider_at(
        ui,
        &palette,
        ui.scope_id().with("fullscreen-progress"),
        &gettext(app.locale, "Playback position (%)"),
        fraction,
        bar,
        None,
    ) {
        widgets::SliderEvent::Dragging(value) => app.seek_preview = Some(value),
        widgets::SliderEvent::Committed(value) => {
            app.seek_preview = None;
            app.actions
                .push(Action::Seek((value * now.duration_ms as f32) as u32));
        }
        widgets::SliderEvent::None => {}
    }
}

/// The clock at the top and the next song's card in the top right corner,
/// each as the options ask.
fn overlays(app: &mut App, ui: &mut egui::Ui, rect: Rect, top: f32) {
    let options = app.fullscreen_options();
    if options.clock {
        let now = jiff::Zoned::now();
        ui.painter().text(
            pos2(rect.center().x, rect.top() + top + 4.0),
            egui::Align2::CENTER_TOP,
            now.strftime("%-I:%M %p").to_string(),
            theme::semibold(16.0),
            ink(ui, 235),
        );
        // Wake for the next minute, not every frame.
        let seconds = u64::try_from(now.second()).unwrap_or(0).min(59);
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs(60 - seconds));
    }
    let Some(now) = app.now_playing() else {
        return;
    };
    let left_ms = now.duration_ms.saturating_sub(now.position_ms);
    let show = match options.up_next {
        FullscreenUpNext::Never => false,
        FullscreenUpNext::Always => true,
        FullscreenUpNext::Smart => {
            now.duration_ms > 0 && left_ms <= options.up_next_seconds.saturating_mul(1000)
        }
    };
    if !show || app.show_queue_panel {
        return;
    }
    let Some(next) = app.up_next().cloned() else {
        return;
    };
    let art = next.image(64).map(str::to_owned);
    let name = if options.trim_title {
        trim_title(next.name())
    } else {
        next.name().to_owned()
    };
    let line = format!("{name} \u{2022} {}", next.subtitle());
    let art_side = 56.0;
    let right = rect.right() - 48.0;
    let y = rect.top() + top + 44.0;
    let art_rect = Rect::from_min_size(pos2(right - art_side, y), vec2(art_side, art_side));
    widgets::paint_cover(
        ui,
        &fs_palette(ui),
        art.as_deref(),
        art_rect,
        6.0,
        Icon::Music,
        Some(app.backend.art()),
    );
    let text_right = art_rect.left() - 12.0;
    ui.painter().text(
        pos2(text_right, art_rect.top() + 14.0),
        egui::Align2::RIGHT_CENTER,
        gettext(app.locale, "UP NEXT"),
        theme::semibold(11.0),
        ink(ui, 220),
    );
    let max_width = (rect.width() * 0.4).max(120.0);
    let galley = ui
        .painter()
        .layout(line, theme::semibold(13.0), ink(ui, 255), max_width);
    let pos = pos2(text_right - galley.size().x, art_rect.top() + 26.0);
    ui.painter().galley(pos, galley, ink(ui, 255));
}

fn fullscreen_content_width(viewport_width: f32) -> f32 {
    let available = (viewport_width - 48.0).max(0.0);
    (viewport_width * 0.72).clamp(400.0, 960.0).min(available)
}

fn preferred_backdrop_art(small: Option<String>, large: Option<String>) -> Option<String> {
    small.or(large)
}

/// How bright the brightest of the picture may stay behind the words, so a
/// white preset reads like the dimmed art does.
const BACKDROP_GLOW: f32 = 0.2;
/// The dimming's limits: even a dark preset's sparks stay this far under the
/// white of the words, and a bright one is never lost altogether.
const BACKDROP_DIM: std::ops::RangeInclusive<f32> = 0.2..=0.32;

/// How much of the picture's brightness to keep, for one this bright.
fn backdrop_dim(glow: f32) -> f32 {
    (BACKDROP_GLOW / glow.max(0.01)).clamp(*BACKDROP_DIM.start(), *BACKDROP_DIM.end())
}

/// MilkDrop filling `rect`, dimmed so the words stay clear whatever it draws.
/// `false` leaves the art: there is no picture yet, or none to be had.
#[cfg(feature = "milkdrop")]
fn milkdrop_backdrop(app: &mut App, ui: &mut egui::Ui, rect: Rect) -> bool {
    use crate::milkdrop::pane::{Picture, UV};
    if !app.milkdrop_behind_lyrics() {
        return false;
    }
    let ctx = ui.ctx().clone();
    let pixels = rect.size() * ctx.pixels_per_point();
    let picture = app.milkdrop_picture(&ctx, [pixels.x, pixels.y]);
    let Picture::Frame(texture) = picture else {
        if picture == Picture::Waiting {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            // No MilkDrop to be had: as if the art was never clicked.
            app.actions.push(Action::LeaveImmersive);
        }
        return false;
    };
    app.immersive_arrived();
    let dim = ctx.animate_value_with_time(
        egui::Id::unique("lyrics-backdrop-dim"),
        backdrop_dim(app.milkdrop_glow()),
        crate::motion::seconds(&ctx, 0.5),
    );
    let tint = Color32::from_gray((dim * 255.0).round() as u8);
    ui.painter()
        .with_clip_rect(rect)
        .image(texture, rect, UV, tint);
    if app.now_playing().is_some_and(|now| now.playing) {
        theme::visualiser_frame(&ctx, Some(app.milkdrop_pane_fps()));
    }
    true
}

/// MilkDrop alone, edge to edge and at full brightness, under the root of the
/// window so that the player bar comes and goes over it without resizing it.
/// Returns whether the controls show.
#[cfg(feature = "milkdrop")]
pub fn immersive(app: &mut App, ui: &mut egui::Ui) -> bool {
    use crate::milkdrop::pane::{Picture, UV};
    let ctx = ui.ctx().clone();
    let rect = ctx.viewport_rect();
    ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
    let pixels = rect.size() * ctx.pixels_per_point();
    match app.milkdrop_picture(&ctx, [pixels.x, pixels.y]) {
        Picture::Frame(texture) => {
            ui.painter().image(texture, rect, UV, Color32::WHITE);
        }
        Picture::Waiting => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
        Picture::None => app.actions.push(Action::LeaveImmersive),
    }
    if app.now_playing().is_some_and(|now| now.playing) {
        theme::visualiser_frame(&ctx, Some(app.milkdrop_pane_fps()));
    }
    let moved = ctx.input(|input| input.pointer.delta() != egui::Vec2::ZERO);
    let now = ctx.input(|input| input.time);
    let left = app.immersive_controls(moved, now);
    match left {
        Some(left) => ctx.request_repaint_after(std::time::Duration::from_secs_f64(left)),
        None => ctx.set_cursor_icon(egui::CursorIcon::None),
    }
    left.is_some()
}

/// Everything in immersive mode that is not a control: any click there brings
/// the view back.
#[cfg(feature = "milkdrop")]
pub fn immersive_click(app: &mut App, ui: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(Frame::new())
        .show(ui, |ui| {
            let rect = ui.max_rect();
            if ui
                .interact(rect, ui.scope_id().with("immersive"), Sense::click())
                .clicked()
            {
                app.actions.push(Action::LeaveImmersive);
            }
        });
}

/// The cover is the way into immersive mode, if there is MilkDrop to go to.
fn cover_opens_immersive(app: &mut App, ui: &egui::Ui, cover: Rect, art: bool) {
    #[cfg(feature = "milkdrop")]
    if art
        && ui
            .interact(cover, ui.scope_id().with("lyrics-cover"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    {
        app.actions.push(Action::EnterImmersive);
    }
    #[cfg(not(feature = "milkdrop"))]
    let _ = (app, ui, cover, art);
}

fn background(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let options = app.fullscreen_options();
    let album_art = app
        .now_playing()
        .and_then(|now| preferred_backdrop_art(now.art_small, now.art_url));
    let brightness = options.background_brightness.clamp(0.2, 2.0);
    // How light the background is, 0..=1, for automatic inverted colours.
    let shade_of = |color: Color32| {
        (0.2126 * f32::from(color.r())
            + 0.7152 * f32::from(color.g())
            + 0.0722 * f32::from(color.b()))
            / 255.0
    };
    let solid = match options.background {
        FullscreenBackground::AlbumArt | FullscreenBackground::ArtistArt => None,
        FullscreenBackground::DynamicColor => Some(
            app.tint_for(album_art.as_deref())
                .unwrap_or(Color32::from_gray(0x50)),
        ),
        FullscreenBackground::StaticColor => {
            let [r, g, b] = options.static_color;
            Some(Color32::from_rgb(r, g, b))
        }
    };
    let base_light = BACKDROP_LIGHT[0] * brightness;
    let lightness = match solid {
        Some(color) => shade_of(color) * base_light,
        None => {
            app.tint_for(album_art.as_deref()).map_or(0.3, shade_of)
                * base_light
                * f32::from(BACKDROP_ART)
                / 255.0
        }
    };
    let inverted = match options.invert_colors {
        FullscreenInvert::Never => false,
        FullscreenInvert::Always => true,
        FullscreenInvert::Auto => lightness > 0.55,
    };
    ui.ctx()
        .data_mut(|data| data.insert_temp(egui::Id::unique(INVERTED_ID), inverted));
    theme::apply_local(ui, &fs_palette(ui));
    #[cfg(feature = "milkdrop")]
    if milkdrop_backdrop(app, ui, rect) {
        return;
    }
    let painter = ui.painter().with_clip_rect(rect);
    if let Some(color) = solid {
        // One fill, darkened downwards as the art is, so the words read.
        let shade = |light: f32| {
            let scale = (light * brightness).min(1.0);
            let channel = |c: u8| (f32::from(c) * scale).round() as u8;
            Color32::from_rgb(channel(color.r()), channel(color.g()), channel(color.b()))
        };
        let [top, bottom] = BACKDROP_LIGHT.map(shade);
        painter.add(widgets::vertical_gradient(rect, top, bottom));
        return;
    }
    let art = if options.background == FullscreenBackground::ArtistArt {
        app.now_playing_artist_art().or(album_art)
    } else {
        album_art
    };
    let ctx = ui.ctx().clone();
    let image = app
        .lyrics_backdrop
        .texture_blurred(
            &ctx,
            app.backend.art(),
            art.as_deref(),
            options.background_blur,
        )
        .map(|texture| (texture.id(), texture.resolution_vec2()));
    // Art that fills its picture is one layer the size of the window, already
    // as dark as it ends up. The art, a veil and a gradient were three, and
    // every frame draws them all again, whatever small thing moved.
    let (tint, veil) = backdrop_layers(image.map(|_| app.lyrics_backdrop.is_opaque()));
    let time = ctx.input(|input| input.time);
    let drift = options
        .animated_background
        .then(|| time as f32 * options.animation_speed.clamp(0.05, 1.0));
    if drift.is_some() {
        // A slow drift needs no more than 30 frames a second.
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    }
    let shade = |gray: u8, alpha: f32| {
        let gray = (f32::from(gray) * brightness * alpha).min(255.0) as u8;
        Color32::from_rgba_premultiplied(gray, gray, gray, (alpha * 255.0) as u8)
    };
    if let (Some((texture, size)), Some(tint)) = (image, tint) {
        let corners = backdrop_corners(cover_uv(rect.size(), size), drift);
        // A new song's background fades in over the last one's.
        let fade = options.background_fade.max(0.0);
        let mut alpha = 1.0;
        if fade > 0.0
            && let Some((previous, elapsed)) = app.lyrics_backdrop.fading_from()
            && elapsed.as_secs_f32() < fade
        {
            alpha = elapsed.as_secs_f32() / fade;
            let old = backdrop_corners(cover_uv(rect.size(), previous.resolution_vec2()), drift);
            painter.add(shaded_image_at(
                previous.id(),
                rect,
                old,
                tint.map(|gray| shade(gray, 1.0)),
            ));
            ctx.request_repaint();
        }
        painter.add(shaded_image_at(
            texture,
            rect,
            corners,
            tint.map(|gray| shade(gray, alpha)),
        ));
    }
    if let Some(veil) = veil {
        let [top, bottom] = veil.map(Color32::from_black_alpha);
        painter.add(widgets::vertical_gradient(rect, top, bottom));
    }
}

/// Where full screen keeps whether its colours are inverted this frame.
const INVERTED_ID: &str = "fullscreen-inverted";

fn inverted(ui: &egui::Ui) -> bool {
    ui.ctx()
        .data(|data| data.get_temp::<bool>(egui::Id::unique(INVERTED_ID)))
        .unwrap_or(false)
}

/// Full screen's palette: dark, or light while its colours are inverted.
fn fs_palette(ui: &egui::Ui) -> theme::Palette {
    if inverted(ui) {
        theme::Palette::light()
    } else {
        theme::Palette::dark()
    }
}

/// A grey of full screen's text, `gray` on the dark background and its
/// opposite while the colours are inverted.
fn ink(ui: &egui::Ui, gray: u8) -> Color32 {
    if inverted(ui) {
        Color32::from_gray(255 - gray)
    } else {
        Color32::from_gray(gray)
    }
}

/// The picture's corners in the texture, `uv` turned and zoomed a little as
/// `drift` moves on, so the background wanders slowly; still without it.
pub(super) fn backdrop_corners(uv: Rect, drift: Option<f32>) -> [egui::Pos2; 4] {
    let corners = [
        uv.left_top(),
        uv.right_top(),
        uv.right_bottom(),
        uv.left_bottom(),
    ];
    let Some(t) = drift else {
        return corners;
    };
    let center = uv.center();
    let angle = (t * 0.35).sin() * 0.25;
    // Zoomed in far enough that a turned picture still fills the window.
    let zoom = 0.68 + 0.04 * (t * 0.5).sin();
    let (sin, cos) = angle.sin_cos();
    corners.map(|corner| {
        let offset = (corner - center) * zoom;
        center
            + vec2(
                offset.x * cos - offset.y * sin,
                offset.x * sin + offset.y * cos,
            )
    })
}

/// `texture` over `rect` from the texture's `corners`, clockwise from the
/// top left, tinted from `top` down to `bottom`.
pub(super) fn shaded_image_at(
    texture: egui::TextureId,
    rect: Rect,
    corners: [egui::Pos2; 4],
    [top, bottom]: [Color32; 2],
) -> egui::Shape {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv, color) in [
        (rect.left_top(), corners[0], top),
        (rect.right_top(), corners[1], top),
        (rect.right_bottom(), corners[2], bottom),
        (rect.left_bottom(), corners[3], bottom),
    ] {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    egui::Shape::mesh(mesh)
}

/// How much of its light the backdrop keeps at the top of the view and at
/// the bottom. It darkens downwards, so the words and the player bar read
/// over any cover.
const BACKDROP_LIGHT: [f32; 2] = [135.0 / 255.0, 135.0 / 255.0 * 160.0 / 255.0];

/// The tint of the blurred art before anything darkens it.
const BACKDROP_ART: u8 = 180;

/// What the backdrop paints, each as its shade at the top and at the bottom
/// of the view: the tint of the blurred art, and black over the whole view.
///
/// `art` is whether the art fills its whole picture, `None` while there is
/// no art. Art that does is tinted as dark as the black would make it and
/// needs no black: one layer the size of the window instead of two. A cover
/// with see-through parts shows the window through them, which only the
/// black darkens, so it keeps its own tint and the black over it. Without
/// art the black lies over the bare window.
fn backdrop_layers(art: Option<bool>) -> (Option<[u8; 2]>, Option<[u8; 2]>) {
    let black = BACKDROP_LIGHT.map(|light| (255.0 * (1.0 - light)).round() as u8);
    match art {
        Some(true) => {
            let tint = |light: f32| (f32::from(BACKDROP_ART) * light).round() as u8;
            (Some(BACKDROP_LIGHT.map(tint)), None)
        }
        Some(false) => (Some([BACKDROP_ART; 2]), Some(black)),
        None => (None, Some(black)),
    }
}

/// `texture` over `rect`, cut to `uv` and tinted from `top` down to `bottom`.
fn shaded_image(
    texture: egui::TextureId,
    rect: Rect,
    uv: Rect,
    [top, bottom]: [Color32; 2],
) -> egui::Shape {
    let mut mesh = egui::Mesh::with_texture(texture);
    for (pos, uv, color) in [
        (rect.left_top(), uv.left_top(), top),
        (rect.right_top(), uv.right_top(), top),
        (rect.right_bottom(), uv.right_bottom(), bottom),
        (rect.left_bottom(), uv.left_bottom(), bottom),
    ] {
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    egui::Shape::mesh(mesh)
}

pub(super) fn cover_uv(view: egui::Vec2, image: egui::Vec2) -> Rect {
    let ratio = (view.x / view.y.max(1.0)) / (image.x / image.y.max(1.0));
    let size = if ratio > 1.0 {
        vec2(1.0, 1.0 / ratio)
    } else {
        vec2(ratio, 1.0)
    };
    Rect::from_center_size(pos2(0.5, 0.5), size)
}

fn fullscreen_header(app: &mut App, ui: &mut egui::Ui) {
    let palette = fs_palette(ui);
    ui.horizontal(|ui| {
        theme::text(
            ui,
            gettext(app.locale, "Lyrics"),
            theme::bold(18.0),
            palette.text,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::icon_button(
                ui,
                Icon::Shrink,
                18.0,
                palette.text,
                palette.text,
                &gettext(app.locale, "Leave full screen (Esc)"),
            )
            .clicked()
            {
                app.actions.push(Action::SetLyricsFullscreen(false));
            }
            let art_only = !app.fullscreen_options().lyrics;
            let tip = if art_only {
                gettext(app.locale, "Show lyrics (L)")
            } else {
                gettext(app.locale, "Hide lyrics (L)")
            };
            let color = if art_only {
                palette.secondary
            } else {
                palette.text
            };
            if app.settings.extensions.fullscreen
                && theme::icon_button(ui, Icon::Mic, 18.0, color, palette.text, &tip).clicked()
            {
                app.actions.push(Action::ToggleFullscreenArtOnly);
            }
            if art_only {
                return;
            }
            let loaded = matches!(&app.lyrics, Loadable::Loaded(Some(_)));
            if loaded
                && !app.lyrics_following
                && theme::pill_button(
                    ui,
                    &palette,
                    &pgettext(app.locale, "lyrics", "Follow"),
                    false,
                )
                .clicked()
            {
                app.actions.push(Action::FollowLyrics);
            }
        });
    });
}

fn track_heading(app: &mut App, ui: &mut egui::Ui) {
    if let Some(now) = app.now_playing() {
        ui.horizontal(|ui| {
            let size = 52.0;
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            widgets::playing_cover(
                ui,
                &fs_palette(ui),
                app.backend.art(),
                "lyrics-heading",
                app.small_art(&now, size),
                rect,
                4.0,
            );
            let art = now.art_url.is_some() || now.art_small.is_some();
            cover_opens_immersive(app, ui, rect, art);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&now.title)
                            .font(theme::semibold(22.0))
                            .color(ink(ui, 255)),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&now.subtitle)
                            .font(theme::regular(13.0))
                            .color(ink(ui, 235)),
                    )
                    .truncate(),
                );
            });
        });
    }
}

fn fullscreen_contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = fs_palette(ui);
    let Some(now) = app.now_playing() else {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Mic,
            &gettext(app.locale, "Nothing playing"),
            &gettext(app.locale, "Play a song to see its lyrics."),
        );
        return;
    };
    let lyrics = match &app.lyrics {
        Loadable::NotLoaded | Loadable::Loading => {
            widgets::loading_row(ui, &palette, app.locale);
            return;
        }
        Loadable::Failed(error) => {
            let message = gettext(
                app.locale,
                // Translators: Keep {error} unchanged. It is the original failure detail.
                "Couldn't fetch the lyrics: {error}",
            )
            .replace("{error}", error);
            ui.add_space(8.0);
            theme::text(ui, message, theme::regular(13.0), palette.text);
            ui.add_space(8.0);
            if theme::pill_button(ui, &palette, &gettext(app.locale, "Try again"), false).clicked()
            {
                app.actions.push(Action::RetryLyrics);
            }
            return;
        }
        Loadable::Loaded(None) => {
            widgets::empty_state(
                ui,
                &palette,
                Icon::Mic,
                &gettext(app.locale, "No lyrics"),
                &gettext(app.locale, "No lyrics found for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) if lyrics.instrumental => {
            widgets::empty_state(
                ui,
                &palette,
                Icon::Music,
                &gettext(app.locale, "Instrumental"),
                &gettext(app.locale, "No timed lyrics for this track."),
            );
            return;
        }
        Loadable::Loaded(Some(lyrics)) => lyrics.clone(),
    };

    let active = lyrics.active_line(now.position_ms);
    // A Follow click resets the remembered line after drawing. Other frames
    // record the shown line before any line-click action restores following.
    if !app
        .actions
        .iter()
        .any(|action| matches!(action, Action::FollowLyrics))
    {
        app.actions.push(Action::LyricsLineShown(active));
    }
    let viewport = ui.available_rect_before_wrap();
    let manual_scroll = ui.rect_contains_pointer(viewport)
        && ui.input(|input| {
            input.smooth_scroll_delta.y != 0.0
                || (input.pointer.primary_down() && input.pointer.delta().y != 0.0)
        });
    let following = app.lyrics_following && !manual_scroll;
    let follow = following && app.lyrics_line_shown != Some(active);
    let animation = crate::motion::scroll(ui.ctx(), 0.45);
    let size = (ui.available_width() * 0.046).clamp(28.0, 42.0);
    // The line being sung takes the theme's accent, though the view is
    // always dark, and grows; each line wraps
    // for its full size all along, so growing can't rewrap its words.
    // A line takes 300 ms to light up or fade.
    // A moving picture asks more of the quiet lines than a still one.
    let quiet = palette
        .text
        .gamma_multiply(if app.milkdrop_behind_lyrics() {
            0.62
        } else {
            0.42
        });
    ui.spacing_mut().scroll.fade.strength = 0.0;
    egui::ScrollArea::vertical()
        .id_salt(("fullscreen-lyrics-scroll", &now.uri))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Before the first line there is nothing to highlight, so the
            // panel sits at the top rather than wherever it was left.
            if follow && lyrics.synced && active.is_none() {
                let top = ui.cursor().min;
                ui.scroll_to_rect_animation(
                    egui::Rect::from_min_size(top, egui::vec2(1.0, 1.0)),
                    Some(Align::Min),
                    animation,
                );
            }
            // Room for the first line to sit where a sung line sits.
            let padding = if lyrics.synced {
                (viewport.height() * SUNG_LINE_AT - size).max(12.0)
            } else {
                12.0
            };
            ui.add_space(padding);
            // Where the line being sung and the last line end, for the room
            // the last line needs below it.
            let mut sung_center = None;
            let mut sung_height = 0.0;
            let mut last_bottom = 0.0;
            for (index, line) in lyrics.lines.iter().enumerate() {
                let is_active = active == Some(index);
                let lit = ui.ctx().animate_bool_with_time(
                    egui::Id::unique("lyric-line").with(("fullscreen", &now.uri, index)),
                    is_active,
                    crate::motion::seconds(ui.ctx(), 0.3),
                );
                let color = if lyrics.synced {
                    blend(quiet, app.palette.accent, lit)
                } else {
                    palette.text
                };
                let grown = if lyrics.synced {
                    1.0 + (SUNG_LINE_GROWTH - 1.0) * lit
                } else {
                    1.0
                };
                // On its way between quiet and sung, a line is the nearer
                // size's letters scaled, never a size of its own.
                let (drawn, scale) = drawn_from(grown);
                let wrap = ui.available_width() / SUNG_LINE_GROWTH * drawn;
                let font = theme::bold(size * drawn);
                // A timed line with no words is the band playing on.
                let text = if line.text.is_empty() && lyrics.synced {
                    "\u{266a}"
                } else {
                    line.text.as_str()
                };
                // Untimed words have nowhere to jump to, but a click on them
                // is still on a line, so it must not reach the backdrop.
                let sense = Sense::click();
                let galley = aligned_line(ui, text, font, color, wrap);
                let galley = scaled(galley, scale);
                let center = ui.cursor().top() + galley.size().y * 0.5;
                let edge = ((center - viewport.top()).min(viewport.bottom() - center)
                    / (size * 2.0))
                    .clamp(0.0, 1.0);
                let response = ui
                    .scope(|ui| {
                        ui.multiply_opacity(edge * edge * (3.0 - 2.0 * edge));
                        ui.add(egui::Label::new(galley).sense(sense))
                    })
                    .inner;
                let rect = response.rect;
                if is_active {
                    sung_center = Some(rect.center().y);
                    sung_height = rect.height();
                }
                last_bottom = rect.bottom();
                if lyrics.synced
                    && response.clicked()
                    && let Some(at_ms) = line.at_ms
                {
                    app.actions.push(Action::Seek(at_ms));
                    app.actions.push(Action::FollowLyrics);
                }
                if is_active && follow {
                    show_sung_line(ui, rect, Some(animation));
                }
                ui.add_space(FULLSCREEN_LINE_GAP);
            }
            // Words without timing can only be followed by the clock: sit
            // at the part of the text the song is probably at.
            if following && !lyrics.synced && now.duration_ms > 0 {
                let fraction =
                    (f64::from(now.position_ms) / f64::from(now.duration_ms)).clamp(0.0, 1.0);
                let content = ui.min_rect();
                let y = content.top() + content.height() * fraction as f32;
                ui.scroll_to_rect_animation(
                    egui::Rect::from_min_max(
                        egui::pos2(content.left(), y),
                        egui::pos2(content.right(), y + 1.0),
                    ),
                    Some(Align::Center),
                    animation,
                );
            }
            // Room for the last line to rise to where a sung line sits, only
            // as far as the line being sung still has to rise.
            ui.add_space(end_room(
                viewport.height(),
                lyrics.synced,
                sung_height,
                content_below_sung_line(sung_center, last_bottom, FULLSCREEN_LINE_GAP),
            ));
        });
    // Scrolling by hand means the reader wants to look elsewhere; the
    // Follow button in the header picks the song back up.
    if manual_scroll && app.lyrics_following {
        app.actions.push(Action::PauseLyricsFollow);
    }
    if now.playing
        && lyrics.synced
        && let Some(next) = lyrics
            .lines
            .iter()
            .filter_map(|line| line.at_ms)
            .find(|at| *at > now.position_ms)
    {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(u64::from(
                next - now.position_ms,
            )));
    }
}

#[cfg(test)]
mod tests {
    use super::{fullscreen_content_width, preferred_backdrop_art};

    /// The room past the last line is only what the centre of the line being
    /// sung still needs to reach its place: none when the lines below already
    /// fill the view, and more as they run out.
    #[test]
    fn room_after_the_sung_line_is_only_what_it_still_needs() {
        let h = 1000.0;
        assert_eq!(super::room_after_sung_line(h, 100.0, None), 0.0);
        assert_eq!(super::room_after_sung_line(h, 100.0, Some(5000.0)), 0.0);
        // From a centre 400 to a last bottom 900, plus the 27 gap, the
        // room left under a 100-tall row is 273.
        let below = super::content_below_sung_line(Some(400.0), 900.0, 27.0);
        assert_eq!(below, Some(527.0));
        assert_eq!(super::room_after_sung_line(h, 100.0, below), 273.0);
    }

    /// A row too tall for the follow position to let it rise is clamped to
    /// the top, so its room is measured from there rather than 20% down.
    #[test]
    fn a_tall_sung_row_does_not_need_room_above_its_clamped_follow() {
        let h = 1000.0;
        // A 600-tall final row: above clamps to zero, so only the 300 below
        // its centre and the 27 gap need room.
        let below = super::content_below_sung_line(Some(300.0), 600.0, 27.0);
        assert_eq!(super::above_sung_line(h, 600.0), 0.0);
        assert_eq!(below, Some(327.0));
        assert_eq!(super::room_after_sung_line(h, 600.0, below), 373.0);
        // A short row still rises to SUNG_LINE_AT.
        assert_eq!(super::above_sung_line(h, 100.0), 150.0);
    }

    /// Words without timing have no sung line to raise, so both views keep a
    /// small floor at the end instead of 80% of the view.
    #[test]
    fn untimed_lyrics_leave_only_the_small_end_floor() {
        let h = 1000.0;
        assert_eq!(super::end_room(h, false, 0.0, None), 60.0);
        assert_eq!(super::end_room(h, false, 0.0, Some(900.0)), 60.0);
        assert_ne!(
            super::end_room(h, false, 0.0, None),
            h * (1.0 - super::SUNG_LINE_AT)
        );
        // The timed path still returns what the sung line needs.
        assert_eq!(super::end_room(h, true, 100.0, Some(527.0)), 273.0);
    }

    /// A line growing into the sung line is laid out at one of two sizes all
    /// the way, and scaled to the rest, so the font atlas is asked for two
    /// sizes however long the songs go on.
    #[test]
    fn a_growing_line_is_drawn_from_the_quiet_or_the_sung_letters() {
        let sung = super::SUNG_LINE_GROWTH;
        for step in 0..=300 {
            let grown = 1.0 + (sung - 1.0) * step as f32 / 300.0;
            let (drawn, scale) = super::drawn_from(grown);
            assert!(drawn == 1.0 || drawn == sung, "step {step}");
            assert!((drawn * scale - grown).abs() < 1e-6, "step {step}");
        }
        // At rest a line is its letters as they were drawn.
        assert_eq!(super::drawn_from(1.0), (1.0, 1.0));
        assert_eq!(super::drawn_from(sung), (sung, 1.0));
    }

    /// A lyric line laid out at `size` points.
    fn line(ui: &egui::Ui, size: f32) -> std::sync::Arc<egui::Galley> {
        line_of(ui, "Words of a song", size)
    }

    /// `text` as a lyric line laid out at `size` points.
    fn line_of(ui: &egui::Ui, text: &str, size: f32) -> std::sync::Arc<egui::Galley> {
        crate::bidi::layout(
            ui.painter(),
            text,
            crate::theme::bold(size),
            egui::Color32::WHITE,
            f32::INFINITY,
            usize::MAX,
            None,
        )
    }

    /// What the font atlas holds after a pass that draws `pass`.
    fn atlas_after(ctx: &egui::Context, pass: impl Fn(&egui::Ui)) -> egui::ColorImage {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| pass(ui));
        output.textures_delta.clear();
        ctx.fonts(|fonts| fonts.image())
    }

    /// A scaled line takes the room of its size and is made of the letters
    /// already in the font atlas, where a line laid out at a size of its own
    /// adds its letters to it.
    #[test]
    fn a_scaled_line_adds_no_letters_to_the_font_atlas() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        // Fonts set on a context take effect from its next pass.
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let before = atlas_after(&ctx, |ui| {
            let _galley = line(ui, 30.0);
        });
        let after = atlas_after(&ctx, |ui| {
            let size = line(ui, 30.0).size();
            for step in 1..=20 {
                let scale = 1.0 + 0.15 * step as f32 / 20.0;
                let grown = super::scaled(line(ui, 30.0), scale).size();
                assert!((grown.x - size.x * scale).abs() < 0.01, "step {step}");
                assert!((grown.y - size.y * scale).abs() < 0.01, "step {step}");
            }
        });
        assert!(before == after, "a scaled line added letters");
        let resized = atlas_after(&ctx, |ui| {
            let _galley = line(ui, 31.5);
        });
        assert!(after != resized, "a size of its own adds its letters");
    }

    /// Whether every letter `galley` draws has its middle inside the span
    /// its glyph says it takes.
    fn letters_in_place(galley: &egui::Galley) -> bool {
        galley.rows.iter().all(|placed| {
            let row = &placed.row;
            row.glyphs.iter().all(|glyph| {
                if glyph.uv_rect.is_nothing() {
                    return true;
                }
                let first = glyph.first_vertex as usize;
                let quad = &row.visuals.mesh.vertices[first..first + 4];
                let middle = quad.iter().map(|vertex| vertex.pos.x).sum::<f32>() / 4.0;
                (glyph.pos.x..=glyph.max_x()).contains(&middle)
            })
        })
    }

    /// A scaled line's glyphs say where its letters now are. An emoji's
    /// picture is painted from its glyph, so on a growing line it would
    /// otherwise stay where the emoji was laid out, off its place by more
    /// the further along the line it is.
    #[test]
    fn a_scaled_line_keeps_each_glyph_under_its_letter() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        // Fonts set on a context take effect from its next pass.
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let text = "Words of a song that goes on \u{1F600} and on";
            let laid_out = line_of(ui, text, 30.0);
            assert!(letters_in_place(&laid_out), "as laid out");
            for scale in [0.935, 1.05, 1.075] {
                let scaled = super::scaled(laid_out.clone(), scale);
                assert!(letters_in_place(&scaled), "scaled by {scale}");
            }
        });
        output.textures_delta.clear();
    }

    /// The backdrop is one layer as dark as the three it was: the art at 180
    /// of 255, under black at 120, under a gradient to black that reached 95
    /// at the bottom. Without art the same black lies over the bare window.
    #[test]
    fn the_backdrop_is_one_layer_as_dark_as_the_three_it_was() {
        let veiled = 1.0 - 120.0 / 255.0;
        let shaded = veiled * (1.0 - 95.0 / 255.0);
        let (tint, veil) = super::backdrop_layers(Some(true));
        let art = |light: f32| (180.0 * light).round() as u8;
        assert_eq!(tint, Some([art(veiled), art(shaded)]));
        assert_eq!(tint, Some([95, 60]));
        assert_eq!(veil, None, "art that fills its picture needs no black");
        assert_eq!(super::backdrop_layers(None), (None, Some([120, 170])));
    }

    /// A cover with see-through parts shows the window through them, and
    /// only black over the whole view darkens that. So it is the art at 180
    /// under the two blacks as one, which leaves the art as dark as before.
    #[test]
    fn a_see_through_cover_keeps_the_black_over_it() {
        let (tint, veil) = super::backdrop_layers(Some(false));
        assert_eq!(tint, Some([180, 180]));
        assert_eq!(veil, Some([120, 170]));
        let under = |veil: u8| (180.0 * (1.0 - f32::from(veil) / 255.0)).round() as u8;
        let (whole, _) = super::backdrop_layers(Some(true));
        assert_eq!(whole, Some([under(120), under(170)]));
    }

    #[test]
    fn fullscreen_backdrop_prefers_small_art_with_large_art_as_fallback() {
        let small = "small".to_string();
        let large = "large".to_string();
        assert_eq!(
            preferred_backdrop_art(Some(small.clone()), Some(large.clone())),
            Some(small)
        );
        assert_eq!(
            preferred_backdrop_art(None, Some(large.clone())),
            Some(large)
        );
        assert_eq!(preferred_backdrop_art(None, None), None);
    }

    #[test]
    fn fullscreen_content_width_never_inverts_a_narrow_viewport() {
        for viewport_width in [0.0, 24.0, 47.0, 48.0, 64.0, 760.0, 2_000.0] {
            let width = fullscreen_content_width(viewport_width);
            assert!(width >= 0.0);
            assert!(width <= (viewport_width - 48.0).max(0.0));
        }
        assert_eq!(fullscreen_content_width(47.0), 0.0);
        assert_eq!(fullscreen_content_width(2_000.0), 960.0);
    }

    /// A white picture ends up as dark as the dimmed art, and full white
    /// words on it above WCAG's 7:1.
    #[test]
    fn white_is_dimmed_until_the_words_read_on_it() {
        let dim = super::backdrop_dim(1.0);
        let linear = |value: f32| ((value + 0.055) / 1.055).powf(2.4);
        let contrast = 1.05 / (linear(dim) + 0.05);
        assert!(contrast >= 7.0, "{contrast}");
    }

    #[test]
    fn a_dark_picture_is_dimmed_less_but_never_left_alone() {
        assert!(super::backdrop_dim(0.1) > super::backdrop_dim(1.0));
        assert!(super::backdrop_dim(0.0) <= 0.32);
    }
}
