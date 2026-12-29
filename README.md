# Lyra

Animated lyrics over your Windows desktop, in time with what Spotify or Apple Music is playing. Words pop in letter by letter, icons appear beside them, a light runs around the edge of the screen, and every click still lands on the window underneath.

Written in Rust. One `.exe`, nothing to install, nothing to sign in to.

![The Butter style](docs/butter.gif)

| | |
|---|---|
| ![Over a window on the desktop](docs/overlay.jpg) | ![The stage](docs/stage.jpg) |
| ![Now playing](docs/window.jpg) | ![Styles](docs/styles.jpg) |

![Five of the styles: Marquee, Stretch, Echo, Cylinder and Reveal](docs/portfolio.gif)

## Run it

1. Download `Lyra.exe` from the [latest release](https://github.com/TomWick69/lyra/releases/latest). Windows 10 (1903 or later) or 11, 64-bit.
2. Open it. Windows SmartScreen warns about any program that is not signed; choose **More info → Run anyway**.
3. Play something. Lyrics appear by themselves.

Closing the window leaves Lyra running by the clock. Turn it on and off with the switch in the window, the tray icon, or `Ctrl + Alt + L` from anywhere.

| Shortcut | |
|---|---|
| `Ctrl + Alt + L` | Lyra on or off |
| `Ctrl + Alt + G` | Edge light on or off |
| `Ctrl + Alt + K` | Open or close the stage |
| `Ctrl + Alt + .` / `,` | Next, previous style |
| `Ctrl + Alt + ]` / `[` | Lyrics later, earlier |

All of them can be changed in Settings.

## What it does

- **Players.** Follows Spotify, Apple Music, and other players that use the Windows media controls. Browsers are off until you turn them on. Play, pause, skip, seek, shuffle and repeat work from Lyra's window.
- **28 styles.** Kinetic: Butter, Ship, Fisheye, Visual, Fisheye Visual, Wall, Slot Machine, Silk. Portfolio, after the type on award-winning designers' sites: Marquee, Stretch, Echo, Cylinder, Reveal. Scenes: Codestyle, Codestyle Visual, Branches, Web, Constellation. Magnetic: Record, Magnetic Rose (both part around your pointer). Phone: Messages, Money, Map, Notifications. Only in Lyra: Karaoke, Neon, Solo, Caption.
- **Another style after each song.** Put styles in a list and they take turns, song by song, round and round; or let chance pick one, from your list or from them all.
- **Movement with a hand in it.** No two words come and go quite alike, and some leave a little askew. Where the camera moves, it is held rather than bolted down, and words that stay up long stop standing quite still. A slider for each sets how much.
- **Colour.** Words and light take the colour the album cover is remembered by, song by song; or choose your own.
- **Type.** Eight typefaces, or any font installed on the computer. Size, position, shadow, glow, opacity, icons and motion blur.
- **Edge light.** Flow, music sync (listens to the beat of what is playing) or idle. The cover's colour, that of the words, one of your own or a gradient; thickness, glow, brightness and speed. It passes behind the taskbar, or over it, or keeps clear of it.
- **Stage.** A full-screen scene like a lock screen: a clock with six faces, the date, what is playing, the light and the lyrics. Behind them the album art, its colours, a picture of your own or plain black, with blur, opacity and darkness to taste. It can also run as the screen saver, and can lock Windows when it closes.
- **Displays.** Lyrics and light each have a switch per display. Both step aside for full-screen games and films, and while music is paused.
- **Timing.** Shift lyrics earlier or later for one song or for all of them.
- **Your own lyrics.** Drop an `.lrc` or `.ttml` file on the window, or keep files in the lyrics folder. If the wrong lyrics turn up, search and pick others.
- **Demo.** A built-in song, so every style can be watched with no player open.

## Good to know

- **The real lock screen.** Windows does not let apps draw on it. The stage and the screen saver take its place; neither guards the computer.
- **Word timing.** Lyrics come from [LRCLIB](https://lrclib.net) and NetEase Cloud Music. Both time every word of many songs; for the others, Lyra estimates the words from their lines. It compares the versions it finds, so lyrics that were timed to another cut of the song are moved into place. NetEase has no public API, so that source may stop working; it can be turned off in Settings.
- **Privacy.** The title, artist and length of a song are sent to those two sites to find its lyrics. Music sync turns sound into one loudness number and keeps none of it. There is no account and no telemetry.
- **Files.** Settings, saved lyrics and your own lyrics are in `%APPDATA%\Lyra`.

## Build it

```
cargo build --release -p lyra-app
```

on Windows with the Rust toolchain; the result is `target/release/Lyra.exe`. `tools/check/cross.sh` builds it on Linux.

| | |
|---|---|
| `crates/lyra-core` | Lyrics formats, matching, word timing, clock, colours, settings. No pixels. |
| `crates/lyra-engine` | Type, animation and the GPU renderer. Every style is a function of the song's time. |
| `crates/lyra-app` | The Windows app: players, lyric sites, overlays, stage, tray, window. |
| `tools/check` | Drives the real program on Windows with a stand-in player; CI runs it on every push. |

To look at a style without Windows:

```
cargo run -p lyra-engine --example preview -- butter out 6 10 24
```

## Credits

The idea and the names of most styles come from [Verci](https://www.verci.xyz/), whose edge light app is [Lumn](https://www.trylumn.xyz/). Lyra is an independent project with its own code, not connected to either.

The Portfolio styles are Lyra's own takes on ideas from kinetic type on the web: Marquee on [Dennis Snellenberg](https://www.awwwards.com/dennissnellenberg/)'s rolling name, Stretch on [Mat Voyce](https://www.awwwards.com/case-study-mat-voyce-designing-a-digital-home-for-a-kinetic-creative.html)'s elastic letters, Reveal on the portfolios of [Aristide Benoist](https://www.awwwards.com/aristide-benoist-portfolio-2021-wins-site-of-the-month-june-2021.html) and [Thibaud Allie](https://www.awwwards.com/sites/thibaud-allie-folio-19), Echo on [Domagoj Štrok](https://dribbble.com/shots/16175082-Kinetic-Typography)'s repeated type, and Cylinder on Kiel Mutschelknaus's [Space Type Generator](https://www.eyemagazine.com/feature/article/space-type-generator).

Icons are [Phosphor](https://phosphoricons.com) (MIT). The typefaces are under the SIL Open Font License. Both licences are in `assets/licenses`.
