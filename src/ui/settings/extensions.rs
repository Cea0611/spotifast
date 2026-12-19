//! Settings for the extensions ported from Spicetify: each one switched on
//! or off, with its options folded away under it.

use crate::app::App;
use crate::i18n::gettext;
use crate::settings::{
    DynamicThemeSettings, FullscreenAlbum, FullscreenAlign, FullscreenBackground, FullscreenInvert,
    FullscreenSettings, FullscreenUpNext,
};
use crate::theme::Palette;

use super::{RowText, section, section_matches, setting_slider, widgets};

/// The Extensions section. Returns whether it showed and whether anything
/// in it changed.
pub(super) fn show(
    app: &mut App,
    ui: &mut egui::Ui,
    palette: &Palette,
    needle: &str,
) -> (bool, bool) {
    let locale = app.locale;
    let title = gettext(locale, "Extensions");
    let percent = gettext(locale, "Volume percentage");
    let profiles = gettext(locale, "Volume profiles");
    let fullscreen = gettext(locale, "Full Screen");
    let dynamic = gettext(locale, "Dynamic theme");
    let rows = [
        RowText::new(
            percent.clone(),
            gettext(
                locale,
                "The volume in percent beside the volume bar; click it to type an exact value. From jeroentvb's Spicetify extension.",
            ),
        ),
        RowText::new(
            profiles.clone(),
            gettext(
                locale,
                "Three saved volumes beside the volume button: click to set one, right-click to save the current volume. From notPlancha's Spicetify extension.",
            ),
        ),
        RowText::new(
            fullscreen.clone(),
            gettext(
                locale,
                "A richer full screen (F): background, clock, up next, controls and more. From daksh2k's Spicetify extension.",
            ),
        ),
        RowText::new(
            dynamic.clone(),
            gettext(
                locale,
                "The playing cover's colour as the accent, and the cover blurred behind the window. Light or dark follows Appearance. From JulienMaille's Default Dynamic theme for Spicetify (MIT).",
            ),
        ),
    ];
    if !section_matches(needle, &title, &rows) {
        return (false, false);
    }
    let mut changed = false;
    section(ui, palette, &title, |ui| {
        let extensions = &mut app.settings.extensions;
        widgets::setting_row(ui, palette, &rows[0].title, &rows[0].description, |ui| {
            changed |=
                widgets::switch(ui, palette, &percent, &mut extensions.volume_percent).changed();
        });
        widgets::setting_row(ui, palette, &rows[1].title, &rows[1].description, |ui| {
            changed |=
                widgets::switch(ui, palette, &profiles, &mut extensions.volume_profiles).changed();
        });
        if extensions.volume_profiles {
            options(
                ui,
                "ext-volume-profiles",
                &gettext(locale, "Options"),
                |ui| {
                    let names = [
                        gettext(locale, "Quiet button"),
                        gettext(locale, "Middle button"),
                        gettext(locale, "Loud button"),
                    ];
                    for (index, name) in names.iter().enumerate() {
                        widgets::setting_row(
                            ui,
                            palette,
                            name,
                            &gettext(locale, "The volume this button sets, in percent."),
                            |ui| {
                                let value = &mut app.settings.volume_profiles[index];
                                changed |= setting_slider(
                                    ui,
                                    palette,
                                    value,
                                    0..=100,
                                    |slider| slider,
                                    |value| value.suffix("%"),
                                )
                                .changed();
                            },
                        );
                    }
                },
            );
        }
        let extensions = &mut app.settings.extensions;
        widgets::setting_row(ui, palette, &rows[2].title, &rows[2].description, |ui| {
            changed |=
                widgets::switch(ui, palette, &fullscreen, &mut extensions.fullscreen).changed();
        });
        if extensions.fullscreen {
            options(ui, "ext-fullscreen", &gettext(locale, "Options"), |ui| {
                changed |= fullscreen_options(app, ui, palette);
            });
        }
        let extensions = &mut app.settings.extensions;
        widgets::setting_row(ui, palette, &rows[3].title, &rows[3].description, |ui| {
            changed |=
                widgets::switch(ui, palette, &dynamic, &mut extensions.dynamic_theme).changed();
        });
        if extensions.dynamic_theme {
            options(ui, "ext-dynamic-theme", &gettext(locale, "Options"), |ui| {
                changed |= dynamic_options(app, ui, palette);
            });
        }
    });
    (true, changed)
}

/// Options folded under an extension, closed until opened.
fn options(ui: &mut egui::Ui, id: &str, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::CollapsingHeader::new(label)
        .id_salt(id)
        .default_open(false)
        .show(ui, add);
    ui.add_space(6.0);
}

/// A row with a switch for `on`.
fn switch_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    description: &str,
    on: &mut bool,
) -> bool {
    let mut changed = false;
    widgets::setting_row(ui, palette, title, description, |ui| {
        changed = widgets::switch(ui, palette, title, on).changed();
    });
    changed
}

/// A row with a drop-down of `choices` for `value`.
fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    description: &str,
    value: &mut T,
    choices: &[(T, String)],
) -> bool {
    let mut changed = false;
    widgets::setting_row(ui, palette, title, description, |ui| {
        let selected = choices
            .iter()
            .find(|(choice, _)| choice == value)
            .map(|(_, label)| label.clone())
            .unwrap_or_default();
        egui::ComboBox::from_id_salt(("ext-choice", title))
            .selected_text(selected)
            .width(180.0_f32.min(ui.available_width()))
            .show_ui(ui, |ui| {
                for (choice, label) in choices {
                    if ui.selectable_label(value == choice, label).clicked() && value != choice {
                        *value = *choice;
                        changed = true;
                    }
                }
            });
    });
    changed
}

fn fullscreen_options(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let locale = app.locale;
    let t = |text: &'static str| gettext(locale, text).to_string();
    let options: &mut FullscreenSettings = &mut app.settings.fullscreen;
    let mut changed = false;

    changed |= switch_row(
        ui,
        palette,
        &t("Lyrics"),
        &t("Show the lyrics beside the cover. L switches them in full screen."),
        &mut options.lyrics,
    );
    changed |= switch_row(
        ui,
        palette,
        &t("Auto hide lyrics"),
        &t("Without lyrics for a song, show the cover alone, with no note saying so."),
        &mut options.auto_hide_lyrics,
    );
    changed |= choice_row(
        ui,
        palette,
        &t("Lyrics alignment"),
        &t("Where the lyrics sit in their column."),
        &mut options.lyrics_align,
        &[
            (FullscreenAlign::Left, t("Left")),
            (FullscreenAlign::Center, t("Center")),
            (FullscreenAlign::Right, t("Right")),
        ],
    );
    changed |= switch_row(
        ui,
        palette,
        &t("Player controls"),
        &t("Shuffle, previous, play, next and repeat under the song."),
        &mut options.player_controls,
    );
    changed |= switch_row(
        ui,
        palette,
        &t("Progress bar"),
        &t("A progress bar under the song, to see and change where it is."),
        &mut options.progress_bar,
    );
    changed |= switch_row(
        ui,
        palette,
        &t("Show remaining time"),
        &t("At the end of the progress bar, show how long is left instead of the length."),
        &mut options.remaining_time,
    );
    changed |= choice_row(
        ui,
        palette,
        &t("Show album"),
        &t("The album under the artists, with the year it came out if you like."),
        &mut options.show_album,
        &[
            (FullscreenAlbum::Never, t("Never")),
            (FullscreenAlbum::Always, t("Always")),
            (FullscreenAlbum::WithYear, t("With release year")),
        ],
    );
    changed |= switch_row(
        ui,
        palette,
        &t("Show all artists"),
        &t("Every artist of the song, or only the first."),
        &mut options.show_all_artists,
    );
    changed |= switch_row(
        ui,
        palette,
        &t("Trim title"),
        &t("Leave \"(Remastered)\", \"- Live\" and the like out of titles."),
        &mut options.trim_title,
    );
    changed |= choice_row(
        ui,
        palette,
        &t("Up next"),
        &t("The next song's card in the top right corner."),
        &mut options.up_next,
        &[
            (FullscreenUpNext::Never, t("Never")),
            (FullscreenUpNext::Always, t("Always")),
            (FullscreenUpNext::Smart, t("Near the end of the song")),
        ],
    );
    if options.up_next == FullscreenUpNext::Smart {
        widgets::setting_row(
            ui,
            palette,
            &t("Up next time to show"),
            &t("How many seconds before the end the card appears."),
            |ui| {
                changed |= setting_slider(
                    ui,
                    palette,
                    &mut options.up_next_seconds,
                    5..=120,
                    |slider| slider,
                    |value| value.suffix(" s"),
                )
                .changed();
            },
        );
    }
    changed |= switch_row(
        ui,
        palette,
        &t("Clock"),
        &t("The time at the top of the view."),
        &mut options.clock,
    );
    changed |= switch_row(
        ui,
        palette,
        &t("Hide player bar"),
        &t(
            "A TV-like view without the bar at the bottom. Turn on Player controls to keep control.",
        ),
        &mut options.hide_player_bar,
    );
    changed |= choice_row(
        ui,
        palette,
        &t("Background"),
        &t("What lies behind full screen."),
        &mut options.background,
        &[
            (FullscreenBackground::AlbumArt, t("Album art")),
            (FullscreenBackground::ArtistArt, t("Artist picture")),
            (FullscreenBackground::DynamicColor, t("Dynamic colour")),
            (FullscreenBackground::StaticColor, t("Static colour")),
        ],
    );
    if options.background == FullscreenBackground::StaticColor {
        widgets::setting_row(
            ui,
            palette,
            &t("Background colour"),
            &t("The colour behind full screen."),
            |ui| {
                changed |= ui
                    .color_edit_button_srgb(&mut options.static_color)
                    .changed();
            },
        );
    }
    let picture = matches!(
        options.background,
        FullscreenBackground::AlbumArt | FullscreenBackground::ArtistArt
    );
    if picture {
        widgets::setting_row(
            ui,
            palette,
            &t("Background blur"),
            &t("How much the picture behind is blurred. 0 keeps it sharp."),
            |ui| {
                let mut blur = options.background_blur.round() as u32;
                if setting_slider(
                    ui,
                    palette,
                    &mut blur,
                    0..=40,
                    |slider| slider,
                    |value| value,
                )
                .changed()
                {
                    options.background_blur = blur as f32;
                    changed = true;
                }
            },
        );
        changed |= switch_row(
            ui,
            palette,
            &t("Animated background"),
            &t(
                "The picture behind drifts and turns slowly. Redraws the window up to 30 times a second.",
            ),
            &mut options.animated_background,
        );
        if options.animated_background {
            widgets::setting_row(
                ui,
                palette,
                &t("Animation speed"),
                &t("How fast the background drifts."),
                |ui| {
                    let mut speed = (options.animation_speed * 100.0).round() as u32;
                    if setting_slider(
                        ui,
                        palette,
                        &mut speed,
                        5..=100,
                        |slider| slider,
                        |value| value.suffix("%"),
                    )
                    .changed()
                    {
                        options.animation_speed = speed as f32 / 100.0;
                        changed = true;
                    }
                },
            );
        }
        widgets::setting_row(
            ui,
            palette,
            &t("Background fade"),
            &t("Seconds a new song's background takes to fade in. 0 swaps it at once."),
            |ui| {
                changed |= setting_slider(
                    ui,
                    palette,
                    &mut options.background_fade,
                    0.0..=3.0,
                    |slider| slider.step_by(0.1),
                    |value| value.speed(0.05).suffix(" s").fixed_decimals(1),
                )
                .changed();
            },
        );
    }
    changed |= switch_row(
        ui,
        palette,
        &t("Song change animation"),
        &t("A new song's cover and words rise into place as they fade in."),
        &mut options.song_change_animation,
    );
    changed |= choice_row(
        ui,
        palette,
        &t("Invert colors"),
        &t("Dark words for a light background. Automatic looks at how light the background is."),
        &mut options.invert_colors,
        &[
            (FullscreenInvert::Never, t("Never")),
            (FullscreenInvert::Always, t("Always")),
            (FullscreenInvert::Auto, t("Automatic")),
        ],
    );
    widgets::setting_row(
        ui,
        palette,
        &t("Background brightness"),
        &t("How bright the background is, against Spotifast's own."),
        |ui| {
            let mut percent = (options.background_brightness * 100.0).round() as u32;
            if setting_slider(
                ui,
                palette,
                &mut percent,
                20..=200,
                |slider| slider,
                |value| value.suffix("%"),
            )
            .changed()
            {
                options.background_brightness = percent as f32 / 100.0;
                changed = true;
            }
        },
    );
    widgets::setting_row(
        ui,
        palette,
        &t("Reset"),
        &t("Put every Full Screen option back to its default."),
        |ui| {
            if ui.button(t("Reset")).clicked() {
                *options = FullscreenSettings::default();
                changed = true;
            }
        },
    );
    changed
}

fn dynamic_options(app: &mut App, ui: &mut egui::Ui, palette: &Palette) -> bool {
    let locale = app.locale;
    let t = |text: &'static str| gettext(locale, text).to_string();
    let options: &mut DynamicThemeSettings = &mut app.settings.dynamic_theme;
    let mut changed = false;

    changed |= switch_row(
        ui,
        palette,
        &t("Cover colour accent"),
        &t("Buttons, sliders, the progress bar and selections take the playing cover's colour."),
        &mut options.accent,
    );
    if options.accent {
        changed |= switch_row(
            ui,
            palette,
            &t("Coloured text"),
            &t("Titles, names and the cards take shades of the cover's colour too."),
            &mut options.colour_text,
        );
    }
    changed |= switch_row(
        ui,
        palette,
        &t("Cover background"),
        &t("The playing cover, blurred, behind the whole window."),
        &mut options.background,
    );
    if options.background {
        widgets::setting_row(
            ui,
            palette,
            &t("Background strength"),
            &t("How much of the cover shows through the panels."),
            |ui| {
                let mut percent = (options.background_strength * 100.0).round() as u32;
                if setting_slider(
                    ui,
                    palette,
                    &mut percent,
                    10..=100,
                    |slider| slider,
                    |value| value.suffix("%"),
                )
                .changed()
                {
                    options.background_strength = percent as f32 / 100.0;
                    changed = true;
                }
            },
        );
        widgets::setting_row(
            ui,
            palette,
            &t("Background blur"),
            &t("How much the picture behind is blurred. 0 keeps it sharp."),
            |ui| {
                let mut blur = options.background_blur.round() as u32;
                if setting_slider(
                    ui,
                    palette,
                    &mut blur,
                    0..=40,
                    |slider| slider,
                    |value| value,
                )
                .changed()
                {
                    options.background_blur = blur as f32;
                    changed = true;
                }
            },
        );
        changed |= switch_row(
            ui,
            palette,
            &t("Animated background"),
            &t(
                "The picture behind drifts and turns slowly. Redraws the window up to 30 times a second.",
            ),
            &mut options.animated,
        );
    }
    widgets::setting_row(
        ui,
        palette,
        &t("Reset"),
        &t("Put every Dynamic theme option back to its default."),
        |ui| {
            if ui.button(t("Reset")).clicked() {
                *options = DynamicThemeSettings::default();
                changed = true;
            }
        },
    );
    changed
}
