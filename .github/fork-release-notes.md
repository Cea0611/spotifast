Unofficial build of [Spotifast](https://github.com/crmne/spotifast) 0.18.0 with three extensions and one theme ported from Spicetify. Not made or supported by Spotifast's maintainer: report problems here, not upstream.

## Extensions

Turn each one on or off, and fold out its options, in **Settings → Extensions**.

- **Volume percentage** (after jeroentvb's extension): the volume in percent beside the slider. Click it to type an exact value.
- **Volume profiles** (after notPlancha's extension): three saved volumes beside the volume button. Click to set one, right-click to save the current volume; their percentages are also set in Settings.
- **Full Screen** (after daksh2k's extension): press **F**. **L** hides or shows the lyrics. Options: lyrics alignment, player controls, progress bar, album and year, up next card, clock, TV-like view without the player bar, album art, artist picture or colour backgrounds with blur, brightness and animation, song change animation and inverted colours.
- **Dynamic theme** (after JulienMaille's Default Dynamic theme, MIT): off by default. The playing cover's colour becomes the accent, and the cover, blurred, sits behind the whole window. Options: accent on or off, text and cards in the cover's colour, background on or off, its strength and blur, and a slow animation (redraws the window 30 times a second, so it costs some CPU).

## Download

- **Windows (x64):** `spotifast-extensions-windows-x64.zip`. Unzip and run `spotifast.exe`. It is not signed, so Windows SmartScreen may warn: **More info → Run anyway**.
- **Linux (x64):** `spotifast-extensions-linux-x64.tar.gz`. Needs ALSA, PipeWire, Wayland/X11 and OpenGL libraries, as Spotifast's own packages do.

Setup is the same as Spotifast's: see [Getting started](https://spotifast.rocks/getting-started/). Playback needs Spotify Premium.

## Updates

This build offers official Spotifast updates but never installs them on its own, because an official release would replace it and remove the extensions.
