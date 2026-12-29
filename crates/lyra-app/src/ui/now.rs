//! What is playing, with its controls; or how to begin.

use super::*;
use crate::model::LyricState;
use crate::player::{Kind as Player, Repeat};
use lyra_core::Rgb;
use lyra_engine::canvas::RectLook;
use lyra_engine::ease::{lerp, smooth};

fn clock(t: f64) -> String {
    let t = t.max(0.0) as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    let r = ui.max_rect();
    if !cx.model.has_song() {
        return empty(ui, cx, r);
    }
    let ctx = ui.ctx().clone();
    let big = smooth(ctx.animate_bool_with_time(egui::Id::unique("big"), cx.mem.big_cover, 0.45));
    let words = smooth(ctx.animate_bool_with_time(egui::Id::unique("words"), cx.mem.words_here, 0.35));

    // The cover hangs from the top of the window and melts into its own colours.
    let side = (r.height() * 0.66).min(r.width() * 0.72);
    let full = r.width().max(r.height());
    let s = lerp(side, full, big);
    let cover = Rect::from_center_size(pos2(r.center().x, r.top() + lerp(side * 0.5, r.height() * 0.5, big)), vec2(s, s));
    let song = cx.model.song.clone();
    let mut look = cx.look();
    look.position = (0.5, 0.35);
    look.size = 1.0;
    look.shadow = 0.5;
    let moment = Moment {
        t: cx.model.lyric_time(cx.now) + 0.016,
        wall: cx.wall,
        beat: if cx.model.demo { crate::app::demo_beat(cx.model.position(cx.now)) } else { cx.model.beat.level() },
        clock: system::now().short(),
        ..Default::default()
    };
    let ppp = ctx.pixels_per_point();
    let has_cover = cx.model.cover.is_some();
    let wall = cx.wall;
    cx.scene(ui, r, |text, size| {
        let mut c = Canvas::new(text, size);
        Scenery::colours(0.5 - 0.2 * words, wall).draw(&mut c);
        if has_cover && words < 1.0 {
            let at = (cover.center() - r.min) * ppp;
            let fade = s * ppp * lerp(0.2, 0.0, big);
            let half = glam::Vec2::splat(s * ppp * 0.5);
            c.cover_part(glam::vec2(at.x, at.y), half, [0.0, 0.0, 1.0, 1.0], 0.0, 1.0 - words, glam::vec2(fade, fade * 1.5));
        }
        let mut quads = c.finish().quads;
        if words > 0.0 {
            quads.extend(Director::draw(text, &song, &look, &Moment { size: (size.x, size.y), ..moment }, words));
        }
        // Dark below, so the controls read on any cover.
        let mut c = Canvas::new(text, size);
        let deep = size.y * lerp(0.62, 0.72, big);
        let dark = Rgb(0.035, 0.028, 0.031);
        let shade = RectLook::fill(dark.a(0.0)).to(dark.a(0.93));
        c.rect(glam::vec2(size.x * 0.5, size.y - deep * 0.5), glam::vec2(size.x * 0.5 + 2.0, deep * 0.5), shade);
        quads.extend(c.finish().quads);
        quads
    });
    if !has_cover && words < 1.0 {
        let tint = TEXT.gamma_multiply(0.16 * (1.0 - words));
        cx.icons.paint(ui, "music-notes", pos2(r.center().x, r.top() + r.height() * 0.3), 96.0, tint);
    }

    // Press the cover to let it fill the page.
    let touch = Rect::from_min_max(r.min, pos2(r.right(), r.bottom() - 236.0));
    let resp = ui.interact(touch, ui.scope_id().with("cover"), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Expand the cover"));
    if resp.clicked() {
        cx.mem.big_cover ^= true;
    }

    let mid = r.center().x;
    let w = (r.width() - 120.0).min(460.0);
    let title = one_line(ui, &cx.model.track.title, bold(25.0), TEXT, r.width() - 100.0);
    let artist = one_line(ui, &cx.model.track.artist, plain(15.0), TEXT.gamma_multiply(0.78), r.width() - 100.0);
    let p = ui.painter();
    p.galley(pos2(mid - title.size().x / 2.0, r.bottom() - 228.0), title, TEXT);
    p.galley(pos2(mid - artist.size().x / 2.0, r.bottom() - 194.0), artist, TEXT);

    seek(ui, cx, Rect::from_center_size(pos2(mid, r.bottom() - 156.0), vec2(w, 20.0)));
    let y = r.bottom() - 107.0;
    if cx.model.demo {
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(pos2(mid, y), vec2(150.0, 36.0))));
        c.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            if button(ui, cx, "x", "Stop the demo", Kind::Plain).clicked() {
                cx.acts.push(Act::Demo);
            }
        });
    } else {
        transport(ui, cx, pos2(mid, y));
    }
    bar(ui, cx, r);
    // Smooth while something moves, once in a while otherwise.
    if cx.model.is_playing() && (words > 0.0 || has_cover) {
        ctx.request_repaint_after(Duration::from_millis(if words > 0.0 { 0 } else { 33 }));
    }
}

fn seek(ui: &mut Eui, cx: &mut Cx, r: Rect) {
    let len = cx.model.duration();
    let real = cx.model.position(cx.now);
    // Players take a moment to answer; until then show where they were asked to go.
    if cx.mem.seek_sent.is_some_and(|(to, at)| (to - real).abs() < 1.5 || at.elapsed().as_secs() > 2) {
        cx.mem.seek_sent = None;
    }
    let shown = cx.mem.seeking.or(cx.mem.seek_sent.map(|s| s.0)).unwrap_or(real).clamp(0.0, len.max(0.0));
    let can = len > 1.0 && (cx.model.demo || cx.model.playing.as_ref().is_some_and(|p| p.can_seek));
    let line = r.shrink2(vec2(48.0, 0.0));
    let resp = ui.interact(line.expand2(vec2(6.0, 4.0)), ui.scope_id().with("seek"), if can { Sense::click_and_drag() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::slider(can, shown, "Position"));
    let over = ui.ctx().animate_bool(resp.id.with("over"), can && (resp.hovered() || resp.dragged()));
    let k = if len > 0.0 { (shown / len) as f32 } else { 0.0 };
    let h = 4.0 + 2.0 * over;
    let bar = Rect::from_center_size(line.center(), vec2(line.width(), h));
    let p = ui.painter();
    p.rect_filled(bar, h / 2.0, TEXT.gamma_multiply(0.2));
    let x = egui::lerp(bar.left()..=bar.right(), k);
    p.rect_filled(Rect::from_min_max(bar.min, pos2(x.max(bar.left() + h), bar.bottom())), h / 2.0, cx.skin.accent);
    p.circle_filled(pos2(x, bar.center().y), 6.5 * over, TEXT);
    let small = plain(12.0);
    let ink = TEXT.gamma_multiply(0.7);
    p.text(r.left_center(), egui::Align2::LEFT_CENTER, clock(shown), small.clone(), ink);
    if len > 0.0 {
        p.text(r.right_center(), egui::Align2::RIGHT_CENTER, clock(len), small, ink);
    }
    if !can {
        return;
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if let Some(at) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked() || resp.drag_stopped()) {
        cx.mem.seeking = Some(((at.x - line.left()) / line.width()).clamp(0.0, 1.0) as f64 * len);
    }
    if resp.clicked() || resp.drag_stopped() {
        if let Some(to) = cx.mem.seeking.take() {
            if cx.model.demo {
                cx.model.seek_demo(to);
            } else {
                cx.send(Command::Seek(to));
                cx.mem.seek_sent = Some((to, cx.now));
            }
        }
    }
}

fn transport(ui: &mut Eui, cx: &mut Cx, mid: egui::Pos2) {
    let Some(p) = cx.model.playing.clone() else { return };
    let at = |dx: f32| pos2(mid.x + dx, mid.y);
    let lit = |on: bool| if on { Kind::Lit } else { Kind::Quiet };
    if let Some(on) = p.shuffle {
        if round(ui, cx, at(-134.0), 19.0, "shuffle", 18.0, if on { "Shuffle is on" } else { "Shuffle" }, lit(on)).clicked() {
            cx.send(Command::Shuffle);
        }
    }
    if round(ui, cx, at(-74.0), 23.0, "skip-back", 21.0, "Previous", Kind::Plain).clicked() {
        cx.send(Command::Previous);
    }
    let (icon, name) = if p.playing { ("pause", "Pause") } else { ("play", "Play") };
    if round(ui, cx, mid, 31.0, icon, 26.0, name, Kind::Main).clicked() {
        cx.send(Command::PlayPause);
    }
    if round(ui, cx, at(74.0), 23.0, "skip-forward", 21.0, "Next", Kind::Plain).clicked() {
        cx.send(Command::Next);
    }
    if let Some(mode) = p.repeat {
        let (icon, name) = match mode {
            Repeat::Off => ("repeat", "Repeat"),
            Repeat::All => ("repeat", "Repeating all"),
            Repeat::One => ("repeat-once", "Repeating this song"),
        };
        if round(ui, cx, at(134.0), 19.0, icon, 18.0, name, lit(mode != Repeat::Off)).clicked() {
            cx.send(Command::Repeat);
        }
    }
}

pub fn lyric_state(cx: &Cx) -> (Color32, String) {
    match &cx.model.state {
        LyricState::Idle => (DIM, "Waiting for a song".into()),
        LyricState::Looking => (WAIT, "Looking for lyrics".into()),
        LyricState::Ready(from, true) => (GOOD, format!("{from}, timed by word")),
        LyricState::Ready(from, false) => (GOOD, format!("{from}, timed by line")),
        LyricState::Missing => (DIM, "No lyrics found".into()),
        LyricState::Instrumental => (DIM, "Instrumental".into()),
        LyricState::Offline(_) => (WAIT, "Lyric sites did not answer".into()),
    }
}

/// Along the bottom: where the lyrics came from, what is on, and their timing.
fn bar(ui: &mut Eui, cx: &mut Cx, r: Rect) {
    let y = r.bottom() - 38.0;
    let (c, words) = lyric_state(cx);
    let left = Rect::from_min_max(pos2(r.left() + 20.0, y - 18.0), pos2(r.center().x - 100.0, y + 18.0));
    dot(ui, pos2(left.left() + 8.0, y - 8.0), c);
    let g = one_line(ui, &words, plain(12.5), TEXT.gamma_multiply(0.85), left.width() - 24.0);
    ui.painter().galley(pos2(left.left() + 22.0, y - 16.0), g, TEXT);
    if !cx.model.demo {
        let again = matches!(cx.model.state, LyricState::Offline(_));
        let found = matches!(cx.model.state, LyricState::Ready(..));
        let name = if again { "Try again" } else if found { "Wrong lyrics?" } else { "Search for them" };
        let at = Rect::from_min_size(pos2(left.left() + 22.0, y + 2.0), vec2(110.0, 18.0));
        let g = ui.painter().layout_no_wrap(name.into(), plain(12.5), TEXT);
        let resp = ui.interact(Rect::from_min_size(at.min, g.size()).expand(3.0), ui.scope_id().with("wrong"), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, name));
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let ink = if resp.hovered() || resp.has_focus() { TEXT } else { cx.skin.accent };
        ui.painter().galley_with_override_text_color(at.min, g, ink);
        if resp.clicked() {
            if again {
                cx.model.look_up();
            } else {
                cx.model.search.title = cx.model.track.title.clone();
                cx.model.search.artist = cx.model.track.artist.clone();
                cx.model.search.results.clear();
                cx.model.start_search();
                cx.mem.searching = true;
            }
        }
    }

    let s = &cx.model.settings;
    let (desk, light) = (s.on && s.lyrics, s.on && s.light.on);
    let here = cx.mem.words_here;
    let lit = |on: bool| if on { Kind::Lit } else { Kind::Quiet };
    let mid = r.center().x;
    let say = |on: bool, a: &'static str, b: &'static str| if on { a } else { b };
    if round(ui, cx, pos2(mid - 66.0, y), 19.0, "monitor", 19.0, say(desk, "Lyrics on the desktop: on", "Lyrics on the desktop: off"), lit(desk)).clicked() {
        let s = &mut cx.model.settings;
        // While everything is off, this button turns the lyrics on, never further off.
        s.lyrics = !desk;
        if s.lyrics && !s.on {
            s.on = true;
        }
        cx.saved(true);
    }
    if round(ui, cx, pos2(mid - 22.0, y), 19.0, "sparkle", 19.0, say(light, "Edge light: on", "Edge light: off"), lit(light)).clicked() {
        let s = &mut cx.model.settings;
        s.light.on = !light;
        if s.light.on && !s.on {
            s.on = true;
        }
        cx.saved(true);
    }
    if round(ui, cx, pos2(mid + 22.0, y), 19.0, "microphone-stage", 19.0, say(here, "Lyrics in this window: on", "Lyrics in this window: off"), lit(here)).clicked() {
        cx.mem.words_here ^= true;
    }
    if round(ui, cx, pos2(mid + 66.0, y), 19.0, "corners-out", 19.0, "Open the stage", Kind::Quiet).clicked() {
        cx.acts.push(Act::Stage);
    }

    let off = cx.model.song_offset();
    let words = match off {
        v if v.abs() < 0.005 => "On time".to_string(),
        v if v > 0.0 => format!("{v:.1} s later"),
        v => format!("{:.1} s earlier", -v),
    };
    let x = r.right() - 36.0;
    if round(ui, cx, pos2(x, y), 16.0, "plus", 14.0, "Show lyrics later", Kind::Plain).clicked() {
        cx.model.nudge(0.1);
    }
    if round(ui, cx, pos2(x - 122.0, y), 16.0, "minus", 14.0, "Show lyrics earlier", Kind::Plain).clicked() {
        cx.model.nudge(-0.1);
    }
    let label = Rect::from_center_size(pos2(x - 61.0, y), vec2(84.0, 26.0));
    let resp = ui.interact(label, ui.scope_id().with("reset"), Sense::click());
    ui.painter().text(label.center(), egui::Align2::CENTER_CENTER, words, plain(12.5), TEXT.gamma_multiply(0.85));
    if off != 0.0 && resp.on_hover_text("Back to on time").clicked() {
        cx.model.nudge(-off);
    }
}

/// Before anything plays: what to do, and whether the players are there.
fn empty(ui: &mut Eui, cx: &mut Cx, r: Rect) {
    let look = cx.look();
    let (wall, mut light) = (cx.wall, cx.model.settings.light.clone());
    light.thickness *= 0.5;
    cx.scene(ui, r, |text, size| {
        let mut c = Canvas::new(text, size);
        Scenery::colours(0.16, wall).draw(&mut c);
        let run = Runner { phase: (wall / 5.0).fract() as f32, level: 0.0, time: (wall % 3600.0) as f32 };
        lyra_engine::light::draw(&mut c, &light, &look.theme, &run, [glam::Vec2::ZERO, size], 0.7);
        c.finish().quads
    });
    let mid = r.center();
    let p = ui.painter();
    p.text(pos2(mid.x, mid.y - 132.0), egui::Align2::CENTER_CENTER, "Play something", bold(38.0), TEXT);
    let words = "Start a song in Spotify or Apple Music and its lyrics appear over your desktop. There is nothing to sign in to.";
    let mut job = egui::text::LayoutJob::simple(words.into(), plain(15.0), TEXT.gamma_multiply(0.75), 430.0);
    job.halign = egui::Align::Center;
    p.galley(pos2(mid.x, mid.y - 98.0), p.layout_job(job), TEXT);

    let w = 252.0;
    for (i, (kind, icon)) in [(Player::Spotify, "spotify-logo"), (Player::AppleMusic, "apple-logo")].into_iter().enumerate() {
        let card = Rect::from_min_size(pos2(mid.x - w - 7.0 + i as f32 * (w + 14.0), mid.y - 24.0), vec2(w, 74.0));
        ui.painter().rect_filled(card, 16.0, Color32::from_rgba_unmultiplied(255, 255, 255, 13));
        let open = cx.model.open.contains(&kind);
        cx.icons.paint(ui, icon, pos2(card.left() + 34.0, card.center().y), 28.0, TEXT.gamma_multiply(if open { 1.0 } else { 0.55 }));
        let x = card.left() + 62.0;
        ui.painter().text(pos2(x, card.center().y - 10.0), egui::Align2::LEFT_CENTER, kind.name(), bold(15.0), TEXT);
        dot(ui, pos2(x + 5.0, card.center().y + 11.0), if open { GOOD } else { DIM });
        let state = if open { "Open, press play" } else { "Not open" };
        ui.painter().text(pos2(x + 16.0, card.center().y + 11.0), egui::Align2::LEFT_CENTER, state, plain(12.5), TEXT.gamma_multiply(0.72));
        if !open {
            let at = Rect::from_min_max(pos2(card.right() - 78.0, card.center().y - 18.0), pos2(card.right() - 12.0, card.center().y + 18.0));
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(at).id_salt(icon));
            c.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if button(ui, cx, "", "Open", Kind::Plain).clicked() && !open_player(kind) {
                    cx.model.say(format!("{} does not seem to be installed.", kind.name()));
                }
            });
        }
    }
    let at = Rect::from_center_size(pos2(mid.x, mid.y + 92.0), vec2(220.0, 36.0));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(at));
    c.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
        if button(ui, cx, "play", "Watch the demo", Kind::Main).clicked() {
            cx.acts.push(Act::Demo);
        }
    });
    if let Some(why) = &cx.model.broken {
        let g = ui.painter().layout(why.clone(), plain(13.0), WAIT, 460.0);
        ui.painter().galley(pos2(mid.x - g.size().x / 2.0, mid.y + 132.0), g, WAIT);
    }
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

pub fn open_player(kind: Player) -> bool {
    match kind {
        Player::Spotify => system::open("spotify:"),
        Player::AppleMusic => {
            system::open("shell:AppsFolder\\AppleInc.AppleMusicWin_nzyj5cx40ttqa!App")
                || system::open("ms-windows-store://search/?query=Apple%20Music")
        }
        _ => false,
    }
}

/// Lets the listener pick other lyrics when the wrong ones were found.
pub fn search(ui: &mut Eui, cx: &mut Cx) {
    let frame = egui::Frame::new().fill(PANEL).corner_radius(18).inner_margin(24).stroke(egui::Stroke::new(1.0, LINE));
    let modal = egui::Modal::new(egui::Id::unique("search")).frame(frame).show(ui.ctx(), |ui| {
        ui.set_width(540.0);
        ui.label(egui::RichText::new("Find other lyrics").font(bold(20.0)).color(TEXT));
        ui.label(egui::RichText::new("Your pick is kept for this song. You can also drop an .lrc or .ttml file on the window.").color(DIM));
        ui.add_space(8.0);
        let mut go = false;
        ui.horizontal(|ui| {
            for (hint, v) in [("Title", &mut cx.model.search.title), ("Artist", &mut cx.model.search.artist)] {
                let edit = egui::TextEdit::singleline(v).hint_text(hint).desired_width(196.0).margin(egui::Margin::symmetric(12, 9));
                let resp = ui.add(edit);
                go |= resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            }
            go |= button(ui, cx, "magnifying-glass", "Search", Kind::Main).clicked();
        });
        if go && !cx.model.search.busy {
            cx.model.start_search();
        }
        ui.add_space(6.0);
        ui.allocate_ui(vec2(540.0, 300.0), |ui| {
            ui.set_min_height(300.0);
            let found = cx.model.search.results.clone();
            if cx.model.search.busy {
                ui.label(egui::RichText::new("Looking").color(DIM));
            } else if let Some(e) = &cx.model.search.error {
                ui.label(egui::RichText::new(format!("The lyric sites did not answer. {e}")).color(WAIT));
            } else if found.is_empty() {
                ui.label(egui::RichText::new("Nothing found. Try fewer words, or only the title.").color(DIM));
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for (i, f) in found.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 58.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &f.track.title));
                    let over = ui.ctx().animate_bool(resp.id.with(i), resp.hovered() || resp.has_focus());
                    ui.painter().rect_filled(r, 12.0, RAISED.gamma_multiply(0.55 + 0.45 * over));
                    let name = format!("{}, {}", f.track.title, f.track.artist);
                    let g = one_line(ui, &name, plain(14.0), TEXT, r.width() - 32.0);
                    ui.painter().galley(pos2(r.left() + 16.0, r.top() + 10.0), g, TEXT);
                    let timing = match f.lyrics.sync {
                        lyra_core::Sync::Word => "timed by word",
                        lyra_core::Sync::Line => "timed by line",
                        lyra_core::Sync::Plain => "not timed",
                    };
                    let first = f.lyrics.lines.first().map(|l| l.text()).unwrap_or_default();
                    let more = format!("{}   {timing}   {}   \u{201c}{first}\u{201d}", clock(f.track.duration), f.lyrics.source);
                    let g = one_line(ui, &more, plain(12.0), DIM, r.width() - 32.0);
                    ui.painter().galley(pos2(r.left() + 16.0, r.top() + 32.0), g, DIM);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        cx.model.choose(f.lyrics.clone());
                        cx.model.say("Using these lyrics for this song.");
                        cx.mem.searching = false;
                    }
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if button(ui, cx, "", "Close", Kind::Plain).clicked() {
                cx.mem.searching = false;
            }
        });
    });
    if modal.should_close() {
        cx.mem.searching = false;
    }
}
