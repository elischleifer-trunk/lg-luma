//! The Criterion Channel screen: the Channel's rows in their own shapes (a hero across the top,
//! 16:9 stills, posters, edition covers, square tiles), gliding to keep the focused card on
//! screen; a collection's or category's page of rows; and a film's detail page with Play, which
//! for a series also lists its episodes. State and navigation live in [`crate::criterion`].
use super::*;
use crate::criterion::{Detail, EPISODES_VISIBLE, Film, GAP, Kind, Row, Shape};

const BACKDROP: u32 = 0x0d1013;
/// The Channel's gold, for how many films a collection holds.
const GOLD: u32 = 0xd2a94b;
const RADIUS: f32 = 14.;
const LEFT: f32 = 96.;

/// Where a card is drawn, given where its row is scrolled to (in cards) and the row's top.
fn card_rect(row: &Row, card: usize, scroll: f32, top: f32) -> Rect {
    let (w, h) = row.shape.card();
    let place = card as f32 - scroll;
    Rect::new(LEFT + place * (w + GAP), top + row.heading(), w, h)
}

pub fn render(out: &mut Scene, state: &State, assets: &Assets) {
    let language = state.preferences.language;
    let browser = &state.criterion;
    out.shape(Rect::new(0., 0., 1920., 1080.), 0., c(BACKDROP, 1.));
    if let Some(detail) = &browser.detail {
        detail_page(out, state, assets, detail);
        return;
    }
    let title_style = text(40., 600, -0.02);
    let title_w = assets.width("Criterion Channel", title_style);
    if let Some(page) = &browser.page {
        // A page of the Channel: where it is, its name, and what the Channel says about it.
        out.text(
            "Criterion Channel",
            Rect::new(LEFT, 58., 900., 52.),
            title_style,
            c(0xffffff, 0.5),
            false,
        );
        let x = LEFT + title_w + 22.;
        out.icon(
            assets,
            "right",
            Rect::new(x, 74., 22., 22.),
            c(0xffffff, 0.5),
        );
        let width = 1920. - LEFT - x - 44.;
        out.text(
            clamp_lines(assets, &page.title, title_style, width, 1),
            Rect::new(x + 44., 58., width, 52.),
            title_style,
            WHITE,
            false,
        );
        if !page.text.is_empty() {
            let style = text(21., 450, 0.).leading(1.4);
            out.text(
                clamp_lines(assets, &page.text, style, 1500., 2),
                Rect::new(LEFT, 124., 1500., 64.),
                style,
                c(0xffffff, 0.66),
                false,
            );
        }
        if !browser.rows.is_empty() {
            rows(out, state, assets);
        } else if page.loading {
            message(out, language.t("criterionLoading"));
        } else {
            message(out, language.t("criterionError"));
            retry(out, state, assets);
        }
        return;
    }
    out.text(
        "Criterion Channel",
        Rect::new(LEFT, 58., 900., 52.),
        title_style,
        WHITE,
        false,
    );
    if !browser.rows.is_empty() || browser.searching() {
        let field = search_field(out, state, assets, LEFT + title_w + 48.);
        if !browser.rows.is_empty() {
            let hint_x = field.x + field.w + 40.;
            out.text(
                language.t("criterionHint"),
                Rect::new(hint_x, 70., 1920. - LEFT - hint_x, 28.),
                text(19.2, 500, 0.).right(),
                c(0xf5f5f5, 0.56),
                false,
            );
            rows(out, state, assets);
        } else {
            message(
                out,
                &language.format("criterionNoResults", &[("query", browser.query.trim())]),
            );
        }
        typing(out, state, assets);
        return;
    }
    if browser.loading || browser.error.is_none() {
        message(out, language.t("criterionLoading"));
        return;
    }
    message(out, language.t("criterionError"));
    retry(out, state, assets);
}

/// Try again, under the message that nothing loaded.
fn retry(out: &mut Scene, state: &State, assets: &Assets) {
    let label = state.preferences.language.t("retry");
    let width = assets.width(label, text(21., 550, -0.01)) + 74.;
    let rect = Rect::new((1920. - width) / 2., 580., width, 60.);
    let focused = state.focus == Target::CriterionRetry;
    out.pill(rect, focused, false);
    let color = if focused {
        c(0x20232a, 1.)
    } else {
        c(0xffffff, 0.8)
    };
    out.icon(
        assets,
        "refresh",
        Rect::new(rect.x + 20., rect.y + 19., 22., 22.),
        color,
    );
    out.text(
        label,
        Rect::new(rect.x + 54., rect.y + 16.5, rect.w - 74., 32.),
        text(21., 550, -0.01),
        color,
        false,
    );
    out.control(Target::CriterionRetry, rect, false);
}

/// The search field in the header, after the title: what is typed, or what it searches. OK
/// brings up the keyboard. Returns where it is drawn.
fn search_field(out: &mut Scene, state: &State, assets: &Assets, x: f32) -> Rect {
    let browser = &state.criterion;
    let rect = Rect::new(x, 54., 560., 60.);
    let focused = state.focus == Target::CriterionSearch && browser.typing.is_none();
    out.pill(rect, focused, browser.typing.is_some());
    let ink = if focused {
        c(0x20232a, 1.)
    } else {
        c(0xffffff, 0.8)
    };
    out.icon(
        assets,
        "search",
        Rect::new(rect.x + 22., rect.y + 19., 22., 22.),
        ink,
    );
    let style = text(22., 500, 0.);
    let (label, color) = if browser.query.is_empty() && browser.typing.is_none() {
        (
            state
                .preferences
                .language
                .t(if browser.people.is_empty() {
                    // Without a TMDB token, or until credits are read, only titles match.
                    "criterionSearch"
                } else {
                    "criterionSearchPeople"
                })
                .to_owned(),
            if focused {
                c(0x20232a, 0.7)
            } else {
                c(0xffffff, 0.5)
            },
        )
    } else if browser.typing.is_some() {
        (format!("{}|", browser.query), WHITE)
    } else {
        (browser.query.clone(), ink)
    };
    let width = rect.w - 84.;
    out.text(
        clamp_lines(assets, &label, style, width, 1),
        Rect::new(rect.x + 58., rect.y + 15., width, 32.),
        style,
        color,
        false,
    );
    out.control(Target::CriterionSearch, rect, false);
    rect
}

/// Luma's own keyboard over the screen, while typing a search off the TV. On the TV, LG's
/// keyboard covers the bottom of the screen and the results show above it as they change.
fn typing(out: &mut Scene, state: &State, assets: &Assets) {
    if state.criterion.typing.is_none() {
        return;
    }
    // The keyboard is modal: only its keys take the pointer.
    out.controls.clear();
    if matches!(state.overlay, Some(Overlay::Keyboard)) {
        out.shape(Rect::new(0., 0., 1920., 1080.), 0., c(0x080b12, 0.6));
        keyboard(out, state, assets);
    }
}

fn message(out: &mut Scene, label: &str) {
    out.text(
        label,
        Rect::new(LEFT, 480., 1920. - 2. * LEFT, 40.),
        text(28., 500, 0.),
        c(0xf5f5f5, 0.72),
        true,
    );
}

fn rows(out: &mut Scene, state: &State, assets: &Assets) {
    let browser = &state.criterion;
    let first_top = browser.top();
    // Focus rings reach past the cards; keep them, not the header, inside the clip.
    let clip = Rect::new(0., first_top - 12., 1920., 1080. - first_top + 12.);
    out.draw.push(Draw::Clip(Some(clip)));
    let scrolled = browser.scroll_top();
    for (index, row) in browser.rows.iter().enumerate() {
        let top = first_top + browser.row_top(index) - scrolled;
        if top >= 1080. {
            break;
        }
        // The row above the top one may still be sliding off.
        if top + row.height() <= clip.y {
            continue;
        }
        if row.shape != Shape::Hero && !row.title.is_empty() {
            out.text(
                row.title.as_str(),
                Rect::new(LEFT, top, 1920. - 2. * LEFT, 34.),
                text(26., 600, -0.01),
                c(0xffffff, 0.9),
                false,
            );
        }
        let scroll = browser.scroll_card(index);
        let first = scroll.floor().max(0.) as usize;
        // One card past the last full one shows the row goes on.
        let shown = first.saturating_sub(1)..(first + row.shape.visible() + 2).min(row.films.len());
        for card in shown {
            let film = &row.films[card];
            let rect = card_rect(row, card, scroll, top);
            if rect.x + rect.w < 0. || rect.x > 1920. {
                continue;
            }
            let focused = state.focus == Target::Film(index, card);
            if row.shape == Shape::Hero {
                hero(out, state, assets, row, film, rect, clip, focused);
            } else {
                tile(out, state, assets, row.shape, film, rect, focused);
            }
            out.control(
                Target::Film(index, card),
                Rect::new(rect.x, rect.y, rect.w, rect.h + row.shape.caption()),
                false,
            );
        }
    }
    out.draw.push(Draw::Clip(None));
}

/// A card in a row: its artwork, then its title and what is known of it.
fn tile(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    shape: Shape,
    film: &Film,
    rect: Rect,
    focused: bool,
) {
    if focused {
        out.shadow(rect, RADIUS, 40., 12., 0.5);
    }
    out.shape(rect, RADIUS, c(0x1b1f24, 1.));
    match state.criterion.art(shape, film) {
        Some(image) => {
            let shade = if focused { 1. } else { 0.82 };
            out.draw.push(Draw::Camera(
                image.clone(),
                rect,
                RADIUS,
                false,
                [shade, shade, shade, 1.],
            ));
        }
        // Loading or no artwork: the title on a plain card.
        _ => {
            let style = text(22., 600, 0.).leading(1.3);
            let width = rect.w - 40.;
            let label = clamp_lines(assets, &film.title, style, width, 3);
            let lines = assets.lines(&label, style, width).min(3) as f32;
            let height = lines * style.size * style.line_height;
            out.text(
                label,
                Rect::new(
                    rect.x + 20.,
                    rect.y + (rect.h - height) / 2.,
                    width,
                    height + 4.,
                ),
                style,
                c(0xffffff, 0.7),
                true,
            );
        }
    }
    out.border(rect, RADIUS, 1., c(0xffffff, 0.08));
    if focused {
        out.ring(rect, RADIUS);
    }
    // A square tile's artwork carries its name.
    if shape == Shape::Square {
        return;
    }
    let width = rect.w - 8.;
    let title_style = text(21., if focused { 600 } else { 500 }, 0.);
    out.text(
        clamp_lines(assets, &film.title, title_style, width, 1),
        Rect::new(rect.x + 4., rect.y + rect.h + 14., width, 28.),
        title_style,
        if focused { WHITE } else { c(0xeeeeee, 0.73) },
        false,
    );
    let below = Rect::new(rect.x + 4., rect.y + rect.h + 44., width, 24.);
    if film.kind == Kind::Page {
        // How many films a collection holds, as the Channel shows it.
        if !film.year.is_empty() {
            out.text(
                film.year.to_uppercase(),
                below,
                text(15.5, 650, 0.12),
                c(GOLD, if focused { 1. } else { 0.85 }),
                false,
            );
        }
        return;
    }
    let details = film.details();
    if !details.is_empty() {
        out.text(
            details,
            below,
            text(17., 450, 0.),
            c(0xeeeeee, if focused { 0.7 } else { 0.5 }),
            false,
        );
    }
}

/// The feature across the top of a page: its still, cropped to the card and darkened on the
/// left behind its name and what the Channel says about it.
#[allow(clippy::too_many_arguments)]
fn hero(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    row: &Row,
    film: &Film,
    rect: Rect,
    clip: Rect,
    focused: bool,
) {
    if focused {
        out.shadow(rect, RADIUS, 40., 12., 0.5);
    }
    out.shape(rect, RADIUS, c(0x1b1f24, 1.));
    // Inside the card and the rows' own clip.
    let top = rect.y.max(clip.y);
    let bottom = (rect.y + rect.h).min(clip.y + clip.h);
    if bottom > top {
        out.draw.push(Draw::Clip(Some(Rect::new(
            rect.x,
            top,
            rect.w,
            bottom - top,
        ))));
        if let Some(image) = state.criterion.art(Shape::Hero, film) {
            // 16:9 artwork over a wider card: keep its upper part, where faces are.
            let height = rect.w * 9. / 16.;
            let shade = if focused { 1. } else { 0.82 };
            out.draw.push(Draw::Camera(
                image.clone(),
                Rect::new(rect.x, rect.y - (height - rect.h) * 0.3, rect.w, height),
                0.,
                false,
                [shade, shade, shade, 1.],
            ));
        }
        // Shade the left side for the text.
        const BAND: f32 = 20.;
        let bands = 50;
        for index in 0..bands {
            let t = (index as f32 + 0.5) / bands as f32;
            let eased = t * t * (3. - 2. * t);
            out.shape(
                Rect::new(rect.x + index as f32 * BAND, rect.y, BAND, rect.h),
                0.,
                c(BACKDROP, 0.9 * (1. - eased)),
            );
        }
        let x = rect.x + 56.;
        let width = 760.;
        let title_style = text(54., 650, -0.02).leading(1.08);
        let title = clamp_lines(assets, &film.title, title_style, width, 2);
        let title_h =
            assets.lines(&title, title_style, width).min(2) as f32 * title_style.size * 1.08;
        let body = text(22., 450, 0.).leading(1.42);
        let blurb = clamp_lines(assets, &row.text, body, width, 3);
        let blurb_h = if row.text.is_empty() {
            0.
        } else {
            assets.lines(&blurb, body, width).min(3) as f32 * body.size * body.line_height
        };
        // The block sits on the card's lower left.
        let mut y = rect.y + rect.h - 64. - blurb_h - title_h - 46.;
        out.text(
            if film.kind == Kind::Page {
                "FEATURED COLLECTION"
            } else {
                "FEATURED"
            },
            Rect::new(x, y, width, 24.),
            text(16., 650, 0.14),
            c(GOLD, 1.),
            false,
        );
        y += 34.;
        out.text(
            title,
            Rect::new(x, y, width, title_h + 8.),
            title_style,
            WHITE,
            false,
        );
        y += title_h + 16.;
        if !row.text.is_empty() {
            out.text(
                blurb,
                Rect::new(x, y, width, blurb_h + 4.),
                body,
                c(0xffffff, 0.82),
                false,
            );
        }
        out.draw.push(Draw::Clip(Some(clip)));
    }
    out.border(rect, RADIUS, 1., c(0xffffff, 0.08));
    if focused {
        out.ring(rect, RADIUS);
    }
}

// ---- Detail page ----------------------------------------------------------------------------

/// The text column's width, over the backdrop's darkened left side.
const DETAIL_W: f32 = 860.;
/// A series' episode cards, and where their row sits: under the text, across the screen. The
/// text above it is raised by as much, so its heading clears the cast.
const EPISODE: (f32, f32) = (300., 169.);
const EPISODES_TOP: f32 = 806.;
const EPISODES_ROOM: f32 = 80.;

/// A film's page, after the Channel's own (director above the title, year and running time,
/// the synopsis, then who stars) laid out like HBO Max's and Netflix's title pages on TV: the
/// film's still across the screen, darkened behind the text, and Play first.
fn detail_page(out: &mut Scene, state: &State, assets: &Assets, detail: &Detail) {
    let language = state.preferences.language;
    let from = out.draw.len();
    let film = &detail.film;
    let screen = Rect::new(0., 0., 1920., 1080.);
    // The backdrop, or the card's smaller artwork until it arrives.
    let still = detail
        .hero
        .as_ref()
        .or_else(|| state.criterion.images.get(&film.id));
    if let Some(image) = still {
        out.draw.push(Draw::Camera(
            image.clone(),
            screen,
            0.,
            false,
            [0.9, 0.9, 0.9, 1.],
        ));
    }
    // Shade the left side for the text, and the bottom edge into the backdrop colour.
    side_scrim(out, 0., 1340., 0.96, 0.);
    out.draw.push(Draw::RoundedGradient(
        Rect::new(0., 620., 1920., 460.),
        0.,
        c(BACKDROP, 0.),
        c(BACKDROP, 0.94),
    ));
    out.draw.push(Draw::RoundedGradient(
        Rect::new(0., 0., 1920., 220.),
        0.,
        c(BACKDROP, 0.55),
        c(BACKDROP, 0.),
    ));
    out.draw.push(Draw::TintedImage(
        assets.path("logos/criterion.lvec"),
        Rect::new(LEFT, 60., 46., 46.),
        0.,
        true,
        c(0xffffff, 0.92),
    ));

    let details = detail.details.as_ref();
    let episodes = detail.episodes();
    let x = LEFT;
    let title_style = text(76., 650, -0.025).leading(1.05);
    let title_lines = assets.lines(&film.title, title_style, DETAIL_W).min(2);
    let title_h = title_lines as f32 * title_style.size * title_style.line_height;
    // The block ends near the bottom; the title sits higher when it takes two lines, and
    // higher again over a series' episodes, which take the room below.
    let raised = if episodes.is_empty() {
        0.
    } else {
        EPISODES_ROOM
    };
    let mut y = 330. - (title_h - 80.).max(0.) - raised;

    // Director, small and spaced, above the title as on the Channel.
    if let Some(director) = details.filter(|d| !d.directors.is_empty()) {
        out.text(
            director.directors.join(", ").to_uppercase(),
            Rect::new(x, y, DETAIL_W, 30.),
            text(21., 600, 0.14),
            c(0xffffff, 0.72),
            false,
        );
    }
    y += 44.;
    out.text(
        clamp_lines(assets, &film.title, title_style, DETAIL_W, 2),
        Rect::new(x, y, DETAIL_W, title_h + 8.),
        title_style,
        WHITE,
        false,
    );
    y += title_h + 22.;

    // Year · running time · genres · country.
    let year = Some(film.year.as_str())
        .filter(|year| !year.is_empty())
        .or(details.map(|d| d.year.as_str()));
    let length = Some(film.length.as_str())
        .filter(|length| !length.is_empty())
        .or(details.map(|d| d.length.as_str()));
    let mut facts: Vec<String> = [year, length]
        .into_iter()
        .flatten()
        .filter(|fact| !fact.is_empty())
        .map(str::to_owned)
        .collect();
    if let Some(details) = details {
        if !details.genres.is_empty() {
            facts.push(
                details
                    .genres
                    .iter()
                    .take(2)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        if let Some(country) = details.countries.first() {
            facts.push(country.clone());
        }
    }
    out.text(
        facts.join("  ·  "),
        Rect::new(x, y, DETAIL_W, 32.),
        text(23., 500, 0.),
        c(0xffffff, 0.78),
        false,
    );
    y += 64.;

    // Play: the white button streaming services lead with.
    let label = language.t("play");
    let style = text(24., 650, -0.01);
    let width = assets.width(label, style) + 128.;
    let play = Rect::new(x, y, width.max(210.), 68.);
    let focused = state.focus == Target::CriterionPlay;
    if focused {
        out.shadow(play, 14., 30., 8., 0.45);
    }
    out.shape(
        play,
        14.,
        if focused {
            c(0xffffff, 1.)
        } else {
            c(0xffffff, 0.16)
        },
    );
    if focused {
        out.ring(play, 14.);
    }
    let ink = if focused { c(0x111317, 1.) } else { WHITE };
    out.icon(
        assets,
        "play",
        Rect::new(play.x + 34., play.y + 20., 28., 28.),
        ink,
    );
    out.text(
        label,
        Rect::new(play.x + 76., play.y + 18., play.w - 96., 34.),
        style,
        ink,
        false,
    );
    out.control(Target::CriterionPlay, play, false);
    y += play.h + 44.;

    // The synopsis, then who stars in it. A series' is cut shorter: its episodes take the
    // room below.
    let body = text(24., 450, 0.).leading(1.42);
    match details {
        Some(details) if !details.synopsis.is_empty() => {
            let lines = match (episodes.is_empty(), details.cast.is_empty()) {
                (false, _) => 3,
                (true, true) => 6,
                (true, false) => 5,
            };
            let synopsis = clamp_lines(assets, &details.synopsis, body, DETAIL_W, lines);
            let shown = assets.lines(&synopsis, body, DETAIL_W).min(lines);
            let h = shown as f32 * body.size * body.line_height;
            out.text(
                synopsis,
                Rect::new(x, y, DETAIL_W, h + 4.),
                body,
                c(0xffffff, 0.84),
                false,
            );
            y += h + 22.;
        }
        _ if detail.details.is_none() && !detail.failed => {
            // Loading: faint lines where the synopsis will be.
            for (line, w) in [1., 0.94, 0.62].into_iter().enumerate() {
                out.shape(
                    Rect::new(x, y + 8. + line as f32 * 34., DETAIL_W * w, 16.),
                    8.,
                    c(0xffffff, 0.07),
                );
            }
        }
        _ => {}
    }
    if let Some(details) = details.filter(|d| !d.cast.is_empty()) {
        let label = language.t("starring");
        let label_style = text(21., 600, 0.);
        let label_w = assets.width(label, label_style) + 12.;
        out.text(
            label,
            Rect::new(x, y + 1., label_w, 30.),
            label_style,
            c(0xffffff, 0.5),
            false,
        );
        out.text(
            clamp_lines(
                assets,
                &details.cast.join(", "),
                text(21., 500, 0.),
                DETAIL_W - label_w,
                1,
            ),
            Rect::new(x + label_w, y + 1., DETAIL_W - label_w, 30.),
            text(21., 500, 0.),
            c(0xffffff, 0.78),
            false,
        );
    }
    if !episodes.is_empty() {
        episode_row(out, state, assets, detail, episodes);
    }
    if detail.shown < 1. {
        // Ease out: quick at first, settling gently.
        let t = 1. - (1. - detail.shown).powi(3);
        out.fade(from, t, 1.);
    }
}

/// A series' episodes under its details, as the Channel lists them ("S1 E1 · Arrival", then
/// how long it runs), gliding to keep the focused one on screen. OK on one plays it.
fn episode_row(
    out: &mut Scene,
    state: &State,
    assets: &Assets,
    detail: &Detail,
    episodes: &[Film],
) {
    let (w, h) = EPISODE;
    out.text(
        state.preferences.language.t("criterionEpisodes"),
        Rect::new(LEFT, EPISODES_TOP - 46., 1920. - 2. * LEFT, 34.),
        text(24., 600, -0.01),
        c(0xffffff, 0.9),
        false,
    );
    // Focus rings reach past the cards; the clip keeps the text above them untouched.
    let clip = Rect::new(0., EPISODES_TOP - 12., 1920., 1080. - EPISODES_TOP + 12.);
    out.draw.push(Draw::Clip(Some(clip)));
    let scroll = detail.scroll_episode;
    let first = scroll.floor().max(0.) as usize;
    // One card past the last full one shows the row goes on.
    let shown = first.saturating_sub(1)..(first + EPISODES_VISIBLE + 2).min(episodes.len());
    for index in shown {
        let rect = Rect::new(
            LEFT + (index as f32 - scroll) * (w + GAP),
            EPISODES_TOP,
            w,
            h,
        );
        if rect.x + rect.w < 0. || rect.x > 1920. {
            continue;
        }
        let focused = state.focus == Target::CriterionEpisode(index);
        tile(
            out,
            state,
            assets,
            Shape::Wide,
            &episodes[index],
            rect,
            focused,
        );
        out.control(
            Target::CriterionEpisode(index),
            Rect::new(rect.x, rect.y, rect.w, rect.h + Shape::Wide.caption()),
            false,
        );
    }
    out.draw.push(Draw::Clip(None));
}

/// A horizontal fade in the backdrop colour from `alpha_from` at `x0` to `alpha_to` at `x1`,
/// drawn as narrow bands: the renderer's gradients run top to bottom.
fn side_scrim(out: &mut Scene, x0: f32, x1: f32, alpha_from: f32, alpha_to: f32) {
    // Whole-pixel bands that neither overlap nor leave gaps once snapped.
    const BAND: f32 = 20.;
    let bands = ((x1 - x0) / BAND).ceil() as usize;
    for index in 0..bands {
        let t = (index as f32 + 0.5) / bands as f32;
        // Smoothstep, so the fade has no visible edge at either end.
        let eased = t * t * (3. - 2. * t);
        let alpha = alpha_from + (alpha_to - alpha_from) * eased;
        out.shape(
            Rect::new(x0 + index as f32 * BAND, 0., BAND, 1080.),
            0.,
            c(BACKDROP, alpha),
        );
    }
}
