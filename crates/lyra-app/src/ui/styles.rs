//! Every style, playing.

use super::*;
use lyra_core::chain::{Chain, Change};
use lyra_core::settings::{Pick, Within};
use lyra_core::Section;
use lyra_engine::STYLES;

pub fn page(ui: &mut Eui, cx: &mut Cx) {
    sheet(ui, "Styles", "Pick how the words move. Each one is playing the demo song.", |ui| {
        changes(ui, cx);
        let gap = 16.0;
        let w = ui.available_width();
        let cols = ((w + gap) / (236.0 + gap)).floor().max(2.0);
        let cell = (w - gap * (cols - 1.0)) / cols;
        let current = lyra_engine::styles::index(&cx.model.settings.style);
        let shown = (cx.model.settings.within.on && cx.model.has_song()).then(|| cx.model.style_now(cx.now));
        let mut i = 0;
        while i < STYLES.len() {
            let group = STYLES[i].group;
            let n = STYLES[i..].iter().take_while(|s| s.group == group).count();
            let name = if group == "Lyra" { "Only in Lyra" } else { group };
            ui.add_space(6.0);
            ui.label(egui::RichText::new(name).font(bold(15.0)).color(TEXT));
            let pic = cell * 0.6;
            let tall = pic + 66.0;
            let rows = (n as f32 / cols).ceil();
            let (r, _) = ui.allocate_exact_size(vec2(w, rows * tall + (rows - 1.0) * 6.0), Sense::hover());
            for k in 0..n {
                let (col, row) = ((k as f32 % cols), (k as f32 / cols).floor());
                let at = pos2(r.left() + col * (cell + gap), r.top() + row * (tall + 6.0));
                card(ui, cx, i + k, Rect::from_min_size(at, vec2(cell, tall)), pic, i + k == current, shown == Some(i + k));
            }
            i += n;
        }
    });
}

/// Whether anything goes by the listener's own list.
fn listed(chain: &Chain, within: &Within) -> bool {
    matches!(chain.change, Change::InOrder | Change::Random) || within.on && within.pick == Pick::Listed
}

/// When another style comes, within a song and after it, and which.
fn changes(ui: &mut Eui, cx: &mut Cx) {
    let skin = cx.skin;
    let (mut chain, mut w) = (cx.model.settings.chain.clone(), cx.model.settings.within.clone());
    let style = cx.model.settings.style.clone();
    group(ui, "Within a song", |ui| {
        let hint = "Like the cuts of a music video: the camera moves on to words in another style. The one you pick below opens every song.";
        switch_row(ui, cx, "Change the style with the song", hint, &mut w.on);
        if !w.on {
            return;
        }
        let hint = "A chorus that comes back comes back in the same style.";
        switch_row(ui, cx, "With every verse and chorus", hint, &mut w.verses);
        switch_row(ui, cx, "When another singer takes over", "Wherever the lyrics say who sings.", &mut w.singers);
        let hint = "A spider brings its web, the stars a sky, a call the phone. Only for a moment, and then back.";
        switch_row(ui, cx, "When the words call for it", hint, &mut w.words);
        let known = cx.model.has_song() && !cx.model.song.words.is_empty();
        let hint = match w.pick {
            Pick::Fit if known => format!("What suits this song: {}.", cx.model.vibe.words()),
            Pick::Fit => "What suits the genre, the mood and the pace of the song.".to_string(),
            Pick::Listed if chain.styles.len() < 2 => "Press + on two or more styles below. Until then any of them may come.".to_string(),
            Pick::Listed => format!("Only the {} in your list.", chain.styles.len()),
            Pick::Any => format!("Any of the {}, by chance.", STYLES.len()),
        };
        row(ui, "Which styles", &hint, 250.0, |ui| {
            choice(ui, &skin, &mut w.pick, &[(Pick::Fit, "Fit the song"), (Pick::Listed, "My list"), (Pick::Any, "Any")])
        });
        let hint = "How far the camera goes to get from one style to the next.";
        slide_row(ui, "Moves", hint, &mut w.moves, 0.0..=1.0, percent);
        strip(ui, cx);
    });
    group(ui, "After each song", |ui| {
        let hint = match (chain.change, chain.styles.len()) {
            (Change::Never, _) => "The style stays until you change it.".to_string(),
            (Change::InOrder, _) => "The next in your list, and round again.".to_string(),
            (Change::Random, 0 | 1) => format!("Any of the {}, by chance. Press + on two or more to have only those.", STYLES.len()),
            (Change::Random, n) => format!("One of the {n} in your list, by chance."),
            (Change::Fit, _) => "The one that suits its genre, its mood and its pace.".to_string(),
        };
        let mut change = chain.change;
        row(ui, "The next song has", &hint, 350.0, |ui| {
            let all = [(Change::Never, "The same"), (Change::InOrder, "My list"), (Change::Random, "Surprise me"), (Change::Fit, "Fit the song")];
            choice(ui, &skin, &mut change, &all)
        });
        if change != chain.change {
            chain.set(change, &style);
        }
    });
    if listed(&chain, &w) {
        let ordered = chain.change == Change::InOrder;
        group(ui, "My list", |ui| {
            ui.add_space(12.0);
            if chain.styles.is_empty() {
                ui.label(egui::RichText::new("Press + on the styles you want in it.").font(plain(12.5)).color(DIM));
                ui.add_space(12.0);
            } else {
                list(ui, cx, &mut chain.styles, ordered, &style);
            }
        });
    }
    let s = &mut cx.model.settings;
    if chain != s.chain || w != s.within {
        (s.chain, s.within) = (chain, w);
        cx.saved(true);
    }
}

/// What a part of a song is called.
fn part(kind: Section) -> &'static str {
    match kind {
        Section::Any => "Part",
        Section::Intro => "Intro",
        Section::Verse => "Verse",
        Section::Lead => "Before the chorus",
        Section::Chorus => "Chorus",
        Section::Bridge => "Bridge",
        Section::Outro => "Outro",
    }
}

/// The song as a strip of film: its parts, the style of each, and how far it is. Press one to
/// go there.
fn strip(ui: &mut Eui, cx: &mut Cx) {
    let edit = cx.model.edit.clone();
    if !cx.model.has_song() || edit.shots.is_empty() {
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(1.0, LINE));
    if edit.shots.len() == 1 {
        let words = "This song has no parts that could be told apart, so it stays in one style.";
        ui.painter().text(r.left_center(), egui::Align2::LEFT_CENTER, words, plain(12.5), DIM);
        return;
    }
    let ends = edit.shots.iter().skip(1).map(|s| s.from).chain([f64::MAX]);
    let length = edit.shots.last().and_then(|s| s.song.lines.last()).map_or(1.0, |l| l.end + 1.0).max(cx.model.duration());
    let line = Rect::from_center_size(r.center(), vec2(r.width(), 34.0));
    let x = |t: f64| egui::lerp(line.x_range(), (t / length).clamp(0.0, 1.0) as f32);
    let t = cx.model.lyric_time(cx.now);
    let late = cx.model.position(cx.now) - t;
    let now = edit.at(t);
    let can = cx.can_seek();
    for (i, (shot, end)) in edit.shots.iter().zip(ends).enumerate() {
        let cell = Rect::from_x_y_ranges(x(shot.from) + 1.5..=(x(end) - 1.5).max(x(shot.from) + 3.0), line.y_range());
        let resp = ui.interact(cell, ui.scope_id().with(("shot", i)), if can { Sense::click() } else { Sense::hover() });
        let s = &STYLES[shot.style];
        let said = shot.said.as_ref().map_or(String::new(), |said| format!(", for “{said}”"));
        let words = format!("{}: {}{said}", part(shot.kind), s.name);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &words));
        let lit = ui.ctx().animate_bool(resp.id.with("lit"), i == now);
        let over = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered() || resp.has_focus());
        let rest = if shot.kind == Section::Chorus { cx.skin.wash } else { RAISED };
        let fill = rest.lerp_to_gamma(cx.skin.accent, lit * 0.9).lerp_to_gamma(Color32::WHITE, over * 0.07);
        ui.painter().rect_filled(cell, 7.0, fill);
        let ink = TEXT.gamma_multiply(0.8).lerp_to_gamma(cx.skin.ink, lit);
        let name = |size: f32, room: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(s.name.into(), plain(size), ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            ui.painter().layout_job(job)
        };
        // All of it is said when the pointer is on it.
        if cell.width() > 30.0 {
            let g = Some(name(12.0, cell.width() - 14.0)).filter(|g| !g.elided).unwrap_or_else(|| name(10.0, cell.width() - 6.0));
            let left = (cell.center().x - g.size().x / 2.0).min(cell.left() + 9.0);
            ui.painter().galley(pos2(left, cell.center().y - g.size().y / 2.0), g, ink);
        }
        let resp = if can { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp };
        if resp.on_hover_text(words).clicked() {
            let first = shot.song.lines.first().map_or(0.0, |l| l.start);
            cx.seek((first + late - 0.8).max(0.0));
        }
    }
    let at = x(t);
    ui.painter().rect_filled(Rect::from_x_y_ranges(at - 1.0..=at + 1.0, line.y_range().expand(4.0)), 1.0, TEXT);
}

/// The list as a row of names: drag one to another place, or press its cross.
fn list(ui: &mut Eui, cx: &mut Cx, styles: &mut Vec<String>, ordered: bool, current: &str) {
    const TALL: f32 = 32.0;
    const GAP: f32 = 8.0;
    let id = ui.scope_id().with("chain");
    let width = ui.available_width();
    // Where each goes, wrapping like words.
    let mut names = Vec::new();
    let mut at = vec2(0.0, 0.0);
    for s in styles.iter() {
        let Some(info) = STYLES.iter().find(|i| i.id == s) else { continue };
        let words = ui.painter().layout_no_wrap(info.name.into(), plain(13.0), TEXT);
        let w = words.size().x + if ordered { 66.0 } else { 46.0 };
        if at.x > 0.0 && at.x + w > width {
            at = vec2(0.0, at.y + TALL + GAP);
        }
        names.push((s.clone(), words, Rect::from_min_size(at.to_pos2(), vec2(w, TALL))));
        at.x += w + GAP;
    }
    let (r, _) = ui.allocate_exact_size(vec2(width, at.y + TALL + 14.0), Sense::hover());
    let (mut out, mut moved) = (None, None);
    let mut held = None;
    for (i, (s, _, place)) in names.iter().enumerate() {
        let chip = place.translate(r.min.to_vec2());
        let resp = ui.interact(chip, id.with(s), if ordered { Sense::click_and_drag() } else { Sense::click() });
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {s}", i + 1)));
        let cross = Rect::from_center_size(pos2(chip.right() - 17.0, chip.center().y), vec2(22.0, 24.0));
        let x = ui.interact(cross, id.with(("out", s)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Take {s} out")));
        if x.clicked() || x.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            out = Some(s.clone());
        }
        if resp.dragged() || resp.drag_stopped() {
            if let Some(p) = resp.interact_pointer_pos() {
                held = Some((i, p));
                // It takes the place of another once it is past the middle of it, so that the two
                // do not change places over and over.
                let there = |o: &Rect| o.translate(r.min.to_vec2()).expand(GAP * 0.5);
                let to = names.iter().position(|(_, _, o)| there(o).contains(p));
                let past = |to: usize| (p.x - there(&names[to].2).center().x) * (to as f32 - i as f32) > 0.0;
                moved = to.filter(|&to| past(to)).map(|to| (s.clone(), names[to].0.clone()));
            }
        }
        let over = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered() || resp.dragged());
        if ordered && resp.hovered() {
            ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        // Chips glide to their new places, and the one that is held follows the pointer.
        let x_at = ui.ctx().animate_value_with_time(id.with(("x", s)), place.left(), 0.14);
        let y_at = ui.ctx().animate_value_with_time(id.with(("y", s)), place.top(), 0.14);
        let mut chip = Rect::from_min_size(r.min + vec2(x_at, y_at), place.size());
        if let Some((_, p)) = held.filter(|h| h.0 == i) {
            chip = Rect::from_center_size(pos2(p.x, chip.center().y), chip.size());
        }
        paint(ui, cx, chip, &names[i], ordered.then_some(i + 1), s == current, over, x.hovered());
    }
    if let Some((i, p)) = held {
        // Over the others.
        let (s, _, place) = &names[i];
        let y = r.min.y + place.center().y;
        paint(ui, cx, Rect::from_center_size(pos2(p.x, y), place.size()), &names[i], Some(i + 1), s == current, 1.0, false);
    }
    if let Some(s) = out {
        styles.retain(|o| *o != s);
    } else if let Some((s, to)) = moved {
        let (from, to) = (styles.iter().position(|o| *o == s), styles.iter().position(|o| *o == to));
        if let (Some(from), Some(to)) = (from, to) {
            let s = styles.remove(from);
            styles.insert(to, s);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint(ui: &Eui, cx: &mut Cx, r: Rect, (_, words, _): &Chip, number: Option<usize>, on: bool, over: f32, out: bool) {
    let fill = if on { cx.skin.wash } else { RAISED }.lerp_to_gamma(Color32::WHITE, over * 0.06);
    ui.painter().rect_filled(r, r.height() / 2.0, fill);
    if on {
        ui.painter().rect_stroke(r, r.height() / 2.0, egui::Stroke::new(1.5, cx.skin.accent), egui::StrokeKind::Inside);
    }
    let mut x = r.left() + 14.0;
    if let Some(n) = number {
        ui.painter().text(pos2(x + 4.0, r.center().y), egui::Align2::CENTER_CENTER, n.to_string(), bold(12.0), cx.skin.accent);
        x += 18.0;
    }
    ui.painter().galley(pos2(x, r.center().y - words.size().y / 2.0), words.clone(), TEXT);
    cx.icons.paint(ui, "x", pos2(r.right() - 17.0, r.center().y), 11.0, if out { TEXT } else { DIM });
}

type Chip = (String, std::sync::Arc<egui::Galley>, Rect);

/// The mark on a style that says where in the list it is, or that it could be.
fn mark(ui: &mut Eui, cx: &mut Cx, i: usize, screen: Rect, over: f32) {
    let chain = &cx.model.settings.chain;
    if !listed(chain, &cx.model.settings.within) {
        return;
    }
    let s = &STYLES[i];
    let (place, ordered) = (chain.place(s.id), chain.change == Change::InOrder);
    let at = pos2(screen.right() - 21.0, screen.top() + 21.0);
    let words = if place.is_some() { "Take it out of the list" } else { "Add it to the list" };
    let resp = ui.interact(Rect::from_center_size(at, vec2(32.0, 32.0)), ui.scope_id().with(("mark", s.id)), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, place.is_some(), format!("{}: {words}", s.name)));
    let near = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered() || resp.has_focus());
    let lit = ui.ctx().animate_bool(resp.id.with("in"), place.is_some());
    let empty = Color32::from_rgba_unmultiplied(0x14, 0x10, 0x11, 150 + (60.0 * over.max(near)) as u8);
    ui.painter().circle_filled(at, 13.0 + near, empty.lerp_to_gamma(cx.skin.accent, lit));
    ui.painter().circle_stroke(at, 13.0 + near, egui::Stroke::new(1.0, Color32::WHITE.gamma_multiply((0.25 + 0.35 * near) * (1.0 - lit))));
    match place {
        Some(n) if ordered => drop(ui.painter().text(at, egui::Align2::CENTER_CENTER, (n + 1).to_string(), bold(13.0), cx.skin.ink)),
        Some(_) => cx.icons.paint(ui, "check", at, 13.0, cx.skin.ink),
        None => cx.icons.paint(ui, "plus", at, 13.0, TEXT),
    }
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(words).clicked() {
        cx.model.settings.chain.toggle(s.id);
        cx.saved(true);
    }
}

/// `chosen` is the one that is set, and `shown` the one that is on the screen just now.
fn card(ui: &mut Eui, cx: &mut Cx, i: usize, r: Rect, pic: f32, chosen: bool, shown: bool) {
    if !ui.is_rect_visible(r) {
        return;
    }
    let s = &STYLES[i];
    let resp = ui.interact(r, ui.scope_id().with(s.id), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, s.name));
    let screen = Rect::from_min_size(r.min, vec2(r.width(), pic));
    let mut look = cx.look();
    look.style = i;
    look.motion_blur = false;
    look.position = (0.5, 0.5);
    look.size = 1.12;
    look.shadow = 0.0;
    cx.preview(ui, screen, 14.0, Preview { look, words: true, edit: false, light: false, behind: Backing::Desktop(0.2) });
    let over = ui.ctx().animate_bool(resp.id.with("over"), resp.hovered() || resp.has_focus());
    let on = ui.ctx().animate_bool(resp.id.with("on"), chosen);
    let edge = Color32::WHITE.gamma_multiply(0.08 + over * 0.2).lerp_to_gamma(cx.skin.accent, on);
    ui.painter().rect_stroke(screen, 14.0, egui::Stroke::new(1.0 + 1.5 * on, edge), egui::StrokeKind::Outside);
    mark(ui, cx, i, screen, over);
    let live = ui.ctx().animate_bool(resp.id.with("live"), shown);
    if live > 0.0 {
        let words = ui.painter().layout_no_wrap("On now".into(), bold(11.5), cx.skin.ink);
        let pill = Rect::from_min_size(screen.left_top() + vec2(10.0, 10.0), words.size() + vec2(16.0, 8.0));
        ui.painter().rect_filled(pill, pill.height() / 2.0, cx.skin.accent.gamma_multiply(live));
        ui.painter().galley_with_override_text_color(pill.min + vec2(8.0, 4.0), words, cx.skin.ink.gamma_multiply(live));
    }
    let ink = TEXT.lerp_to_gamma(cx.skin.accent, on);
    ui.painter().text(pos2(r.left() + 2.0, screen.bottom() + 17.0), egui::Align2::LEFT_CENTER, s.name, plain(14.0), ink);
    let mut job = egui::text::LayoutJob::simple(s.about.into(), plain(12.0), DIM, r.width() - 4.0);
    job.wrap.max_rows = 2;
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(r.left() + 2.0, screen.bottom() + 28.0), g, DIM);
    if resp.clicked() {
        cx.model.settings.style = s.id.into();
        cx.saved(true);
    }
}
