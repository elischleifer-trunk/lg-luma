//! The Criterion Channel screen: rows of films on the Channel, browsed with the remote like any
//! other Luma screen. Choosing a film opens it in Luma's Criterion player (`criterion/`), a small
//! web app that loads the Channel's web player full screen and signs in with the account Home
//! Assistant holds (see `criterion_account`).
//!
//! The Channel has no public API. A worker reads its public pages, which need no sign-in, and
//! the screen shows them as the Channel lays them out:
//! - The home page's rows, in the Channel's own shapes: the hero across the top with what the
//!   Channel says about it, 16:9 stills ("Neonoir", "Leaving November 30"), posters ("Fresh
//!   from Theaters"), Criterion Collection edition covers and square Browse tiles. Then a row
//!   for every collection it features there ("Starring Gene Tierney"), read from the
//!   collection's page. They are refreshed twice a day.
//! - Collections, categories and browse pages are cards too, with how many films they hold. OK
//!   opens one as a page of its own rows, under its name and description; pages open inside
//!   pages, and Back returns to the card. A row drawn from a larger category ends with
//!   "See more", which opens all of it. Pages are read when opened and kept for half a day.
//!
//! - Series are cards like films. Their page lists their episodes, which the detail page
//!   shows as a row of its own; OK on one plays it, and Play starts the first. Episodes have
//!   no page on the Channel, so they play on their series' page (`?play=1&mediaId=<id>`),
//!   which is what the Channel's own episode cards do.
//!
//! Extras and promotions are left out. The pages' class names are generated and change
//! between deployments; parsing relies only on their stable parts: `<section>`s, `<h2>`
//! headings, lists whose class ends in `_rail` or `_grid`, `--card-aspect-ratio`, the
//! `/films/<id>/<slug>` and `/series/<id>/<slug>` links, page links, the card titles' element
//! IDs, the episode cards' `data-mediaid`, and a few class suffixes (`_metaLeft`,
//! `_metaRight`, `_metaFilmCount`, `_metaRow`, `_episodeList`, `_body`, `_description`).
//! Artwork comes from the Channel's video host by film, series or episode ID, or for tiles
//! and heroes from the Channel's own image host.
//!
//! Luma's search partners fill in when their keys are stored (Settings → Search, or Home
//! Assistant):
//! - TMDB lists the Channel's whole catalog by its watch-provider data, for search. When the
//!   Channel's pages cannot be read, it also gives the rows: Popular, Top Rated, Recently
//!   Released and a row per genre. It lists films only, and only part of those: its
//!   watch-provider data gives four Criterion series in all.
//! - Movie of the Night, whose quota is small, is asked only when a film TMDB listed is chosen,
//!   for the film's page on the Channel. Links are kept for a month. Without one, the player
//!   opens the Channel's search for the title.
//!
//! Neither knows the Channel's catalogue in full, and its own pages link only part of it: a
//! series such as *The Prisoner* is on no row, category or collection, though the Channel
//! carries it. So search also asks the Channel's own search once typing pauses
//! ([`parse_found`], `/api/search`, the request its web client makes), and searches what it
//! answers beside the rows and the catalog. The reply is kept for an hour (`FOUND_FRESH`),
//! under a key the Search tab shares, so one request serves both screens.
//!
//! OK on a film opens its detail page. Its details come from the film's Channel page
//! (schema.org data and the synopsis) when that is known, else from TMDB; Play opens the player.
use crate::cameras::Frame;
use crate::openapi::{Http, Query};
use crate::relevance::Words;
use crate::search_cache::DiskCache;
use crate::state::{Direction, Effect, Overlay, State, Target};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant, SystemTime},
};

/// Luma's built-in tile for this screen.
pub const APP: &str = "luma.criterion";
/// The player web app that films open in.
pub const PLAYER: &str = "com.ecklf.luma.criterion";
pub const ORIGIN: &str = "https://www.criterionchannel.com";
/// What `deeplink` calls the Channel.
pub const SERVICE: &str = "criterion";
/// Card artwork, decoded at card size: 16:9.
pub const IMAGE_SIZE: (u32, u32) = (400, 225);
/// The home page is about 1 MB.
const PAGE_LIMIT: u64 = 6 * 1024 * 1024;
/// Rows change a few times a week; the copy on disk is used as is for this long.
const FRESH: Duration = Duration::from_secs(12 * 3600);
/// After that, it still fills the screen while a new copy loads, or when the Channel is away.
const STALE: Duration = Duration::from_secs(30 * 24 * 3600);
/// The Channel's search, kept briefly: what it carries changes with its licences, and a
/// query typed again within the hour is the same search.
pub const FOUND_FRESH: Duration = Duration::from_secs(3600);
const CACHE_KEY: &str = "criterion:rows";
/// A film's page on the Channel, found with Movie of the Night, rarely changes.
const LINK_AGE: Duration = Duration::from_secs(30 * 24 * 3600);
/// Movie of the Night lists Criterion's US catalog.
const COUNTRY: &str = "us";
const TMDB_IMAGES: &str = "https://image.tmdb.org/t/p/w780";
/// The detail page's backdrop: TMDB's larger size of the same image.
const TMDB_HERO: &str = "https://image.tmdb.org/t/p/w1280";
/// The Channel's video host. Its older `cdn.jwplayer.com/v2` address now redirects here, and
/// images are fetched without following redirects.
/// Luma names itself, as its other requests to the Channel do.
const AGENT: &str = "Mozilla/5.0 (Web0S; Linux) LumaNative";
const JW_IMAGES: &str = "https://img.jwplayer.com/v1/media";
const JW_IMAGES_OLD: &str = "https://cdn.jwplayer.com/v2/media";
/// The detail page's backdrop, decoded at most this size and stretched to the screen.
pub const HERO_SIZE: (u32, u32) = (1280, 720);
/// A film's details rarely change.
const DETAILS_AGE: Duration = Duration::from_secs(7 * 24 * 3600);
const SYNOPSIS_LIMIT: usize = 1200;
const ROW_LIMIT: usize = 40;
/// Every collection the Channel features gets a row of its own, about 20 of them, each read
/// from a page of about 70 KB. This only bounds a page that lists far more than that.
const COLLECTION_LIMIT: usize = 40;
const FILM_LIMIT: usize = 100;
/// Episodes kept from a series' page: more than the longest series the Channel carries.
const EPISODE_LIMIT: usize = 200;
/// Results of the Channel's own search read, and kept: a query matches loosely ("the
/// prisoner" matches every "the ... the ..."), so the Channel's order is trusted and the
/// tail dropped.
const FOUND_READ: usize = 200;
/// Typing pauses this long before the Channel is asked, and a query shorter than this many
/// characters is not asked at all: the rows and the catalog answer those on their own.
const FOUND_DEBOUNCE: Duration = Duration::from_millis(400);
const FOUND_MIN: usize = 3;
/// Answers from the Channel kept for this visit, oldest dropped first.
const FOUND_KEPT: usize = 8;
const FOUND_LIMIT: usize = 40;
/// Episode cards on screen at once on a series' detail page.
pub const EPISODES_VISIBLE: usize = 5;
const CATALOG_KEY: &str = "criterion:catalog";
/// The whole catalog is 160-odd TMDB pages, so it is fetched at most once a day.
const CATALOG_FRESH: Duration = Duration::from_secs(24 * 3600);
/// TMDB serves no page past 500.
const CATALOG_PAGES: u64 = 500;
/// Search results shown, best first.
pub const RESULT_LIMIT: usize = 48;
const PEOPLE_KEY: &str = "criterion:people";
/// A film's directors and top-billed cast that search knows.
const DIRECTOR_LIMIT: usize = 3;
const CAST_LIMIT: usize = 6;
/// Directors and actors given a row of their own in search results.
pub const PEOPLE_LIMIT: usize = 6;
/// Films whose credits are read from TMDB at once: well under its 50 requests a second.
const CREDIT_WORKERS: usize = 3;
/// Credits read are kept, and searched, this often while the rest are read.
const CREDITS_KEPT_EVERY: usize = 400;
/// TMDB away or refusing: the rest wait for the next visit.
const CREDIT_FAILURES: usize = 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Film {
    /// Unique among the rows: the Channel's 8-character film ID, or `tmdb` and TMDB's ID.
    pub id: String,
    pub title: String,
    /// Year and running time, as far as they are known.
    pub year: String,
    pub length: String,
    /// The film's page on the Channel, when known; TMDB films find it when chosen.
    pub link: Option<String>,
    /// TMDB's ID, for finding the film's page with Movie of the Night.
    pub tmdb: Option<u64>,
    /// Artwork in the shape of the row the card is in.
    pub image: String,
    /// What OK opens: the film's page, or a page of the Channel.
    #[serde(default)]
    pub kind: Kind,
}

/// What a card is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Film,
    /// A series on the Channel: its `link` is its page, and its detail page lists the
    /// episodes that page holds.
    Series,
    /// One episode of a series. Episodes have no page of their own on the Channel, so its
    /// `link` is its series' page with the parameters that start it ([`episode_link`]), and
    /// its `title` is the Channel's own label for it ("S1 E1 · Arrival"). Episodes are only
    /// ever on a series' detail page, never in a row.
    Episode,
    /// A collection, a category or another page of the Channel, which opens as rows of its
    /// own. Its `link` is that page and its `year` says how much it holds ("5 Films").
    Page,
}

impl Kind {
    /// Whether the card is something to watch, rather than a page of rows to open.
    fn watchable(self) -> bool {
        matches!(self, Self::Film | Self::Series | Self::Episode)
    }
}

/// How a row's cards are drawn, after the Channel's own: its rows differ in shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// 16:9 stills.
    #[default]
    Wide,
    /// 2:3 theatrical posters.
    Poster,
    /// Criterion Collection edition covers.
    Edition,
    /// Square tiles whose artwork carries their name.
    Square,
    /// The feature across the top of a page: one card, the width of the screen.
    Hero,
}

/// The space between cards.
pub const GAP: f32 = 32.;
/// A row's heading, above its cards.
pub const HEADING: f32 = 48.;

impl Shape {
    /// A card's size on the 1920×1080 screen.
    pub fn card(self) -> (f32, f32) {
        match self {
            Self::Wide => (IMAGE_SIZE.0 as f32, IMAGE_SIZE.1 as f32),
            Self::Poster => (320., 480.),
            Self::Edition => (320., 398.),
            Self::Square => (320., 320.),
            Self::Hero => (1728., 520.),
        }
    }

    /// Cards on screen at once; the row scrolls to keep the focused card inside them.
    pub fn visible(self) -> usize {
        match self {
            Self::Wide => VISIBLE_CARDS,
            Self::Hero => 1,
            _ => 5,
        }
    }

    /// The room under a card for its title and details.
    pub fn caption(self) -> f32 {
        match self {
            Self::Square | Self::Hero => 36.,
            _ => 84.,
        }
    }

    /// The largest size artwork is decoded to. The hero's is 16:9 and cropped to its card.
    pub fn decode(self) -> (u32, u32) {
        match self {
            Self::Hero => (1728, 972),
            _ => (self.card().0 as u32, self.card().1 as u32),
        }
    }
}

impl Film {
    /// "1944 · 1 hr 28 min", or whichever of them the card has.
    pub fn details(&self) -> String {
        [self.year.as_str(), self.length.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// Wide artwork for the detail page's backdrop.
    pub fn hero(&self) -> String {
        if let Some(path) = self.image.strip_prefix(TMDB_IMAGES) {
            return format!("{TMDB_HERO}{path}");
        }
        if valid_id(&self.id) && self.card_image().starts_with(JW_IMAGES) {
            return format!(
                "{JW_IMAGES}/{}/images/hero_wide.webp?fallback=default_16x9&width=1280",
                self.id
            );
        }
        self.card_image()
    }

    /// The card's artwork, at the video host's current address: rows cached before it moved
    /// still name the old one.
    pub fn card_image(&self) -> String {
        match self.image.strip_prefix(JW_IMAGES_OLD) {
            Some(rest) => format!("{JW_IMAGES}{rest}"),
            None => self.image.clone(),
        }
    }
}

/// What the detail page says about a film beyond its card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Details {
    pub directors: Vec<String>,
    pub cast: Vec<String>,
    pub genres: Vec<String>,
    pub countries: Vec<String>,
    pub synopsis: String,
    /// Filled in when the card lacked them.
    pub year: String,
    /// A film's running time; a series' episode count, as the Channel writes it under its
    /// name ("17 Episodes").
    pub length: String,
    /// A series' episodes, in the order its page lists them; empty for a film. Kept with the
    /// rest of its details, so a page read once opens from disk.
    #[serde(default)]
    pub episodes: Vec<Film>,
}

impl Details {
    fn is_empty(&self) -> bool {
        self.synopsis.is_empty()
            && self.directors.is_empty()
            && self.cast.is_empty()
            && self.episodes.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub title: String,
    pub films: Vec<Film>,
    #[serde(default)]
    pub shape: Shape,
    /// What the Channel says about the row: the blurb over a hero.
    #[serde(default)]
    pub text: String,
}

impl Row {
    /// The room above the cards: the heading's, or a little air over an untitled row (a
    /// hero, or a further row of a grid).
    pub fn heading(&self) -> f32 {
        if self.title.is_empty() || self.shape == Shape::Hero {
            0.
        } else {
            HEADING
        }
    }

    /// The row's whole height.
    pub fn height(&self) -> f32 {
        self.heading() + self.shape.card().1 + self.shape.caption()
    }

    /// A row of 16:9 cards.
    pub fn new(title: impl Into<String>, films: Vec<Film>) -> Self {
        Self {
            title: title.into(),
            films,
            shape: Shape::Wide,
            text: String::new(),
        }
    }
}

// ---- Parsing --------------------------------------------------------------------------------

/// The rows of a page of the Channel, in page order: its hero, then each list of cards under
/// its heading, in the list's own shape. A list holds films, series and the Channel's pages
/// (collections, categories); extras and promotions are left out, and so is a list
/// left with fewer than two cards. A row whose heading links to all of it ends with a
/// "See more" card. A grid of films (a collection's or a category's) becomes untitled rows.
pub fn parse(html: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    for chunk in html.split("<section").skip(1) {
        // What follows a section belongs to no heading: a collection's grid of films.
        let (section, after) = chunk.split_once("</section>").unwrap_or((chunk, ""));
        if section.contains(r#"aria-roledescription="carousel""#) {
            rows.extend(hero(section, html));
        }
        for (part, headed) in [(section, true), (after, false)] {
            let mut rest = part;
            while let Some((context, body, grid, tail)) = next_list(rest) {
                rest = tail;
                list_rows(&mut rows, if headed { context } else { "" }, body, grid);
            }
        }
        if rows.len() >= ROW_LIMIT {
            rows.truncate(ROW_LIMIT);
            break;
        }
    }
    rows
}

/// The next list of cards in `html`: what precedes it (its heading), its items, whether it is
/// a grid rather than a rail, and what follows it. The lists' class names end in `_rail` or
/// `_grid` after a generated prefix.
fn next_list(html: &str) -> Option<(&str, &str, bool, &str)> {
    let mut from = 0;
    loop {
        let start = from + html[from..].find(r#"<ul class=""#)?;
        let class_start = start + r#"<ul class=""#.len();
        let class_end = class_start + html[class_start..].find('"')?;
        let class = &html[class_start..class_end];
        let (rail, grid) = (
            class.split(' ').any(|name| name.ends_with("_rail")),
            class.split(' ').any(|name| name.ends_with("_grid")),
        );
        if !rail && !grid {
            from = class_end;
            continue;
        }
        let end = class_end
            + html[class_end..]
                .find("</ul>")
                .unwrap_or(html.len() - class_end);
        return Some((&html[..start], &html[class_end..end], grid, &html[end..]));
    }
}

/// Adds the rows a list makes.
fn list_rows(rows: &mut Vec<Row>, context: &str, body: &str, grid: bool) {
    let shape = shape(context);
    let mut films = cards(body, shape);
    if films.len() < 2 {
        return;
    }
    let pages = films.iter().all(|film| film.kind == Kind::Page);
    let title = heading(context).unwrap_or_else(|| {
        // The Channel's tiles and its grid of categories have no heading of their own.
        match (pages, shape) {
            (true, Shape::Square) => "Browse".to_owned(),
            (true, _) => "Categories".to_owned(),
            _ => String::new(),
        }
    });
    if grid && !pages {
        for (index, films) in films.chunks(shape.visible()).enumerate() {
            rows.push(Row {
                title: if index == 0 {
                    title.clone()
                } else {
                    String::new()
                },
                films: films.to_vec(),
                shape,
                text: String::new(),
            });
        }
        return;
    }
    // "See more", beside the heading: the page with everything in the row.
    if let Some((link, id)) = context
        .find("</h2>")
        .and_then(|end| href(&context[end..]))
        .and_then(page_link)
    {
        films.push(Film {
            id: format!("more-{id}"),
            title: "See more".into(),
            year: String::new(),
            length: String::new(),
            link: Some(link),
            tmdb: None,
            image: String::new(),
            kind: Kind::Page,
        });
    }
    rows.push(Row {
        title,
        films,
        shape,
        text: String::new(),
    });
}

/// The shape of the list `context` introduces, by its cards' height as a percentage of their
/// width (`--card-aspect-ratio:150`).
fn shape(context: &str) -> Shape {
    let marker = "--card-aspect-ratio:";
    let ratio = context.rfind(marker).and_then(|start| {
        let text = &context[start + marker.len()..];
        let end = text
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(text.len());
        text[..end].parse::<f32>().ok()
    });
    match ratio {
        Some(ratio) if ratio >= 140. => Shape::Poster,
        Some(ratio) if ratio >= 110. => Shape::Edition,
        Some(ratio) if ratio >= 90. => Shape::Square,
        _ => Shape::Wide,
    }
}

/// The first link in `html`.
fn href(html: &str) -> Option<&str> {
    let start = html.find(r#"href=""#)? + r#"href=""#.len();
    let end = start + html[start..].find('"')?;
    Some(&html[start..end])
}

/// A link to something a card opens a detail page for: a film's page or a series'. Its
/// address, ID and which of the two it is.
fn watch_link(link: &str) -> Option<(String, &str, Kind)> {
    let path = link.strip_prefix(ORIGIN).unwrap_or(link);
    let (prefix, kind) = [("/films/", Kind::Film), ("/series/", Kind::Series)]
        .into_iter()
        .find(|(prefix, _)| path.starts_with(prefix))?;
    let (id, slug) = path[prefix.len()..].split_once('/')?;
    (valid_id(id) && valid_slug(slug)).then(|| (format!("{ORIGIN}{prefix}{id}/{slug}"), id, kind))
}

/// What the player opens to play an episode: its series' page, which the Channel starts the
/// episode on at once (`play=1`, the parameters its own episode cards use).
pub fn episode_link(series: &str, media: &str) -> String {
    format!("{series}?play=1&mediaId={media}")
}

/// A link to a page of the Channel that opens as rows: its address and an ID for its card.
fn page_link(link: &str) -> Option<(String, String)> {
    let path = link.strip_prefix(ORIGIN).unwrap_or(link);
    if path == "/new" {
        return Some((format!("{ORIGIN}/new"), "new".into()));
    }
    if let Some(slug) = path.strip_prefix("/discover/") {
        return valid_slug(slug).then(|| {
            (
                format!("{ORIGIN}/discover/{slug}"),
                format!("discover-{slug}"),
            )
        });
    }
    let (kind, rest) = ["/collections/", "/categories/"]
        .into_iter()
        .find_map(|kind| Some((kind, path.strip_prefix(kind)?)))?;
    let (id, slug) = rest.split_once('/')?;
    (valid_id(id) && valid_slug(slug))
        .then(|| (format!("{ORIGIN}{kind}{id}/{slug}"), id.to_owned()))
}

/// Whether `link` is a page [`Service::open`] may read.
pub fn opens(link: &str) -> bool {
    link.starts_with(ORIGIN) && page_link(link).is_some_and(|(page, _)| page == link)
}

/// Artwork the Channel serves itself (tiles and heroes), at `width`: its addresses end in
/// `_<width>x0.webp`. Anything but a plain address there is refused.
fn own_image(html: &str, width: u32) -> Option<String> {
    let marker = r#"data-src="https://cc.criterion.com/uploads/"#;
    let start = html.find(marker)? + r#"data-src=""#.len();
    let end = start + html[start..].find('"')?;
    let url = &html[start..end];
    if url.len() > 400
        || !url
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/:._-".contains(&b))
        || url.contains("..")
    {
        return None;
    }
    let (stem, size) = url.rsplit_once('_')?;
    let wanted = format!("_{width}x0.webp");
    Some(if size.ends_with("x0.webp") {
        format!("{stem}{wanted}")
    } else {
        url.to_owned()
    })
}

/// The Channel's own search for a query, as cards. The Channel indexes its whole catalog,
/// which its pages link only a part of: a series such as *The Prisoner* is on none of the
/// rows, categories or collections, so only this finds it. Supplements (extras and trailers)
/// carry a `/supplements/` link, which [`watch_link`] drops, as the rows do.
pub fn parse_found(body: &str) -> Result<Vec<Film>, String> {
    let reply: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("The Criterion Channel's search: {e}"))?;
    let items = reply
        .get("playlist")
        .and_then(serde_json::Value::as_array)
        .ok_or("The Criterion Channel's search had no results list")?;
    let mut films = Vec::new();
    let mut seen = HashSet::new();
    for item in items.iter().take(FOUND_READ) {
        let Some((link, id, kind)) = item
            .get("deeplink")
            .and_then(|l| l.as_str())
            .and_then(watch_link)
        else {
            continue;
        };
        let title = item
            .get("title")
            .and_then(|t| t.as_str())
            .unwrap_or_default();
        if title.is_empty() || !seen.insert(id.to_owned()) {
            continue;
        }
        films.push(Film {
            id: id.into(),
            title: title.to_owned(),
            // "1967-01-01" for a series the Channel dates by its first year.
            year: item
                .get("release_date")
                .and_then(|d| d.as_str())
                .filter(|date| date.len() >= 4 && date[..4].bytes().all(|b| b.is_ascii_digit()))
                .map(|date| date[..4].to_owned())
                .unwrap_or_default(),
            length: String::new(),
            link: Some(link),
            tmdb: None,
            image: format!(
                "{JW_IMAGES}/{id}/images/regalia_16x9.webp?fallback=default_16x9&width=480"
            ),
            kind,
        });
        if films.len() == FOUND_LIMIT {
            break;
        }
    }
    Ok(films)
}

/// The Channel's search for a query, as the Channel's own client asks it.
pub fn found_url(query: &str) -> String {
    format!("{ORIGIN}/api/search?q={}", encoded(query))
}

/// The cards of a list, each once, in page order.
fn cards(body: &str, shape: Shape) -> Vec<Film> {
    let mut films: Vec<Film> = Vec::new();
    for item in body.split("<li").skip(1) {
        let Some(link) = href(item) else { continue };
        let film = if let Some((link, id, kind)) = watch_link(link) {
            let art = match shape {
                Shape::Poster => "default_2x3",
                Shape::Edition => "default_bluray",
                _ => "regalia_16x9",
            };
            card_title(item, id).map(|title| Film {
                id: id.into(),
                title,
                year: meta(item, "metaLeft"),
                length: meta(item, "metaRight"),
                link: Some(link),
                tmdb: None,
                image: format!(
                    "{JW_IMAGES}/{id}/images/{art}.webp?fallback=default_16x9&width=480"
                ),
                kind,
            })
        } else if let Some((link, id)) = page_link(link) {
            card_title(item, &id)
                .or_else(|| attribute(item, "alt"))
                .map(|title| Film {
                    title,
                    year: element_text(item, r#"_metaFilmCount">"#, "</div>").unwrap_or_default(),
                    length: String::new(),
                    link: Some(link),
                    tmdb: None,
                    image: own_image(item, 640).unwrap_or_else(|| {
                        format!(
                            "{JW_IMAGES}/{id}/images/regalia_16x9.webp?fallback=default_16x9&width=480"
                        )
                    }),
                    kind: Kind::Page,
                    id,
                })
        } else {
            None
        };
        let Some(film) = film else { continue };
        if films.iter().all(|other| other.id != film.id) {
            films.push(film);
            if films.len() == FILM_LIMIT {
                break;
            }
        }
    }
    films
}

/// The text of the first `name="…"` attribute in `html`.
fn attribute(html: &str, name: &str) -> Option<String> {
    let marker = format!(r#"{name}=""#);
    let start = html.find(&marker)? + marker.len();
    let end = start + html[start..].find('"')?;
    let text = clean(&html[start..end]);
    (!text.is_empty()).then_some(text)
}

/// The feature across the top of a page: its artwork, what the Channel says about it and the
/// film or page it opens. `page` is the whole page, where a card may name what it links to.
fn hero(section: &str, page: &str) -> Option<Row> {
    let link = href(section)?;
    let (link, id, kind) = match (watch_link(link), page_link(link)) {
        (Some((link, id, kind)), _) => (link, id.to_owned(), kind),
        (None, Some((link, id))) => (link, id, Kind::Page),
        _ => return None,
    };
    let image = own_image(section, 1920)?;
    // The slide's artwork is named after the film on some pages; else a card elsewhere on the
    // page names it; else its address does.
    let title = attribute(section, "alt")
        .filter(|alt| alt != "Slide" && alt != "Logo")
        .or_else(|| card_title(page, &id))
        .unwrap_or_else(|| {
            let slug = link.rsplit('/').next().unwrap_or_default();
            slug.split('-')
                .map(|word| {
                    let mut letters = word.chars();
                    letters
                        .next()
                        .map(|first| first.to_uppercase().chain(letters).collect::<String>())
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>()
                .join(" ")
        });
    Some(Row {
        title: String::new(),
        films: vec![Film {
            id,
            title,
            year: String::new(),
            length: String::new(),
            link: Some(link),
            tmdb: None,
            image,
            kind,
        }],
        shape: Shape::Hero,
        text: element_text(section, r#"_body">"#, "</div>").unwrap_or_default(),
    })
}

/// One of the Channel's collections: a director's films, a star's, a theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub title: String,
    /// Its page, which lists its films.
    pub link: String,
}

/// The collections the Channel features on its home page: the cards of the first row that
/// holds collections rather than films, in page order. The heading itself ("Featured
/// Collections") is not relied on.
fn featured(rows: &[Row]) -> Vec<Collection> {
    let collection = |film: &Film| {
        let link = film.link.clone().filter(|link| {
            film.kind == Kind::Page && link.starts_with(&format!("{ORIGIN}/collections/"))
        })?;
        Some(Collection {
            title: film.title.clone(),
            link,
        })
    };
    rows.iter()
        .filter(|row| row.shape == Shape::Wide && row.films.len() >= 2)
        .find_map(|row| row.films.iter().map(collection).collect::<Option<Vec<_>>>())
        .unwrap_or_default()
}

/// The films and series a page lists, each once.
fn listed_films(html: &str) -> Vec<Film> {
    let mut films: Vec<Film> = Vec::new();
    for film in parse(html).into_iter().flat_map(|row| row.films) {
        if film.kind.watchable() && films.iter().all(|other| other.id != film.id) {
            films.push(film);
        }
    }
    films
}

/// The Channel's own rows: its home page's, then a row for every collection it features there
/// that is not already one of them, so the rows follow the Channel as its features change.
/// `get` fetches a page of the Channel. A collection whose page fails or lists fewer than two
/// films is left out.
pub fn channel_rows(get: &dyn Fn(&str) -> Result<String, String>) -> Result<Refresh, String> {
    let home = get(&format!("{ORIGIN}/"))?;
    let mut rows = parse(&home);
    if !rows.iter().any(|row| row.shape != Shape::Hero) {
        return Err("The Criterion Channel page had no films".to_owned());
    }
    let mut fetched = 0;
    let mut complete = true;
    for collection in featured(&rows) {
        if fetched == COLLECTION_LIMIT {
            break;
        }
        let title = collection.title.to_lowercase();
        if rows.iter().any(|row| row.title.to_lowercase() == title) {
            continue;
        }
        fetched += 1;
        match get(&collection.link) {
            Ok(page) => {
                let films = listed_films(&page);
                if films.len() >= 2 {
                    rows.push(Row::new(collection.title, films));
                }
            }
            Err(error) => {
                complete = false;
                crate::telemetry::log_warn!("criterion", "{}: {error}", collection.title);
            }
        }
    }
    Ok(Refresh { rows, complete })
}

/// Rows read from the network, and whether every page they come from was read: rows missing
/// a collection whose page failed are shown, but read again at the next visit.
#[derive(Debug, PartialEq)]
pub struct Refresh {
    pub rows: Vec<Row>,
    pub complete: bool,
}

impl From<Vec<Row>> for Refresh {
    fn from(rows: Vec<Row>) -> Self {
        Self {
            rows,
            complete: true,
        }
    }
}

/// A page of the Channel opened from a card: a collection, a category, a browse page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub title: String,
    /// What the Channel says about it.
    pub text: String,
    pub rows: Vec<Row>,
}

/// A collection's, category's or browse page's rows, with its name and description.
pub fn parse_page(html: &str) -> Listing {
    let title = html
        .find("<h1")
        .and_then(|start| element_text(&html[start..], ">", "</h1>"))
        .map(|title| clean(&title))
        .unwrap_or_default();
    let text = html
        .find(r#"_description"#)
        .and_then(|start| element_text(&html[start..], ">", "</p>"))
        .map(|text| clean_up_to(&text, 600))
        .unwrap_or_default();
    Listing {
        title,
        text,
        rows: parse(html),
    }
}

fn heading(section: &str) -> Option<String> {
    let start = section.find("<h2")?;
    let open = start + section[start..].find('>')? + 1;
    let close = open + section[open..].find("</h2>")?;
    let text = clean(&section[open..close]);
    (!text.is_empty()).then_some(text)
}

/// A card's title: the text of its `playlist-card-title-<id>` element.
fn card_title(section: &str, id: &str) -> Option<String> {
    titled(section, &format!("playlist-card-title-{id}"))
}

/// The text of the element with this ID.
fn titled(section: &str, id: &str) -> Option<String> {
    let marker = format!(r#"id="{id}">"#);
    let start = section.find(&marker)? + marker.len();
    let end = start + section[start..].find('<')?;
    let title = clean(&section[start..end]);
    (!title.is_empty()).then_some(title)
}

/// The text of the element whose class ends in `name` (`Xfr99W_metaLeft`).
fn meta(card: &str, name: &str) -> String {
    let marker = format!(r#"_{name}">"#);
    card.find(&marker)
        .and_then(|start| {
            let start = start + marker.len();
            let end = start + card[start..].find('<')?;
            Some(clean(&card[start..end]))
        })
        .unwrap_or_default()
}

/// Whether this is an ID of the Channel's: the characters its films, series and episodes are
/// named by, in their addresses and in their artwork's.
pub fn valid_id(id: &str) -> bool {
    (6..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn valid_slug(slug: &str) -> bool {
    (1..=160).contains(&slug.len())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Text with HTML entities decoded and whitespace collapsed, at most 200 characters.
fn clean(text: &str) -> String {
    clean_up_to(text, 200)
}

/// Like [`clean`], at most `limit` characters.
fn clean_up_to(text: &str, limit: usize) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code).filter(|c| !c.is_control())
                }
            }?;
            Some((c, end + 1))
        });
        match decoded {
            Some((c, length)) => {
                out.push(c);
                rest = &rest[length..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}

/// Markup with its tags removed.
fn strip_tags(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            return out;
        };
        out.push(' ');
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

// ---- Film details ---------------------------------------------------------------------------

/// A film page's details: schema.org data in its `application/ld+json` scripts, which search
/// engines read and so stay put, and the long synopsis in the element whose class ends in
/// `_description` (the structured data has only a one-line one).
pub fn parse_details(html: &str) -> Details {
    let mut details = Details::default();
    let mut rest = html;
    while let Some(start) = rest.find("application/ld+json") {
        rest = &rest[start..];
        let Some(open) = rest.find('>') else { break };
        let Some(close) = rest.find("</script>") else {
            break;
        };
        if open < close
            && let Ok(json) = serde_json::from_str::<Value>(&rest[open + 1..close])
        {
            let graph = json["@graph"]
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![json]);
            for item in &graph {
                read_schema(item, &mut details);
            }
        }
        rest = &rest[close..];
    }
    if let Some(long) = element_text(html, r#"_description">"#, "</p>") {
        details.synopsis = long;
    }
    if details.directors.is_empty()
        && let Some(director) = element_text(html, r#"_secondLine">"#, "</div>")
    {
        details.directors.push(director);
    }
    details
}

/// A series' page: its details, with the episodes it lists and the count it shows under its
/// name. `link` is the series' page, which its episodes play on.
pub fn parse_series(html: &str, link: &str) -> Details {
    let mut details = parse_details(html);
    details.episodes = parse_episodes(html, link);
    // Under a series' name the Channel writes the year and how many episodes it holds, where
    // a film's page writes the year and its running time.
    for fact in meta_row(html) {
        if fact.contains("Episode") {
            details.length = fact;
        } else if details.year.is_empty()
            && fact.len() == 4
            && fact.bytes().all(|b| b.is_ascii_digit())
        {
            details.year = fact;
        }
    }
    details
}

/// The episodes a series' page lists, in its order. Each of its cards carries the episode's
/// video ID as `data-mediaid` and is titled as the Channel titles it ("S1 E1 · Arrival").
fn parse_episodes(html: &str, link: &str) -> Vec<Film> {
    let Some(list) = html.find("_episodeList") else {
        return Vec::new();
    };
    let mut episodes: Vec<Film> = Vec::new();
    for card in html[list..].split(r#"data-mediaid=""#).skip(1) {
        let Some(end) = card.find('"') else { continue };
        let id = &card[..end];
        if !valid_id(id) || episodes.iter().any(|episode| episode.id == id) {
            continue;
        }
        let Some(title) = titled(card, &format!("episode-card-title-{id}")) else {
            // The list is one run of episode cards; what follows it is another tab's
            // ("Categories", "Watch More"), whose cards are not episodes.
            break;
        };
        episodes.push(Film {
            id: id.to_owned(),
            title,
            year: String::new(),
            length: meta(card, "metaRight"),
            link: Some(episode_link(link, id)),
            tmdb: None,
            image: format!("{JW_IMAGES}/{id}/images/default_16x9.webp?width=480"),
            kind: Kind::Episode,
        });
        if episodes.len() == EPISODE_LIMIT {
            break;
        }
    }
    episodes
}

/// What the Channel writes under a title's name: a series' year and how many episodes it
/// holds ("1967", "17 Episodes").
fn meta_row(html: &str) -> Vec<String> {
    let Some(start) = html.find(r#"_metaRow">"#) else {
        return Vec::new();
    };
    let row = &html[start..];
    let row = &row[..row.find("</div>").unwrap_or(row.len())];
    row.split("<span")
        .skip(1)
        .filter_map(|span| {
            let text = clean(&strip_tags(&span[span.find('>')? + 1..]));
            (!text.is_empty()).then_some(text)
        })
        .collect()
}

fn read_schema(item: &Value, details: &mut Details) {
    let kind = item["@type"].as_str().unwrap_or_default();
    if kind != "Movie" && kind != "VideoObject" && kind != "TVSeries" {
        return;
    }
    let names = |value: &Value| -> Vec<String> {
        let list = match value {
            Value::Array(list) => list.clone(),
            Value::Null => vec![],
            other => vec![other.clone()],
        };
        list.iter()
            .filter_map(|entry| entry.as_str().or_else(|| entry["name"].as_str()))
            .map(clean)
            .filter(|name| !name.is_empty())
            .take(6)
            .collect()
    };
    let fill = |field: &mut Vec<String>, value: &Value| {
        if field.is_empty() {
            *field = names(value);
        }
    };
    fill(&mut details.directors, &item["director"]);
    fill(&mut details.cast, &item["actor"]);
    fill(&mut details.genres, &item["genre"]);
    fill(&mut details.countries, &item["countryOfOrigin"]);
    if details.synopsis.is_empty()
        && let Some(text) = item["description"].as_str()
    {
        details.synopsis = clean_up_to(text, SYNOPSIS_LIMIT);
    }
    if details.year.is_empty()
        && let Some(year) = item["datePublished"]
            .as_str()
            .and_then(|date| date.get(..4))
        && year.bytes().all(|b| b.is_ascii_digit())
    {
        details.year = year.into();
    }
    if details.length.is_empty()
        && let Some(minutes) = item["duration"].as_str().and_then(iso_minutes)
    {
        details.length = running_time(minutes);
    }
}

/// The text of the first element whose opening tag ends in `marker`, up to `end`.
fn element_text(html: &str, marker: &str, end: &str) -> Option<String> {
    let start = html.find(marker)? + marker.len();
    let stop = start + html[start..].find(end)?;
    let text = clean_up_to(&strip_tags(&html[start..stop]), SYNOPSIS_LIMIT);
    (!text.is_empty()).then_some(text)
}

/// Whole minutes in an ISO 8601 duration such as `PT1H38M20S`.
fn iso_minutes(duration: &str) -> Option<u32> {
    let mut rest = duration.strip_prefix("PT")?;
    let mut minutes: u32 = 0;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let value: u32 = rest[..digits].parse().ok()?;
        // The page is remote: a unit may be any character, and numbers any size.
        let unit = rest[digits..].chars().next()?;
        let add = match unit {
            'H' => value.checked_mul(60)?,
            'M' => value,
            'S' => 0,
            _ => return None,
        };
        minutes = minutes.checked_add(add)?;
        rest = &rest[digits + unit.len_utf8()..];
    }
    (minutes > 0).then_some(minutes)
}

/// "1 hr 38 min", as the Channel writes running times.
fn running_time(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} hr"),
        (h, m) => format!("{h} hr {m} min"),
    }
}

/// A film's details from TMDB, for films TMDB listed whose Channel page is not known yet.
pub fn tmdb_details(get: &TmdbGet, id: u64) -> Result<Details, String> {
    let movie = get(
        &format!("/3/movie/{id}"),
        &[("append_to_response", "credits".to_owned())],
    )?;
    let names = |list: &Value, filter: &dyn Fn(&Value) -> bool, limit: usize| -> Vec<String> {
        list.as_array()
            .into_iter()
            .flatten()
            .filter(|entry| filter(entry))
            .filter_map(|entry| entry["name"].as_str())
            .map(clean)
            .filter(|name| !name.is_empty())
            .take(limit)
            .collect()
    };
    let details = Details {
        directors: names(
            &movie["credits"]["crew"],
            &|entry| entry["job"] == "Director",
            3,
        ),
        cast: names(&movie["credits"]["cast"], &|_| true, 4),
        genres: names(&movie["genres"], &|_| true, 3),
        countries: names(&movie["production_countries"], &|_| true, 2),
        synopsis: clean_up_to(
            movie["overview"].as_str().unwrap_or_default(),
            SYNOPSIS_LIMIT,
        ),
        year: movie["release_date"]
            .as_str()
            .and_then(|date| date.get(..4))
            .filter(|year| year.bytes().all(|b| b.is_ascii_digit()))
            .unwrap_or_default()
            .into(),
        length: movie["runtime"]
            .as_u64()
            .filter(|&minutes| minutes > 0)
            .map(|minutes| running_time(minutes as u32))
            .unwrap_or_default(),
        // TMDB stands in for films only; series come from the Channel's own pages.
        episodes: Vec::new(),
    };
    if details.is_empty() {
        Err(format!("TMDB has no details for {id}"))
    } else {
        Ok(details)
    }
}

/// Whether a link is a film's page on the Channel.
fn film_page(link: &str) -> bool {
    link.strip_prefix(ORIGIN)
        .is_some_and(|path| path.starts_with("/films/"))
}

/// Whether a link is a series' page on the Channel.
fn series_page(link: &str) -> bool {
    link.strip_prefix(ORIGIN)
        .is_some_and(|path| path.starts_with("/series/"))
}

// ---- TMDB rows -------------------------------------------------------------------------------

/// The rows built from TMDB, beyond Popular: (title, discover parameters).
const TMDB_ROWS: &[(&str, &[(&str, &str)])] = &[
    (
        "Popular on the Criterion Channel",
        &[("sort_by", "popularity.desc")],
    ),
    (
        "Top Rated",
        &[("sort_by", "vote_average.desc"), ("vote_count.gte", "300")],
    ),
    (
        "Recently Released",
        &[
            ("sort_by", "primary_release_date.desc"),
            ("vote_count.gte", "20"),
        ],
    ),
    (
        "Drama",
        &[("sort_by", "popularity.desc"), ("with_genres", "18")],
    ),
    (
        "Comedy",
        &[("sort_by", "popularity.desc"), ("with_genres", "35")],
    ),
    (
        "Crime",
        &[("sort_by", "popularity.desc"), ("with_genres", "80")],
    ),
    (
        "Romance",
        &[("sort_by", "popularity.desc"), ("with_genres", "10749")],
    ),
    (
        "Horror",
        &[("sort_by", "popularity.desc"), ("with_genres", "27")],
    ),
    (
        "Science Fiction",
        &[("sort_by", "popularity.desc"), ("with_genres", "878")],
    ),
    (
        "Documentary",
        &[("sort_by", "popularity.desc"), ("with_genres", "99")],
    ),
    (
        "Animation",
        &[("sort_by", "popularity.desc"), ("with_genres", "16")],
    ),
];

/// A TMDB GET: path and query in, JSON out.
pub type TmdbGet<'a> = dyn Fn(&str, &[(&'static str, String)]) -> Result<Value, String> + 'a;

/// The Channel's TMDB watch-provider ID, found by name: TMDB does not document its IDs.
fn provider(get: &TmdbGet) -> Result<u64, String> {
    let list = get(
        "/3/watch/providers/movie",
        &[("watch_region", COUNTRY.to_uppercase())],
    )?;
    list["results"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|provider| {
            provider["provider_name"]
                .as_str()
                .is_some_and(|name| name.to_lowercase().contains("criterion"))
        })
        .and_then(|provider| provider["provider_id"].as_u64())
        .ok_or_else(|| "TMDB does not list the Criterion Channel".to_owned())
}

/// Rows of films TMDB lists on the Channel. Rows that fail or come back short are left out.
pub fn tmdb_rows(get: &TmdbGet) -> Result<Vec<Row>, String> {
    let provider = provider(get)?.to_string();
    let mut rows = Vec::new();
    let mut last_error = None;
    for (title, parameters) in TMDB_ROWS {
        let mut query = vec![
            ("watch_region", COUNTRY.to_uppercase()),
            ("with_watch_providers", provider.clone()),
            ("with_watch_monetization_types", "flatrate".to_owned()),
            ("include_adult", "false".to_owned()),
        ];
        query.extend(
            parameters
                .iter()
                .map(|(name, value)| (*name, (*value).to_owned())),
        );
        match get("/3/discover/movie", &query) {
            Ok(reply) => {
                let films: Vec<Film> = reply["results"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(tmdb_film)
                    .take(FILM_LIMIT)
                    .collect();
                if films.len() >= 2 {
                    rows.push(Row::new(*title, films));
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    match (rows.is_empty(), last_error) {
        (true, Some(error)) => Err(error),
        (true, None) => Err("TMDB lists no films on the Criterion Channel".into()),
        _ => Ok(rows),
    }
}

/// A discover result with a title and a 16:9 image.
fn tmdb_film(movie: &Value) -> Option<Film> {
    tmdb_listed_film(movie).filter(|film| !film.image.is_empty())
}

/// A discover result with a title; its image is empty when TMDB has no usable 16:9 one, and
/// the card then shows the title.
fn tmdb_listed_film(movie: &Value) -> Option<Film> {
    let id = movie["id"].as_u64()?;
    let title = clean(movie["title"].as_str()?);
    // Image paths are `/` and a file name; anything else is not fetched.
    let backdrop = movie["backdrop_path"].as_str().filter(|backdrop| {
        backdrop.starts_with('/')
            && backdrop[1..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    });
    if title.is_empty() {
        return None;
    }
    let year = movie["release_date"]
        .as_str()
        .and_then(|date| date.get(..4))
        .filter(|year| year.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or_default();
    Some(Film {
        id: format!("tmdb{id}"),
        title,
        year: year.into(),
        length: String::new(),
        link: None,
        tmdb: Some(id),
        image: backdrop
            .map(|backdrop| format!("{TMDB_IMAGES}{backdrop}"))
            .unwrap_or_default(),
        kind: Kind::Film,
    })
}

// ---- Search ---------------------------------------------------------------------------------

/// A film in the Channel's whole catalog, as search matches it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub film: Film,
    /// The title in its own language: "Shichinin no samurai" finds *Seven Samurai*.
    pub original: String,
    pub popularity: f64,
}

/// The Channel's films as read from TMDB.
#[derive(Debug, PartialEq)]
pub struct Catalog {
    pub films: Vec<Listed>,
    /// Every page was read. A partial list is searched this visit but not kept.
    pub complete: bool,
}

/// Every film TMDB lists on the Channel, most popular first: about 3,200 films, 20 to a page.
/// A page that fails ends the list there; the films before it are still worth searching.
pub fn tmdb_catalog(get: &TmdbGet) -> Result<Catalog, String> {
    let provider = provider(get)?.to_string();
    let mut films: Vec<Listed> = Vec::new();
    let mut seen = HashSet::new();
    let mut page = 1;
    let mut pages = 1;
    let mut complete = true;
    while page <= pages.min(CATALOG_PAGES) {
        let query = vec![
            ("watch_region", COUNTRY.to_uppercase()),
            ("with_watch_providers", provider.clone()),
            ("with_watch_monetization_types", "flatrate".to_owned()),
            ("include_adult", "false".to_owned()),
            ("sort_by", "popularity.desc".to_owned()),
            ("page", page.to_string()),
        ];
        let reply = match get("/3/discover/movie", &query) {
            Ok(reply) => reply,
            Err(error) if films.is_empty() => return Err(error),
            Err(error) => {
                crate::telemetry::log_warn!(
                    "criterion",
                    "catalog: stopped at page {page} of {pages}: {error}"
                );
                complete = false;
                break;
            }
        };
        pages = reply["total_pages"].as_u64().unwrap_or(0);
        for movie in reply["results"].as_array().into_iter().flatten() {
            let Some(film) = tmdb_listed_film(movie) else {
                continue;
            };
            // Popularity shifts while the pages are read: a film can appear on two.
            if !seen.insert(film.id.clone()) {
                continue;
            }
            films.push(Listed {
                original: movie["original_title"]
                    .as_str()
                    .map(clean)
                    .unwrap_or_default(),
                popularity: movie["popularity"].as_f64().unwrap_or(0.),
                film,
            });
        }
        page += 1;
    }
    if films.is_empty() {
        Err("TMDB lists no films on the Criterion Channel".into())
    } else {
        Ok(Catalog { films, complete })
    }
}

/// A catalog film with its titles split into words once, not at every keystroke: matching
/// the whole catalog then takes a few milliseconds even on the TV.
#[derive(Clone, Debug, PartialEq)]
pub struct Indexed {
    pub listed: Listed,
    title: Words,
    /// Empty when it is the title again.
    original: Words,
}

/// Films ready for [`search`].
pub fn index(films: impl IntoIterator<Item = Listed>) -> Vec<Indexed> {
    films
        .into_iter()
        .map(|listed| Indexed {
            title: Words::new(&listed.film.title),
            original: if listed.original == listed.film.title {
                Words::default()
            } else {
                Words::new(&listed.original)
            },
            listed,
        })
        .collect()
}

/// The films and series in `rows`, once each, in their order: what search covers without a
/// catalog.
fn index_rows(rows: &[Row]) -> Vec<Indexed> {
    index_rows_of(rows, &[Kind::Film, Kind::Series])
}

/// The cards of these kinds in `rows`, once each, in their order.
fn index_rows_of(rows: &[Row], kinds: &[Kind]) -> Vec<Indexed> {
    let mut seen = HashSet::new();
    index(
        rows.iter()
            .flat_map(|row| &row.films)
            .filter(|film| kinds.contains(&film.kind) && seen.insert(film.id.clone()))
            .map(|film| Listed {
                film: film.clone(),
                original: String::new(),
                popularity: 0.,
            }),
    )
}

/// How a title matches the query, lower first: it starts with the query (whole words, then
/// the last only begun), the query's whole words are in it, a word in it begins with the
/// query, then the query is anywhere in it. The Search tab's tiers
/// ([`crate::relevance::match_words`]) with a word begun mid-title above text inside a word:
/// "umbr" finds *The Umbrellas of Cherbourg* before titles with "umbr" in a word.
fn tier(query: &Words, title: &Words) -> u8 {
    match crate::relevance::match_words(query, title) {
        3 if crate::relevance::starts_a_word(query, title) => 3,
        3 => 4,
        4 => 5,
        tier => tier,
    }
}

/// Films whose title (or original title) matches `query`, best first by [`tier`], then the
/// most popular. Accents, punctuation and spacing do not matter.
#[cfg_attr(not(test), allow(dead_code))]
pub fn search(query: &str, films: &[Indexed]) -> Vec<Film> {
    search_all(query, &[films])
}

/// The same across several indexes, ranked together: TMDB's catalog lists no series, so the
/// Channel's own rows are searched beside it for those.
pub fn search_all(query: &str, indexes: &[&[Indexed]]) -> Vec<Film> {
    let query = Words::new(query);
    // Rank, then the title named in full before longer ones that begin with it, then the
    // most popular. The Channel's series carry no popularity, so without the first of those
    // *The Prisoner* would follow every TMDB-listed film whose name begins with it.
    let mut found: Vec<(u8, bool, f64, usize, usize)> = indexes
        .iter()
        .enumerate()
        .flat_map(|(which, films)| films.iter().enumerate().map(move |film| (which, film)))
        .filter_map(|(which, (index, film))| {
            let mut rank = tier(&query, &film.title);
            let mut whole = rank == 0 && film.title.len() == query.len();
            if rank > 0 && !film.original.is_empty() {
                let original = tier(&query, &film.original);
                if original < rank {
                    rank = original;
                    whole = original == 0 && film.original.len() == query.len();
                }
            }
            (rank < 5).then_some((rank, !whole, film.listed.popularity, which, index))
        })
        .collect();
    found.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then(b.2.total_cmp(&a.2))
            .then(a.3.cmp(&b.3))
            .then(a.4.cmp(&b.4))
    });
    // One title can reach search from more than one index: a series on the rows is also in
    // the Channel's answer under the same ID, and a catalog film's copy on the Channel
    // carries a different ID but the same name and year. Keep the first of each, upgraded
    // to whichever copy already knows its page on the Channel.
    let mut films: Vec<Film> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (_, _, _, which, index) in found {
        let film = &indexes[which][index].listed.film;
        let name = format!(
            "{}\u{1}{:?}",
            crate::streaming::normalize(&film.title),
            film.kind
        );
        // Two films of one name are two films (*Solaris* was made twice), unless one of the
        // copies says nothing about when it was made.
        let same_year =
            |kept: &Film| kept.year.is_empty() || film.year.is_empty() || kept.year == film.year;
        let at = by_id.get(&film.id).copied().or_else(|| {
            let known = by_name.get(&name)?;
            known.iter().copied().find(|&at| same_year(&films[at]))
        });
        match at {
            Some(at) => {
                // Keep the copy that already knows its page on the Channel.
                if films[at].link.is_none() && film.link.is_some() {
                    films[at] = film.clone();
                }
            }
            None => {
                by_id.insert(film.id.clone(), films.len());
                by_name.entry(name).or_default().push(films.len());
                films.push(film.clone());
                if films.len() >= RESULT_LIMIT {
                    break;
                }
            }
        }
    }
    films
}

// ---- People ---------------------------------------------------------------------------------

/// Who made a film, as search matches them: (TMDB's person ID, name), in billing order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Credits {
    pub directors: Vec<(u64, String)>,
    pub cast: Vec<(u64, String)>,
}

/// A film's directors and top-billed cast from TMDB.
pub fn tmdb_credits(get: &TmdbGet, id: u64) -> Result<Credits, String> {
    let credits = get(&format!("/3/movie/{id}/credits"), &[])?;
    let people = |list: &Value, filter: &dyn Fn(&Value) -> bool, limit: usize| {
        let mut people: Vec<(u64, String)> = Vec::new();
        for entry in list.as_array().into_iter().flatten() {
            let (Some(id), Some(name)) = (entry["id"].as_u64(), entry["name"].as_str()) else {
                continue;
            };
            let name = clean(name);
            if !filter(entry) || name.is_empty() || people.iter().any(|(known, _)| *known == id) {
                continue;
            }
            people.push((id, name));
            if people.len() == limit {
                break;
            }
        }
        people
    };
    Ok(Credits {
        directors: people(
            &credits["crew"],
            &|entry| entry["job"] == "Director",
            DIRECTOR_LIMIT,
        ),
        cast: people(&credits["cast"], &|_| true, CAST_LIMIT),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Director,
    Actor,
}

/// A director or actor with films on the Channel, as search matches them. Someone who does
/// both is listed once for each.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    pub role: Role,
    /// TMDB's IDs of their films on the Channel, in the catalog's order: most popular first.
    pub films: Vec<u64>,
    words: Words,
}

/// The people in `credits` for `films` (TMDB IDs, in the catalog's order), their names split
/// into words once.
pub fn people(films: &[u64], credits: &HashMap<u64, Credits>) -> Vec<Person> {
    let mut people: Vec<Person> = Vec::new();
    let mut known: HashMap<(Role, u64), usize> = HashMap::new();
    for film in films {
        let Some(credits) = credits.get(film) else {
            continue;
        };
        let directors = credits
            .directors
            .iter()
            .map(|person| (Role::Director, person));
        let cast = credits.cast.iter().map(|person| (Role::Actor, person));
        for (role, (id, name)) in directors.chain(cast) {
            let index = *known.entry((role, *id)).or_insert_with(|| {
                people.push(Person {
                    name: name.clone(),
                    role,
                    films: Vec::new(),
                    words: Words::new(name),
                });
                people.len() - 1
            });
            people[index].films.push(*film);
        }
    }
    people
}

/// The people whose name matches `query`, best first: by how it matches (a name it starts,
/// its whole words in the name, then a word it begins: "kuro", "kurosawa" and "akira k" all
/// find Akira Kurosawa), then those with the most films on the Channel. Text inside a word
/// finds nobody, and neither does a single letter: either would match most of the Channel.
pub fn search_people<'a>(query: &str, people: &'a [Person]) -> Vec<&'a Person> {
    if query.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
        return Vec::new();
    }
    let query = Words::new(query);
    let mut found: Vec<(u8, usize)> = people
        .iter()
        .enumerate()
        .filter_map(|(index, person)| {
            let rank = tier(&query, &person.words);
            (rank <= 3).then_some((rank, index))
        })
        .collect();
    found.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(people[b.1].films.len().cmp(&people[a.1].films.len()))
            .then(a.1.cmp(&b.1))
    });
    found
        .into_iter()
        .take(PEOPLE_LIMIT)
        .map(|(_, index)| &people[index])
        .collect()
}

// ---- Finding a film's page ------------------------------------------------------------------

/// The film's page on the Channel among Movie of the Night's streaming options.
pub fn criterion_link(show: &crate::motn_api::Show) -> Option<String> {
    show.streaming_options
        .get(COUNTRY)?
        .iter()
        .filter(|option| option.service.id == SERVICE)
        .map(|option| option.link.as_str())
        .find(|link| {
            link.strip_prefix(ORIGIN)
                .is_some_and(|path| path.starts_with("/films/"))
        })
        .map(str::to_owned)
}

/// Connections to the Channel, as every Luma request to it is made: bounded, no redirects
/// and no proxy, so a stalled reply cannot hold a worker up (agents.md).
pub fn channel_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .new_agent()
}

/// The Channel's own search, for the Search tab: one request for the query the viewer typed,
/// the same the Criterion screen makes. Callers keep the reply (`criterion:found:<query>`).
pub fn channel_find(agent: &ureq::Agent, query: &str) -> Result<Vec<Film>, String> {
    parse_found(&fetch_json(agent, &found_url(query))?)
}

/// Where a query's Channel results are kept, shared by the Criterion screen and the Search
/// tab so one search serves both.
pub fn found_key(query: &str) -> String {
    format!("criterion:found:{}", query.to_lowercase())
}

/// A card for a title whose Channel page is known: what the Search tab hands the Criterion
/// screen when it offers the Channel. None when the link is not a film's or a series'.
pub fn linked(link: &str, title: &str, year: &str) -> Option<Film> {
    let (link, id, kind) = watch_link(link)?;
    Some(Film {
        id: id.into(),
        title: title.to_owned(),
        year: year.to_owned(),
        length: String::new(),
        link: Some(link),
        tmdb: None,
        image: format!("{JW_IMAGES}/{id}/images/regalia_16x9.webp?fallback=default_16x9&width=480"),
        kind,
    })
}

/// The Channel's search for a title, when its page is not known.
pub fn search_link(title: &str) -> String {
    format!("{ORIGIN}/search?q={}", encoded(title))
}

/// `text` for a URL's query, every byte but the unreserved ones escaped.
fn encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

// ---- Catalog worker -------------------------------------------------------------------------

/// The rows, or why there are none. `stale` rows are an old copy shown while a new one loads.
#[derive(Debug)]
pub struct Reply {
    pub rows: Result<Vec<Row>, String>,
    pub stale: bool,
}

/// A film's page, for the film `id` asked about.
pub type Resolved = (String, String);

/// A film's details, for the film `id` asked about.
pub type Described = (String, Result<Details, String>);

/// A page of the Channel, for the address asked about.
pub type Paged = (String, Result<Listing, String>);

/// A query and what the Channel's search answered for it.
pub type Found = (String, Result<Vec<Film>, String>);

enum Request {
    Link {
        id: String,
        tmdb: u64,
        title: String,
    },
    Details(Film),
    Page(String),
}

pub struct Service {
    sender: mpsc::Sender<Request>,
    rows: mpsc::Sender<()>,
    finds: mpsc::Sender<String>,
    catalog: mpsc::Sender<()>,
    pub receiver: mpsc::Receiver<Reply>,
    /// The whole catalog for search; empty when it cannot be had.
    pub indexed: mpsc::Receiver<Indexing>,
    /// The Channel's directors and actors for search, again as more credits are read.
    pub people: mpsc::Receiver<Credited>,
    pub resolved: mpsc::Receiver<Resolved>,
    pub described: mpsc::Receiver<Described>,
    pub paged: mpsc::Receiver<Paged>,
    pub searched: mpsc::Receiver<Found>,
}

/// Reads one film's credits by TMDB's ID.
pub type CreditsOf<'a> = Box<dyn Fn(u64) -> Result<Credits, String> + Send + Sync + 'a>;

/// Where the worker gets rows and links: the network, or a test's fixtures.
pub trait Source: Send + Sync + 'static {
    fn rows(&self) -> Result<Refresh, String>;
    /// Every film on the Channel, for search. Fails without a TMDB token.
    fn catalog(&self) -> Result<Catalog, String> {
        Err("No catalog".into())
    }
    /// Something that reads one film's credits by TMDB's ID, from any thread. Fails without
    /// a TMDB token.
    fn credits(&self) -> Result<CreditsOf<'_>, String> {
        Err("No credits".into())
    }
    /// None when no Movie of the Night key is stored.
    fn link(&self, tmdb: u64) -> Option<Result<Option<String>, String>>;
    fn details(&self, film: &Film) -> Result<Details, String>;
    /// A collection's, category's or browse page's rows.
    fn page(&self, _link: &str) -> Result<Listing, String> {
        Err("No pages".into())
    }
    /// What the Channel's own search finds for a query.
    fn find(&self, _query: &str) -> Result<Vec<Film>, String> {
        Err("No search".into())
    }
}

/// Luma's search keys, read again for every request so a key set later is used at once.
struct Network {
    keys: Option<PathBuf>,
    agent: ureq::Agent,
}

impl Network {
    fn keys(&self) -> crate::streaming_keys::Keys {
        self.keys
            .as_deref()
            .map(crate::streaming_keys::load)
            .unwrap_or_default()
    }
}

impl Source for Network {
    /// The Channel's own rows; when its pages cannot be read, TMDB's with a token.
    fn rows(&self) -> Result<Refresh, String> {
        let error = match channel_rows(&|url| fetch(&self.agent, url)) {
            Ok(rows) => return Ok(rows),
            Err(error) => error,
        };
        let Some(http) = self.keys().tmdb_http() else {
            return Err(error);
        };
        crate::telemetry::log_warn!("criterion", "{error}; listing films from TMDB");
        let get = |path: &str, query: &[(&'static str, String)]| {
            http.get::<Value>(path, &Query(query.to_vec()))
                .map_err(|e| format!("TMDB: {e}"))
        };
        tmdb_rows(&get).map(Refresh::from)
    }

    fn catalog(&self) -> Result<Catalog, String> {
        let http = self
            .keys()
            .tmdb_http()
            .ok_or("No TMDB token: search covers the rows on screen")?;
        let get = |path: &str, query: &[(&'static str, String)]| {
            http.get::<Value>(path, &Query(query.to_vec()))
                .map_err(|e| format!("TMDB: {e}"))
        };
        tmdb_catalog(&get)
    }

    /// One client for every film, so its connections are reused.
    fn credits(&self) -> Result<CreditsOf<'_>, String> {
        let http = self.keys().tmdb_http().ok_or("No TMDB token")?;
        Ok(Box::new(move |id| {
            let get = |path: &str, query: &[(&'static str, String)]| {
                let get = || http.get::<Value>(path, &Query(query.to_vec()));
                match get() {
                    // Asked too quickly: once more, after a pause.
                    Err(crate::openapi::Error::Status { status: 429, .. }) => {
                        std::thread::sleep(Duration::from_secs(1));
                        get()
                    }
                    reply => reply,
                }
                .map_err(|e| format!("TMDB: {e}"))
            };
            tmdb_credits(&get, id)
        }))
    }

    fn link(&self, tmdb: u64) -> Option<Result<Option<String>, String>> {
        let http: Http = self.keys().motn_http()?;
        let client = crate::motn_api::Client::new(http);
        Some(
            client
                .get_show(&crate::motn_api::GetShowParams {
                    id: format!("movie/{tmdb}"),
                    country: Some(COUNTRY.into()),
                    series_granularity: None,
                    output_language: None,
                })
                .map(|show| criterion_link(&show))
                .map_err(|e| format!("Movie of the Night: {e}")),
        )
    }

    /// From the film's or series' page on the Channel when it is known, else from TMDB.
    fn details(&self, film: &Film) -> Result<Details, String> {
        if let Some(link) = film
            .link
            .as_deref()
            .filter(|link| film_page(link) || series_page(link))
        {
            let page = fetch(&self.agent, link)?;
            let details = if film.kind == Kind::Series {
                parse_series(&page, link)
            } else {
                parse_details(&page)
            };
            return if details.is_empty() {
                Err(format!(
                    "The Criterion Channel page for {} had no details",
                    film.id
                ))
            } else {
                Ok(details)
            };
        }
        let (Some(id), Some(http)) = (film.tmdb, self.keys().tmdb_http()) else {
            return Err(format!("No details for {}", film.id));
        };
        let get = |path: &str, query: &[(&'static str, String)]| {
            http.get::<Value>(path, &Query(query.to_vec()))
                .map_err(|e| format!("TMDB: {e}"))
        };
        tmdb_details(&get, id)
    }

    fn page(&self, link: &str) -> Result<Listing, String> {
        self.read_page(link)
    }

    fn find(&self, query: &str) -> Result<Vec<Film>, String> {
        parse_found(&fetch_json(&self.agent, &found_url(query))?)
    }
}

impl Network {
    fn read_page(&self, link: &str) -> Result<Listing, String> {
        if !opens(link) {
            return Err(format!("Not a page of the Criterion Channel: {link}"));
        }
        let listing = parse_page(&fetch(&self.agent, link)?);
        if listing.rows.is_empty() {
            Err(format!("The Criterion Channel page {link} had no films"))
        } else {
            Ok(listing)
        }
    }
}

impl Service {
    /// `keys`: where Luma keeps its search keys (`streaming_keys::path`).
    pub fn new(cache: DiskCache, keys: Option<PathBuf>) -> Self {
        let agent = channel_agent();
        Self::with_source(cache, Network { keys, agent })
    }

    fn with_source(cache: DiskCache, source: impl Source) -> Self {
        let source = Arc::new(source);
        let (sender, requests) = mpsc::channel::<Request>();
        let (replies, receiver) = mpsc::channel();
        let (links, resolved) = mpsc::channel();
        let (descriptions, described) = mpsc::channel();
        let (pages, paged) = mpsc::channel();
        let (finds, find_requests) = mpsc::channel::<String>();
        let (searches, searched) = mpsc::channel();
        // The catalog takes a minute to read on the TV: its own thread, so Play is not kept
        // waiting behind it.
        let (catalog, catalog_requests) = mpsc::channel::<()>();
        let (catalogs, indexed) = mpsc::channel();
        let (credited, people) = mpsc::channel();
        {
            let (source, cache) = (source.clone(), cache.clone());
            std::thread::spawn(move || {
                while catalog_requests.recv().is_ok() {
                    // Requests made while one was read are answered by it.
                    while catalog_requests.try_recv().is_ok() {}
                    // Each copy goes as soon as it is had: an old one from disk is searched
                    // while TMDB is read again, which takes a minute on the TV.
                    let mut latest: Vec<u64> = Vec::new();
                    let mut complete = false;
                    load_catalog(
                        &cache,
                        &|| source.catalog(),
                        SystemTime::now(),
                        &mut |films, fresh_for| {
                            latest = films.iter().filter_map(|film| film.film.tmdb).collect();
                            complete = fresh_for.is_some();
                            // Split into words here, not on the SDL thread. Once Luma is
                            // quitting, nothing receives the reply.
                            let _ = catalogs.send(Indexing {
                                films: index(films),
                                fresh_for,
                            });
                        },
                    );
                    // Then who made them, which is a request a film the first time.
                    load_people(
                        &cache,
                        &latest,
                        complete,
                        &|| source.credits(),
                        SystemTime::now(),
                        &mut |people, complete| {
                            let _ = credited.send(Credited { people, complete });
                        },
                    );
                }
            });
        }
        // The rows are some twenty pages of the Channel, read one after another: their own
        // thread too, so a film's page and Play are not kept waiting behind them.
        let (rows, rows_requests) = mpsc::channel::<()>();
        {
            let (source, cache) = (source.clone(), cache.clone());
            std::thread::spawn(move || {
                while rows_requests.recv().is_ok() {
                    while rows_requests.try_recv().is_ok() {}
                    // An old copy from disk goes at once, before the Channel is read again.
                    load_into(&cache, &|| source.rows(), SystemTime::now(), &mut |reply| {
                        let _ = replies.send(reply);
                    });
                }
            });
        }
        // The Channel's own search is asked on its own thread, so a film's page and Play are
        // not kept waiting behind it. Typing queues little: a query is asked once a visit,
        // and only after a pause in typing.
        {
            let (source, cache) = (source.clone(), cache.clone());
            std::thread::spawn(move || {
                while let Ok(query) = find_requests.recv() {
                    let films =
                        channel_search(&cache, &|q| source.find(q), &query, SystemTime::now());
                    if searches.send((query, films)).is_err() {
                        return;
                    }
                }
            });
        }
        std::thread::spawn(move || {
            while let Ok(request) = requests.recv() {
                match request {
                    Request::Link { id, tmdb, title } => {
                        let link = link(&cache, &*source, tmdb, &title, SystemTime::now());
                        if links.send((id, link)).is_err() {
                            return;
                        }
                    }
                    Request::Details(film) => {
                        let details = details(&cache, &*source, &film, SystemTime::now());
                        if descriptions.send((film.id, details)).is_err() {
                            return;
                        }
                    }
                    Request::Page(link) => {
                        let listing = page(&cache, &*source, &link, SystemTime::now());
                        if pages.send((link, listing)).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        Self {
            sender,
            rows,
            finds,
            catalog,
            receiver,
            indexed,
            people,
            resolved,
            described,
            paged,
            searched,
        }
    }

    /// Asks for a page of the Channel; its rows arrive on `paged`.
    pub fn open(&self, link: &str) {
        let _ = self.sender.send(Request::Page(link.to_owned()));
    }

    pub fn load(&self) {
        let _ = self.rows.send(());
    }

    /// Asks for the whole catalog, for search; it arrives on `indexed`.
    pub fn load_catalog(&self) {
        let _ = self.catalog.send(());
    }

    /// Finds the page of a film TMDB listed; the answer arrives on `resolved`.
    pub fn resolve(&self, film: &Film) {
        if let Some(tmdb) = film.tmdb {
            let _ = self.sender.send(Request::Link {
                id: film.id.clone(),
                tmdb,
                title: film.title.clone(),
            });
        }
    }

    /// Asks the Channel's own search for a query; the answer arrives on `searched`.
    pub fn find(&self, query: &str) {
        let _ = self.finds.send(query.to_owned());
    }

    /// Asks for a film's details; the answer arrives on `described`.
    pub fn describe(&self, film: &Film) {
        let _ = self.sender.send(Request::Details(film.clone()));
    }
}

/// A film's details: from disk, else from the network. Failures are not kept.
fn details(
    cache: &DiskCache,
    source: &dyn Source,
    film: &Film,
    now: SystemTime,
) -> Result<Details, String> {
    let key = format!("criterion:details:{}", film.id);
    if let Some(details) = cache.get::<Details>(&key, DETAILS_AGE, now) {
        return Ok(details);
    }
    let details = source.details(film);
    match &details {
        Ok(details) => cache.put(&key, details, now),
        Err(error) => crate::telemetry::log_warn!("criterion", "{error}"),
    }
    details
}

/// A film's page: from disk, else from Movie of the Night, else the Channel's search.
fn link(cache: &DiskCache, source: &dyn Source, tmdb: u64, title: &str, now: SystemTime) -> String {
    let key = format!("criterion:link:{tmdb}");
    if let Some(link) = cache.get::<String>(&key, LINK_AGE, now) {
        return link;
    }
    match source.link(tmdb) {
        Some(Ok(Some(link))) => {
            cache.put(&key, &link, now);
            link
        }
        Some(Ok(None)) => {
            crate::telemetry::log_info!("criterion", "Movie of the Night has no page for {tmdb}");
            search_link(title)
        }
        Some(Err(error)) => {
            crate::telemetry::log_warn!("criterion", "{error}");
            search_link(title)
        }
        None => search_link(title),
    }
}

/// A page of the Channel: a copy from disk less than half a day old, else from the Channel,
/// else an older copy when the Channel is away.
fn page(
    cache: &DiskCache,
    source: &dyn Source,
    link: &str,
    now: SystemTime,
) -> Result<Listing, String> {
    let key = format!("criterion:page:{link}");
    if let Some(listing) = cache.get::<Listing>(&key, FRESH, now) {
        return Ok(listing);
    }
    match source.page(link) {
        Ok(listing) => {
            cache.put(&key, &listing, now);
            Ok(listing)
        }
        Err(error) => {
            crate::telemetry::log_warn!("criterion", "{error}");
            cache.get::<Listing>(&key, STALE, now).ok_or(error)
        }
    }
}

/// What the Channel's search finds, from disk when it was asked lately. A query the user is
/// still typing becomes several, so the cache keeps every one; a stale copy beats nothing when
/// the Channel cannot be reached. The Criterion screen and the Search tab both come here, and
/// share the cache, so one request serves both.
pub fn channel_search(
    cache: &DiskCache,
    ask: &dyn Fn(&str) -> Result<Vec<Film>, String>,
    query: &str,
    now: SystemTime,
) -> Result<Vec<Film>, String> {
    let key = found_key(query);
    if let Some(films) = cache.get::<Vec<Film>>(&key, FOUND_FRESH, now) {
        return Ok(films);
    }
    match ask(query) {
        Ok(films) => {
            cache.put(&key, &films, now);
            Ok(films)
        }
        Err(error) => {
            crate::telemetry::log_warn!("criterion", "{error}");
            cache.get::<Vec<Film>>(&key, STALE, now).ok_or(error)
        }
    }
}

/// A fresh copy from disk; else any copy from disk at once, then new rows from the network.
/// Rows missing a page that failed are shown but kept only as an old copy, so the next visit
/// reads the Channel again.
fn load_into(
    cache: &DiskCache,
    fetch: &dyn Fn() -> Result<Refresh, String>,
    now: SystemTime,
    reply: &mut dyn FnMut(Reply),
) {
    if let Some(rows) = cache.get::<Vec<Row>>(CACHE_KEY, FRESH, now) {
        reply(Reply {
            rows: Ok(rows),
            stale: false,
        });
        return;
    }
    let stale = cache.get::<Vec<Row>>(CACHE_KEY, STALE, now);
    if let Some(rows) = &stale {
        reply(Reply {
            rows: Ok(rows.clone()),
            stale: true,
        });
    }
    match fetch() {
        Ok(Refresh { rows, complete }) => {
            let stored = if complete {
                now
            } else {
                now.checked_sub(FRESH).unwrap_or(now)
            };
            cache.put(CACHE_KEY, &rows, stored);
            reply(Reply {
                rows: Ok(rows),
                stale: false,
            });
        }
        Err(error) => {
            crate::telemetry::log_warn!("criterion", "{error}");
            // The old copy stays on screen; with none, the screen says it could not load.
            if stale.is_none() {
                reply(Reply {
                    rows: Err(error),
                    stale: false,
                });
            }
        }
    }
}

#[cfg(test)]
fn load(
    cache: &DiskCache,
    fetch: &dyn Fn() -> Result<Refresh, String>,
    now: SystemTime,
) -> Vec<Reply> {
    let mut replies = Vec::new();
    load_into(cache, fetch, now, &mut |reply| replies.push(reply));
    replies
}

/// The Channel's people for search, and whether every film's credits are known: an
/// unfinished run is carried on at the next visit, even while the catalog is still fresh.
#[derive(Debug)]
pub struct Credited {
    pub people: Vec<Person>,
    pub complete: bool,
}

/// The catalog for search, split into words, and how long it can still be kept: `None` for a
/// copy that is already old. A copy from disk keeps the age it was stored with, so rereading
/// it (to carry a credits run on) does not put off the next read from TMDB.
#[derive(Debug)]
pub struct Indexing {
    pub films: Vec<Indexed>,
    pub fresh_for: Option<Duration>,
}

/// The catalog, each with whether it is fresh: a copy from disk less than a day old; else any
/// copy from disk at once, then a new one from TMDB. Empty when there is none, so search covers
/// the rows on screen. A partial list (a page failed) is not kept, so the next visit tries
/// again, and it is offered only when it is longer than the copy already had.
fn load_catalog(
    cache: &DiskCache,
    fetch: &dyn Fn() -> Result<Catalog, String>,
    now: SystemTime,
    reply: &mut dyn FnMut(Vec<Listed>, Option<Duration>),
) {
    if let Some((films, age)) = cache.get_aged::<Vec<Listed>>(CATALOG_KEY, CATALOG_FRESH, now) {
        reply(films, Some(CATALOG_FRESH.saturating_sub(age)));
        return;
    }
    let stale = cache.get::<Vec<Listed>>(CATALOG_KEY, STALE, now);
    let stale_len = stale.as_ref().map(Vec::len);
    if let Some(films) = stale {
        reply(films, None);
    }
    match fetch() {
        Ok(Catalog {
            films,
            complete: true,
        }) => {
            cache.put(CATALOG_KEY, &films, now);
            reply(films, Some(CATALOG_FRESH));
        }
        Ok(Catalog { films, .. }) => {
            if stale_len.is_none_or(|stale| films.len() > stale) {
                reply(films, None);
            }
        }
        Err(error) => {
            crate::telemetry::log_info!("criterion", "catalog: {error}");
            if stale_len.is_none() {
                reply(Vec::new(), None);
            }
        }
    }
}

/// The Channel's directors and actors, for `films` (TMDB IDs, most popular first): those
/// already on disk at once, then again as the credits of films new to the Channel are read
/// from TMDB, a few at a time. Credits rarely change, so each film is asked about once; what
/// is read is kept every [`CREDITS_KEPT_EVERY`] films, so a run cut short carries on from
/// there. Films that fail are tried again at the next visit. With `complete` (the whole
/// catalog is known), credits of films no longer on the Channel are dropped.
fn load_people<'a>(
    cache: &DiskCache,
    films: &[u64],
    complete: bool,
    open: &dyn Fn() -> Result<CreditsOf<'a>, String>,
    now: SystemTime,
    reply: &mut dyn FnMut(Vec<Person>, bool),
) {
    if films.is_empty() {
        return;
    }
    let mut known = cache
        .get::<HashMap<u64, Credits>>(PEOPLE_KEY, Duration::MAX, now)
        .unwrap_or_default();
    let missing: Vec<u64> = films
        .iter()
        .copied()
        .filter(|film| !known.contains_key(film))
        .collect();
    let mut dropped = false;
    if complete {
        let listed: HashSet<u64> = films.iter().copied().collect();
        let before = known.len();
        known.retain(|film, _| listed.contains(film));
        dropped = known.len() != before;
    }
    let whole = |known: &HashMap<u64, Credits>| films.iter().all(|film| known.contains_key(film));
    if !known.is_empty() {
        let complete = whole(&known);
        reply(people(films, &known), complete);
    }
    if missing.is_empty() {
        if dropped {
            cache.put(PEOPLE_KEY, &known, now);
        }
        return;
    }
    let fetch = match open() {
        Ok(fetch) => fetch,
        Err(error) => {
            crate::telemetry::log_info!("criterion", "credits: {error}");
            // Without a TMDB token there are no credits to wait for.
            reply(people(films, &known), true);
            return;
        }
    };
    let next = std::sync::atomic::AtomicUsize::new(0);
    let failures = std::sync::atomic::AtomicUsize::new(0);
    let (results, read) = mpsc::channel();
    let mut unkept = 0;
    std::thread::scope(|scope| {
        for _ in 0..CREDIT_WORKERS.min(missing.len()) {
            let results = results.clone();
            let (next, failures, missing, fetch) = (&next, &failures, &missing, &fetch);
            scope.spawn(move || {
                use std::sync::atomic::Ordering::Relaxed;
                while failures.load(Relaxed) < CREDIT_FAILURES {
                    let Some(&film) = missing.get(next.fetch_add(1, Relaxed)) else {
                        break;
                    };
                    match fetch(film) {
                        Ok(credits) => {
                            if results.send((film, credits)).is_err() {
                                break;
                            }
                        }
                        Err(error) => {
                            if failures.fetch_add(1, Relaxed) == 0 {
                                crate::telemetry::log_warn!("criterion", "credits: {error}");
                            }
                        }
                    }
                }
            });
        }
        drop(results);
        for (film, credits) in read {
            known.insert(film, credits);
            unkept += 1;
            if unkept == CREDITS_KEPT_EVERY {
                unkept = 0;
                cache.put(PEOPLE_KEY, &known, now);
                let complete = whole(&known);
                reply(people(films, &known), complete);
            }
        }
    });
    if unkept > 0 || dropped {
        cache.put(PEOPLE_KEY, &known, now);
    }
    if unkept > 0 || !whole(&known) {
        let complete = whole(&known);
        reply(people(films, &known), complete);
    }
    let failed = failures.into_inner();
    if failed > 0 {
        crate::telemetry::log_warn!(
            "criterion",
            "credits: {failed} films failed; {} of {} known",
            known.len(),
            films.len()
        );
    }
}

/// The Channel's search, which answers JSON. One request per search the viewer asks for,
/// the same one the Channel's own client makes; the reply is cached (`FOUND_FRESH`).
fn fetch_json(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    read(
        agent
            .get(url)
            .header("User-Agent", AGENT)
            .header("Accept", "application/json"),
    )
}

fn fetch(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    read(
        agent
            .get(url)
            .header("User-Agent", AGENT)
            .header("Accept", "text/html"),
    )
}

/// A bounded reply, or why it could not be had.
fn read(request: ureq::RequestBuilder<ureq::typestate::WithoutBody>) -> Result<String, String> {
    let mut response = request.call().map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("The Criterion Channel answered HTTP {status}"));
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(PAGE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > PAGE_LIMIT {
        return Err("The Criterion Channel page is too large".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

// ---- Screen state ---------------------------------------------------------------------------

/// 16:9 cards per row on screen at once ([`Shape::visible`]). Focus moves down through the rows
/// on screen before they scroll, as on Apple TV and Google TV, rather than every row jumping to
/// the top.
pub const VISIBLE_CARDS: usize = 4;
/// How quickly scrolling settles: about 95% of the way in 0.2 s.
const SCROLL_SPEED: f32 = 15.;

#[derive(Default)]
pub struct Browser {
    pub rows: Vec<Row>,
    /// Waiting for the first rows of this visit.
    pub loading: bool,
    pub error: Option<String>,
    /// The main loop asks the catalog worker for rows.
    pub requested: bool,
    /// The row at the top of the screen.
    pub first_row: usize,
    /// Per row, the first card on screen.
    pub first_card: Vec<usize>,
    /// Where the rows are drawn, gliding toward `first_row` and `first_card`.
    pub scroll_row: f32,
    scroll_cards: Vec<f32>,
    /// The last animation step, or None while nothing moves.
    animated: Option<Instant>,
    /// Artwork by film ID, only for cards on or near the screen: each is about 360 KB.
    pub images: HashMap<String, Arc<Frame>>,
    /// Artwork asked for and not yet answered.
    pending: HashSet<String>,
    /// Artwork that could not be fetched this visit; the next visit tries again.
    failed: HashSet<String>,
    /// A film was opened in the player: the relaunch that brings Luma back keeps this screen.
    pub playing: bool,
    /// The film chosen whose page is being looked up; it opens when the page is found.
    pub resolving: Option<String>,
    /// A film whose page the main loop asks the catalog worker for.
    resolve_request: Option<Film>,
    /// The film whose detail page is open over the rows.
    pub detail: Option<Detail>,
    /// A film whose details the main loop asks the catalog worker for.
    details_request: Option<Film>,
    /// Details found this run, by film ID.
    described: HashMap<String, Details>,
    /// Films whose details the catalog worker has been asked for and not yet answered.
    describing: HashSet<String>,
    /// What is typed in the search field. While it holds anything, `rows` are its results.
    pub query: String,
    /// Every film on the Channel, for search; empty until loaded, or without a TMDB token.
    pub catalog: Vec<Indexed>,
    /// The series on the Channel's rows, for search: TMDB's catalog lists none.
    series: Vec<Indexed>,
    /// What the Channel's own search answered, by the query asked, newest last. The rows and
    /// TMDB between them miss titles the Channel carries (a series on none of its rows, a
    /// film TMDB's provider data does not place here), which only its search knows. Every
    /// answer of this visit is searched, not just the latest, so a query typed again is
    /// answered from here rather than asked for twice.
    found: Vec<(String, Vec<Indexed>)>,
    /// When the query last changed, so the Channel is asked once typing pauses.
    typed_at: Option<Instant>,
    /// Queries asked of the Channel and not yet answered.
    asking: HashSet<String>,
    /// Where each catalog film is in `catalog`, by TMDB's ID.
    by_tmdb: HashMap<u64, usize>,
    /// The Channel's directors and actors, for search; empty until their credits are read.
    pub people: Vec<Person>,
    /// The main loop asks the catalog worker for the whole catalog.
    catalog_requested: bool,
    /// When the copy of the catalog on disk goes stale: until then, visits ask for no new
    /// one. It is the copy's own expiry, so rereading it does not put that off.
    catalog_fresh: Option<Instant>,
    /// Every film's credits are known: until then, each visit carries the run on.
    people_complete: bool,
    /// The Channel's rows, where they were scrolled and what was focused, put aside while
    /// search results take their place.
    channel: Option<Channel>,
    /// The keyboard is open over the screen, which comes back with focus `restore` (Back's
    /// target for the whole screen) when it closes.
    pub typing: Option<Target>,
    /// The card Up left for the search field, which Down returns to.
    above: Option<(usize, usize)>,
    /// The page of the Channel opened from a card, whose rows are on screen.
    pub page: Option<Opened>,
    /// The pages under it as they were left, the Channel's home first.
    below: Vec<Channel>,
    /// A page the main loop asks the catalog worker for.
    page_request: Option<String>,
}

/// A page of the Channel opened from a card: a collection, a category, a browse page.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub link: String,
    pub title: String,
    /// What the Channel says about it, once it has loaded.
    pub text: String,
    pub loading: bool,
    pub failed: bool,
}

/// Pages opened one inside another; a card deeper than this opens nothing.
const DEPTH: usize = 8;
/// The top of the first row, under the header.
pub const TOP: f32 = 150.;
/// The same on a page that says something about itself under its name.
const TOP_WITH_TEXT: f32 = 236.;

/// The Channel's rows as they were when a search began.
struct Channel {
    rows: Vec<Row>,
    first_row: usize,
    first_card: Vec<usize>,
    focus: Target,
    /// The page these rows are, when they are not the Channel's home.
    page: Option<Opened>,
}

/// A film's page: its backdrop, details and Play, like a streaming service's title page. A
/// series' page also lists its episodes, in a row of its own under Play.
pub struct Detail {
    pub film: Film,
    /// Where the film was chosen, for Back. Moves with the film when new rows arrive.
    pub row: usize,
    pub card: usize,
    /// None while loading, or when they could not be found (`failed`).
    pub details: Option<Details>,
    pub failed: bool,
    pub hero: Option<Arc<Frame>>,
    hero_pending: bool,
    hero_failed: bool,
    /// Fades in from 0 when opened.
    pub shown: f32,
    /// A series' episode row: the first episode on screen, and where the row is drawn while
    /// it glides there.
    pub first_episode: usize,
    pub scroll_episode: f32,
}

impl Detail {
    /// A series' episodes, once its page has been read; a film has none.
    pub fn episodes(&self) -> &[Film] {
        self.details
            .as_ref()
            .map_or(&[], |details| details.episodes.as_slice())
    }

    /// What Play opens: the film itself, or a series' first episode. A series whose page has
    /// not been read yet opens at its own page, which starts it playing.
    fn play_film(&self) -> Film {
        if self.film.kind != Kind::Series {
            return self.film.clone();
        }
        if let Some(first) = self.episodes().first() {
            return first.clone();
        }
        let mut film = self.film.clone();
        film.link = film.link.map(|link| format!("{link}?play=1"));
        film
    }

    /// Scrolls the episode row as little as keeps `episode` on screen.
    fn reveal_episode(&mut self, episode: usize) {
        if episode < self.first_episode {
            self.first_episode = episode;
        } else if episode >= self.first_episode + EPISODES_VISIBLE {
            self.first_episode = episode + 1 - EPISODES_VISIBLE;
        }
    }
}

/// Rows kept around the screen's: the one above and those below the ones on screen.
const ROWS_ABOVE: usize = 1;
const ROWS_BELOW: usize = 5;
/// Cards kept either side of a row's visible ones.
const CARDS_AROUND: usize = 2;

impl Browser {
    /// Search results are on screen in place of the Channel's rows.
    pub fn searching(&self) -> bool {
        self.channel.is_some()
    }

    /// The Channel's own rows, wherever they are: on screen, put aside for search results, or
    /// under a page opened from them, which has rows of its own.
    fn channel_rows(&self) -> &[Row] {
        if let Some(channel) = &self.channel {
            return &channel.rows;
        }
        self.below.first().map_or(&self.rows, |home| &home.rows)
    }

    /// Whether the Channel has already answered this query, or is about to.
    fn answered(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        self.asking.contains(&query) || self.found.iter().any(|(asked, _)| *asked == query)
    }

    /// Indexes the series on the Channel's rows for search, after the rows change.
    fn index_series(&mut self) {
        self.series = index_rows_of(self.channel_rows(), &[Kind::Series]);
    }

    /// Cards whose artwork should be loaded, with the shape it is wanted in: those on screen
    /// and just beyond it, top row first.
    fn nearby(&self) -> Vec<(&Film, Shape)> {
        let rows = self.first_row.saturating_sub(ROWS_ABOVE)
            ..(self.first_row + ROWS_BELOW).min(self.rows.len());
        let mut films = Vec::new();
        for index in rows {
            let first = self.first_card(index);
            let row = &self.rows[index];
            let cards = first.saturating_sub(CARDS_AROUND)
                ..(first + row.shape.visible() + CARDS_AROUND).min(row.films.len());
            films.extend(row.films[cards].iter().map(|film| (film, row.shape)));
        }
        // The episodes on and just beyond the open series' row.
        if let Some(detail) = &self.detail {
            let episodes = detail.episodes();
            let shown = detail.first_episode.saturating_sub(CARDS_AROUND)
                ..(detail.first_episode + EPISODES_VISIBLE + CARDS_AROUND).min(episodes.len());
            films.extend(episodes[shown].iter().map(|film| (film, Shape::Wide)));
        }
        films
    }

    /// A card's artwork in a row of `shape`, once loaded.
    pub fn art(&self, shape: Shape, film: &Film) -> Option<&Arc<Frame>> {
        self.images.get(&art_key(shape, &film.id))
    }

    /// The top of the first row on screen: lower on a page that describes itself.
    pub fn top(&self) -> f32 {
        match &self.page {
            Some(page) if !page.text.is_empty() => TOP_WITH_TEXT,
            _ => TOP,
        }
    }

    /// How far below the first row `row` starts.
    pub fn row_top(&self, row: usize) -> f32 {
        self.rows[..row.min(self.rows.len())]
            .iter()
            .map(Row::height)
            .sum()
    }

    /// How far the rows are scrolled, gliding toward [`Self::first_row`]'s top.
    pub fn scroll_top(&self) -> f32 {
        let row = self.scroll_row.max(0.).floor() as usize;
        let part = self.scroll_row.max(0.) - row as f32;
        let height = self.rows.get(row).map_or(0., Row::height);
        self.row_top(row) + part * height
    }

    pub fn film(&self, row: usize, card: usize) -> Option<&Film> {
        self.rows.get(row)?.films.get(card)
    }

    pub fn first_card(&self, row: usize) -> usize {
        self.first_card.get(row).copied().unwrap_or(0)
    }

    /// Where a row's cards are drawn, in cards: gliding toward [`Self::first_card`].
    pub fn scroll_card(&self, row: usize) -> f32 {
        self.scroll_cards
            .get(row)
            .copied()
            .unwrap_or_else(|| self.first_card(row) as f32)
    }

    /// Scrolls as little as keeps `card` of `row` on screen.
    fn reveal(&mut self, row: usize, card: usize) {
        if self.animated.is_none() {
            self.animated = Some(crate::clock::now());
        }
        if row < self.first_row {
            self.first_row = row;
        } else {
            // Rows differ in height: scroll until the whole of this one is on screen.
            let bottom = self.row_top(row) + self.rows.get(row).map_or(0., Row::height);
            let room = 1080. - self.top();
            while self.first_row < row && bottom - self.row_top(self.first_row) > room {
                self.first_row += 1;
            }
        }
        if self.first_card.len() < self.rows.len() {
            self.first_card.resize(self.rows.len(), 0);
        }
        let visible = self
            .rows
            .get(row)
            .map_or(VISIBLE_CARDS, |row| row.shape.visible());
        if let Some(first) = self.first_card.get_mut(row) {
            if card < *first {
                *first = card;
            } else if card >= *first + visible {
                *first = card + 1 - visible;
            }
        }
    }

    /// Drops a details request the main loop has not sent yet.
    fn cancel_details_request(&mut self) {
        if let Some(film) = self.details_request.take() {
            self.describing.remove(&film.id);
        }
    }

    /// Puts the rows where they are going at once.
    fn settle(&mut self) {
        self.scroll_row = self.first_row as f32;
        self.scroll_cards = (0..self.rows.len())
            .map(|row| self.first_card(row) as f32)
            .collect();
        if let Some(detail) = &mut self.detail {
            detail.shown = 1.;
            detail.scroll_episode = detail.first_episode as f32;
        }
        self.animated = None;
    }

    /// Whether anything is still gliding or fading in.
    pub fn settling(&self) -> bool {
        self.scroll_row != self.first_row as f32
            || (0..self.rows.len()).any(|row| self.scroll_card(row) != self.first_card(row) as f32)
            || self.detail.as_ref().is_some_and(|detail| {
                detail.shown < 1. || detail.scroll_episode != detail.first_episode as f32
            })
    }

    /// One animation step; whether anything moved.
    pub fn animate(&mut self, reduced: bool, now: Instant) -> bool {
        if !self.settling() {
            self.animated = None;
            return false;
        }
        if reduced {
            self.settle();
            return true;
        }
        let last = self.animated.replace(now).unwrap_or(now);
        let dt = now.saturating_duration_since(last).as_secs_f32().min(0.1);
        let step = 1. - (-SCROLL_SPEED * dt).exp();
        let approach = |current: &mut f32, target: f32| {
            if (*current - target).abs() < 0.002 {
                *current = target;
            } else {
                *current += (target - *current) * step;
            }
        };
        approach(&mut self.scroll_row, self.first_row as f32);
        if self.scroll_cards.len() != self.rows.len() {
            self.scroll_cards.resize(self.rows.len(), 0.);
        }
        for (row, scroll) in self.scroll_cards.iter_mut().enumerate() {
            let target = self.first_card.get(row).copied().unwrap_or(0) as f32;
            approach(scroll, target);
        }
        if let Some(detail) = &mut self.detail {
            detail.shown = (detail.shown + dt / 0.22).min(1.);
            let target = detail.first_episode as f32;
            approach(&mut detail.scroll_episode, target);
        }
        true
    }
}

impl State {
    pub fn criterion_open(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Criterion { .. }))
    }

    /// Opens the screen, from its tile.
    pub fn open_criterion(&mut self) {
        if self.criterion_open() {
            return;
        }
        let restore = self.focus.clone();
        self.overlay = Some(Overlay::Criterion { restore });
        self.moving = None;
        self.pressed = None;
        let browser = &mut self.criterion;
        browser.requested = true;
        // A fresh catalog is not asked for again for a day; credits cut short by TMDB are
        // carried on at once, which reads that catalog from disk.
        browser.catalog_requested = !browser.people_complete
            || browser
                .catalog_fresh
                .is_none_or(|stale_at| stale_at <= crate::clock::now());
        browser.error = None;
        browser.loading = browser.rows.is_empty();
        browser.failed.clear();
        self.focus = if browser.rows.is_empty() {
            Target::CriterionRetry
        } else {
            let (row, card) = (browser.first_row.min(browser.rows.len() - 1), 0);
            let card = browser.first_card(row).max(card);
            Target::Film(row, card)
        };
        self.criterion.settle();
        self.reconcile_criterion_focus();
        self.dirty = true;
    }

    /// The screen is on screen: open, or behind the keyboard typing a search.
    pub fn criterion_visible(&self) -> bool {
        self.criterion_open() || self.criterion.typing.is_some()
    }

    pub fn close_criterion(&mut self) {
        // A lookup answered after this only keeps the film's page; it opens nothing.
        self.criterion.resolving = None;
        self.criterion.resolve_request = None;
        self.criterion.detail = None;
        self.criterion.cancel_details_request();
        if let Some(restore) = self.criterion.typing.take() {
            // The keyboard took the screen's place; it goes with it.
            self.overlay = Some(Overlay::Criterion { restore });
            self.panel_started = None;
        }
        // The next visit starts on the Channel's rows, not on a page opened from them.
        let browser = &mut self.criterion;
        if !browser.below.is_empty() {
            let home = browser.below.swap_remove(0);
            browser.below.clear();
            browser.rows = home.rows;
            browser.first_row = home.first_row;
            browser.first_card = home.first_card;
            browser.page = None;
            browser.page_request = None;
            browser.settle();
        }
        self.criterion.query.clear();
        self.end_criterion_search();
        if let Some(Overlay::Criterion { restore }) = self.overlay.take() {
            self.focus = restore;
            self.reconcile_focus();
        }
        self.pressed = None;
        self.dirty = true;
    }

    /// Rows from the catalog worker.
    pub fn accept_criterion(&mut self, reply: Reply) {
        let open = self.criterion_open();
        let browser = &mut self.criterion;
        // A page is open over the Channel's rows: the new ones wait under it.
        if let Some(home) = browser.below.first_mut() {
            if let Ok(rows) = reply.rows
                && rows != home.rows
            {
                home.first_card = vec![0; rows.len()];
                home.first_row = 0;
                home.focus = Target::Film(0, 0);
                home.rows = rows;
                browser.index_series();
            }
            return;
        }
        // Search results are on screen: the new rows wait behind them, scrolled to the top.
        if let Some(channel) = &mut browser.channel {
            match reply.rows {
                Ok(rows) => {
                    if rows != channel.rows {
                        channel.first_card = vec![0; rows.len()];
                        channel.first_row = 0;
                        channel.focus = Target::Film(0, 0);
                        channel.rows = rows;
                        channel.page = None;
                    }
                    browser.loading = false;
                    browser.error = None;
                }
                Err(error) => {
                    browser.loading = false;
                    browser.error = Some(error);
                }
            }
            browser.index_series();
            // The rows search draws its series from, and without a catalog its films too,
            // have changed: search them again.
            self.criterion_search_changed();
            self.dirty = true;
            return;
        }
        match reply.rows {
            Ok(rows) => {
                if rows != browser.rows {
                    // Keep the focused film when it is still listed; else the top of the screen.
                    let focused = match (&browser.detail, &self.focus) {
                        (Some(detail), _) => Some(detail.film.id.clone()),
                        (None, Target::Film(row, card)) => {
                            browser.film(*row, *card).map(|f| f.id.clone())
                        }
                        _ => None,
                    };
                    browser.rows = rows;
                    browser.index_series();
                    browser.first_card = vec![0; browser.rows.len()];
                    browser.first_row = 0;
                    if open {
                        let found = focused.and_then(|id| {
                            browser.rows.iter().enumerate().find_map(|(r, row)| {
                                let c = row.films.iter().position(|film| film.id == id)?;
                                Some((r, c))
                            })
                        });
                        let (row, card) = found.unwrap_or((0, 0));
                        browser.reveal(row, card);
                        match &mut browser.detail {
                            Some(detail) => (detail.row, detail.card) = (row, card),
                            None => self.focus = Target::Film(row, card),
                        }
                    }
                    browser.settle();
                }
                let browser = &mut self.criterion;
                browser.loading = reply.stale && browser.rows.is_empty();
                browser.error = None;
            }
            Err(error) => {
                browser.loading = false;
                browser.error = Some(error);
            }
        }
        self.reconcile_criterion_focus();
        self.dirty = true;
    }

    fn reconcile_criterion_focus(&mut self) {
        if !self.criterion_open() {
            return;
        }
        let browser = &self.criterion;
        let valid = match self.focus {
            _ if browser.detail.is_some() => match self.focus {
                Target::CriterionPlay => true,
                // An episode the page no longer lists: its details were read again.
                Target::CriterionEpisode(episode) => browser
                    .detail
                    .as_ref()
                    .is_some_and(|detail| episode < detail.episodes().len()),
                _ => false,
            },
            Target::Film(row, card) => browser.film(row, card).is_some(),
            Target::CriterionRetry => browser.rows.is_empty() && !browser.searching(),
            Target::CriterionSearch => {
                browser.page.is_none() && (!browser.rows.is_empty() || browser.searching())
            }
            _ => false,
        };
        if !valid {
            self.focus = if browser.detail.is_some() {
                Target::CriterionPlay
            } else if browser.searching() {
                Target::CriterionSearch
            } else if browser.rows.is_empty() {
                Target::CriterionRetry
            } else {
                Target::Film(0, 0)
            };
        }
    }

    pub fn criterion_direction(&mut self, direction: Direction) -> Vec<Effect> {
        self.criterion.playing = false;
        if self.focus == Target::CriterionSearch {
            // Down from the search field: the top row on screen, where it is scrolled to.
            let browser = &mut self.criterion;
            if matches!(direction, Direction::Down) && !browser.rows.is_empty() {
                let (row, card) = browser
                    .above
                    .filter(|&(row, card)| browser.film(row, card).is_some())
                    .unwrap_or_else(|| {
                        let row = browser.first_row.min(browser.rows.len() - 1);
                        (
                            row,
                            browser
                                .first_card(row)
                                .min(browser.rows[row].films.len() - 1),
                        )
                    });
                browser.reveal(row, card);
                self.focus = Target::Film(row, card);
                self.dirty = true;
            }
            return vec![];
        }
        if self.criterion.detail.is_some() {
            self.criterion_detail_direction(direction);
            return vec![];
        }
        let Target::Film(row, card) = self.focus else {
            return vec![];
        };
        if row == 0 && matches!(direction, Direction::Up) {
            // A page has no search field above its rows.
            if self.criterion.page.is_some() {
                return vec![];
            }
            self.criterion.above = Some((row, card));
            self.focus = Target::CriterionSearch;
            self.dirty = true;
            return vec![];
        }
        let browser = &mut self.criterion;
        let (row, card) = match direction {
            Direction::Left => (row, card.saturating_sub(1)),
            Direction::Right => {
                let last = browser.rows[row].films.len() - 1;
                (row, (card + 1).min(last))
            }
            Direction::Up | Direction::Down => {
                let next = match direction {
                    Direction::Up if row > 0 => row - 1,
                    Direction::Down if row + 1 < browser.rows.len() => row + 1,
                    _ => return vec![],
                };
                // The card under or over this one on screen, or the row's last card: rows
                // differ in how wide their cards are.
                let place = card.saturating_sub(browser.first_card(row)) as f32;
                let across = place * (browser.rows[row].shape.card().0 + GAP);
                let place = (across / (browser.rows[next].shape.card().0 + GAP)).round() as usize;
                let first = browser.first_card(next);
                (
                    next,
                    (first + place).min(browser.rows[next].films.len() - 1),
                )
            }
        };
        browser.reveal(row, card);
        self.focus = Target::Film(row, card);
        self.dirty = true;
        vec![]
    }

    /// Moving about a detail page: Play, and under it a series' episodes.
    fn criterion_detail_direction(&mut self, direction: Direction) {
        let Some(detail) = &mut self.criterion.detail else {
            return;
        };
        let last = match detail.episodes().len() {
            0 => return,
            count => count - 1,
        };
        let focus = match (&self.focus, direction) {
            // Down from Play: the leftmost episode on screen.
            (Target::CriterionPlay, Direction::Down) => detail.first_episode.min(last),
            (Target::CriterionPlay, _) => return,
            (Target::CriterionEpisode(_), Direction::Up) => {
                self.focus = Target::CriterionPlay;
                self.dirty = true;
                return;
            }
            (Target::CriterionEpisode(episode), Direction::Left) => episode.saturating_sub(1),
            (Target::CriterionEpisode(episode), Direction::Right) => (episode + 1).min(last),
            _ => return,
        };
        detail.reveal_episode(focus);
        if self.criterion.animated.is_none() {
            self.criterion.animated = Some(crate::clock::now());
        }
        self.focus = Target::CriterionEpisode(focus);
        self.dirty = true;
    }

    pub fn criterion_activate(&mut self) -> Vec<Effect> {
        match self.focus {
            Target::Film(row, card) => {
                self.open_film(row, card);
                vec![]
            }
            Target::CriterionPlay => match self.criterion.detail.as_ref().map(Detail::play_film) {
                Some(film) => self.play(film),
                None => vec![],
            },
            // An episode plays on its series' page, which starts it.
            Target::CriterionEpisode(episode) => {
                match self
                    .criterion
                    .detail
                    .as_ref()
                    .and_then(|detail| detail.episodes().get(episode).filter(|_| !detail.failed))
                {
                    Some(episode) => {
                        let episode = episode.clone();
                        self.play(episode)
                    }
                    None => vec![],
                }
            }
            Target::CriterionSearch => {
                self.open_criterion_search();
                vec![]
            }
            Target::CriterionRetry => {
                let browser = &mut self.criterion;
                if let Some(page) = &mut browser.page {
                    // The page that did not load, again.
                    page.loading = true;
                    page.failed = false;
                    browser.page_request = Some(page.link.clone());
                    self.dirty = true;
                    return vec![];
                }
                browser.requested = true;
                browser.loading = true;
                browser.error = None;
                self.dirty = true;
                vec![]
            }
            _ => vec![],
        }
    }

    /// Opens a film's detail page, with Play focused.
    fn open_film(&mut self, row: usize, card: usize) {
        let browser = &mut self.criterion;
        let Some(film) = browser.film(row, card).cloned() else {
            return;
        };
        if film.kind == Kind::Page {
            self.open_page(row, card, film);
            return;
        }
        self.show_detail(film, row, card);
    }

    /// Opens one film's or series' detail page, wherever it was chosen: a card on the rows,
    /// or a title the Search tab found on the Channel.
    fn show_detail(&mut self, film: Film, row: usize, card: usize) {
        let browser = &mut self.criterion;
        let details = browser.described.get(&film.id).cloned();
        // One request per film at a time: reopening a page still loading asks again for nothing.
        if details.is_none() && browser.describing.insert(film.id.clone()) {
            browser.details_request = Some(film.clone());
        }
        browser.detail = Some(Detail {
            film,
            row,
            card,
            details,
            failed: false,
            hero: None,
            hero_pending: false,
            hero_failed: false,
            shown: if self.preferences.reduced_motion {
                1.
            } else {
                0.
            },
            first_episode: 0,
            scroll_episode: 0.,
        });
        if browser.animated.is_none() {
            browser.animated = Some(crate::clock::now());
        }
        self.focus = Target::CriterionPlay;
        self.dirty = true;
    }

    /// Opens a collection, a category or a browse page of the Channel in place of the rows,
    /// which are put aside for Back. Its own rows arrive from the catalog worker.
    fn open_page(&mut self, row: usize, card: usize, film: Film) {
        let browser = &mut self.criterion;
        let Some(link) = film.link.filter(|link| opens(link)) else {
            return;
        };
        if browser.below.len() >= DEPTH {
            return;
        }
        // "See more" is named after its row.
        let title = if film.id.starts_with("more-") {
            browser.rows[row].title.clone()
        } else {
            film.title
        };
        let level = Channel {
            rows: std::mem::take(&mut browser.rows),
            first_row: browser.first_row,
            first_card: std::mem::take(&mut browser.first_card),
            focus: Target::Film(row, card),
            page: browser.page.take(),
        };
        browser.below.push(level);
        browser.page = Some(Opened {
            link: link.clone(),
            title,
            text: String::new(),
            loading: true,
            failed: false,
        });
        browser.page_request = Some(link);
        browser.above = None;
        browser.first_row = 0;
        browser.settle();
        self.focus = Target::CriterionRetry;
        self.dirty = true;
    }

    /// Back on a page: the rows it was opened from, with its card focused.
    fn close_page(&mut self) -> bool {
        let browser = &mut self.criterion;
        let Some(level) = browser.below.pop() else {
            return false;
        };
        browser.rows = level.rows;
        browser.first_row = level.first_row;
        browser.first_card = level.first_card;
        browser.page = level.page;
        browser.page_request = None;
        browser.settle();
        self.focus = level.focus;
        self.reconcile_criterion_focus();
        self.dirty = true;
        true
    }

    /// A page to ask the catalog worker for, once.
    pub fn criterion_page_request(&mut self) -> Option<String> {
        self.criterion.page_request.take()
    }

    /// A page's rows from the catalog worker, shown if that page is still the one open.
    pub fn accept_criterion_page(&mut self, (link, listing): Paged) {
        let open = self.criterion_open();
        let browser = &mut self.criterion;
        let Some(page) = browser
            .page
            .as_mut()
            .filter(|page| page.link == link && page.loading)
        else {
            return;
        };
        page.loading = false;
        match listing {
            Ok(listing) if !listing.rows.is_empty() => {
                if !listing.title.is_empty() {
                    page.title = listing.title;
                }
                page.text = listing.text;
                browser.rows = listing.rows;
                browser.first_card = vec![0; browser.rows.len()];
                browser.first_row = 0;
                browser.settle();
                if open && browser.detail.is_none() {
                    self.focus = Target::Film(0, 0);
                }
            }
            _ => page.failed = true,
        }
        self.reconcile_criterion_focus();
        self.dirty = true;
    }

    /// Back on the detail page: the rows again, with the film focused.
    fn close_film(&mut self) {
        let Some(detail) = self.criterion.detail.take() else {
            return;
        };
        self.criterion.cancel_details_request();
        // A lookup for Play answered after this only keeps the film's page; it opens nothing.
        self.criterion.resolving = None;
        self.criterion.resolve_request = None;
        self.focus = Target::Film(detail.row, detail.card);
        self.criterion.reveal(detail.row, detail.card);
        self.reconcile_criterion_focus();
        self.dirty = true;
    }

    /// Opens a film in the player, once its page on the Channel is known.
    fn play(&mut self, film: Film) -> Vec<Effect> {
        match film.link {
            Some(link) => {
                // A film still being looked up is not opened after this one.
                self.criterion.resolving = None;
                self.criterion.resolve_request = None;
                self.criterion.playing = true;
                vec![Effect::LaunchTitle {
                    app: PLAYER.into(),
                    service: SERVICE.into(),
                    link,
                }]
            }
            // Listed by TMDB: its page on the Channel is looked up first.
            None => {
                self.criterion.resolving = Some(film.id.clone());
                self.criterion.resolve_request = Some(film);
                self.notify(self.preferences.language.t("opening"));
                self.dirty = true;
                vec![]
            }
        }
    }

    /// A film whose details to look up, once.
    pub fn criterion_details_request(&mut self) -> Option<Film> {
        self.criterion.details_request.take()
    }

    /// A film's details from the catalog worker.
    pub fn accept_criterion_details(&mut self, (id, details): Described) {
        let browser = &mut self.criterion;
        browser.describing.remove(&id);
        if let Ok(details) = &details {
            browser.described.insert(id.clone(), details.clone());
        }
        if let Some(detail) = browser.detail.as_mut().filter(|d| d.film.id == id) {
            match details {
                Ok(details) => detail.details = Some(details),
                Err(_) => detail.failed = true,
            }
            // A page read again may list fewer episodes than the row is scrolled to, or than
            // is focused.
            let last = detail.episodes().len().saturating_sub(1);
            detail.first_episode = detail.first_episode.min(last);
            detail.scroll_episode = detail.scroll_episode.min(last as f32);
            self.reconcile_criterion_focus();
            self.dirty = true;
        }
    }

    /// One animation step of the rows and the detail page.
    pub fn criterion_tick(&mut self) {
        if self.criterion_open() {
            self.dirty |= self
                .criterion
                .animate(self.preferences.reduced_motion, crate::clock::now());
        }
    }

    pub fn criterion_animating(&self) -> bool {
        self.criterion_open() && self.criterion.settling()
    }

    /// A film whose page to look up, once.
    pub fn criterion_resolve_request(&mut self) -> Option<Film> {
        self.criterion.resolve_request.take()
    }

    /// A film's page was found: it is kept on the film, and the film opens if it is still the
    /// one chosen and the screen is still open.
    pub fn criterion_resolved(&mut self, id: &str, link: String) -> Vec<Effect> {
        let browser = &mut self.criterion;
        if film_page(&link) {
            let detail = browser.detail.as_mut().map(|detail| &mut detail.film);
            let channel = browser
                .channel
                .as_mut()
                .map(|channel| &mut channel.rows)
                .into_iter()
                .flatten();
            for film in browser
                .rows
                .iter_mut()
                .chain(channel)
                .flat_map(|row| &mut row.films)
                .chain(browser.catalog.iter_mut().map(|film| &mut film.listed.film))
                .chain(detail)
            {
                if film.id == id {
                    film.link = Some(link.clone());
                }
            }
        }
        if browser.resolving.as_deref() != Some(id) {
            return vec![];
        }
        browser.resolving = None;
        if !self.criterion_open() {
            return vec![];
        }
        self.criterion.playing = true;
        vec![Effect::LaunchTitle {
            app: PLAYER.into(),
            service: SERVICE.into(),
            link,
        }]
    }

    pub fn criterion_back(&mut self) -> Vec<Effect> {
        self.criterion.playing = false;
        if self.criterion.detail.is_some() {
            self.close_film();
            return vec![];
        }
        if self.close_page() {
            return vec![];
        }
        if self.criterion.searching() {
            if self.focus == Target::CriterionSearch {
                // Back from the field ends the search: the Channel's rows, as they were left.
                self.criterion.query.clear();
                self.end_criterion_search();
            } else {
                // Back from a result returns to the field, which keeps the search.
                self.focus = Target::CriterionSearch;
            }
            self.reconcile_criterion_focus();
            self.dirty = true;
            return vec![];
        }
        self.close_criterion();
        vec![]
    }

    /// OK on the search field: the keyboard comes up over the screen, which stays drawn
    /// behind it, its results following what is typed.
    pub fn open_criterion_search(&mut self) {
        // Search is the Channel's, from its home; a page has no field.
        if self.criterion.page.is_some() {
            return;
        }
        let Some(Overlay::Criterion { restore }) = self.overlay.clone() else {
            return;
        };
        self.criterion.typing = Some(restore);
        self.open_keyboard(crate::state::TextField::Criterion);
    }

    /// The keyboard closed by any route: the screen comes back, focused on the search field.
    pub(crate) fn commit_criterion_search(&mut self) {
        let Some(restore) = self.criterion.typing.take() else {
            return;
        };
        self.overlay = Some(Overlay::Criterion { restore });
        self.panel_started = None;
        self.focus = Target::CriterionSearch;
        self.reconcile_criterion_focus();
        self.dirty = true;
    }

    /// Enter on the keyboard: the first result, when there is one.
    pub(crate) fn focus_first_criterion_result(&mut self) {
        if self.criterion_open() && self.criterion.searching() && !self.criterion.rows.is_empty() {
            self.focus = Target::Film(0, 0);
            self.criterion.reveal(0, 0);
            self.criterion.settle();
        }
    }

    /// The search text changed: its results replace the rows, or, once it is empty again,
    /// the Channel's rows come back as they were left.
    /// Opens the Criterion screen on one title of the Channel's, as the Search tab's result
    /// for it does: its detail page, with Play. The screen is left on the Channel's rows
    /// behind it, so Back returns there rather than to an empty screen.
    pub fn open_criterion_title(&mut self, film: Film) {
        self.open_criterion();
        self.criterion.query.clear();
        self.end_criterion_search();
        self.show_detail(film, 0, 0);
        self.reconcile_criterion_focus();
    }

    /// What to ask the Channel's own search, once typing has paused. Each query is asked
    /// once: deleting a letter and typing it again reads the reply already kept.
    pub fn criterion_find_request(&mut self) -> Option<String> {
        let now = crate::clock::now();
        let browser = &mut self.criterion;
        let query = browser.query.trim().to_owned();
        if query.chars().count() < FOUND_MIN || browser.answered(&query) {
            return None;
        }
        if now < browser.typed_at? + FOUND_DEBOUNCE {
            return None;
        }
        browser.typed_at = None;
        browser.asking.insert(query.to_lowercase()).then_some(query)
    }

    /// What the Channel's search answered. A reply for an older query is kept all the same:
    /// its titles are searched again against what is typed now.
    pub fn accept_criterion_found(&mut self, (query, films): Found) {
        let browser = &mut self.criterion;
        browser.asking.remove(&query.to_lowercase());
        let Ok(films) = films else {
            return;
        };
        let answer = index(films.into_iter().map(|film| Listed {
            film,
            original: String::new(),
            popularity: 0.,
        }));
        let key = query.to_lowercase();
        browser.found.retain(|(asked, _)| *asked != key);
        browser.found.push((key, answer));
        // A visit's answers are kept, not every one ever given.
        if browser.found.len() > FOUND_KEPT {
            browser.found.remove(0);
        }
        if !browser.query.trim().is_empty() {
            self.criterion_search_changed();
        }
        self.dirty = true;
    }

    pub(crate) fn criterion_search_changed(&mut self) {
        let browser = &mut self.criterion;
        if browser.query.trim().is_empty() {
            self.end_criterion_search();
            return;
        }
        if !browser.answered(&browser.query) {
            browser.typed_at = Some(crate::clock::now());
        }
        // TMDB's catalog is films only, so the Channel's own rows supply the series; without
        // a catalog those rows are all search has, films included.
        // The Channel's own search knows titles neither TMDB nor the rows do; it answers a
        // moment later, so what is already here is searched meanwhile.
        let rows = browser
            .catalog
            .is_empty()
            .then(|| index_rows(browser.channel_rows()));
        let mut indexes: Vec<&[Indexed]> = match &rows {
            Some(rows) => vec![rows],
            None => vec![&browser.catalog, &browser.series],
        };
        indexes.extend(browser.found.iter().map(|(_, answer)| answer.as_slice()));
        let films = search_all(&browser.query, &indexes);
        let language = self.preferences.language;
        // A row of films by title, then a row for each director and actor found.
        let mut rows = Vec::new();
        if !films.is_empty() {
            rows.push(Row::new(
                language.format("criterionResults", &[("query", browser.query.trim())]),
                films,
            ));
        }
        for person in search_people(&browser.query, &browser.people) {
            let films: Vec<Film> = person
                .films
                .iter()
                .filter_map(|film| browser.catalog.get(*browser.by_tmdb.get(film)?))
                .map(|film| film.listed.film.clone())
                .take(FILM_LIMIT)
                .collect();
            if films.is_empty() {
                continue;
            }
            let key = match person.role {
                Role::Director => "criterionDirectedBy",
                Role::Actor => "criterionWith",
            };
            rows.push(Row::new(
                language.format(key, &[("name", &person.name)]),
                films,
            ));
        }
        // The same results (more credits arrived, or a space was typed): they stay as they
        // are scrolled and focused. The field and the nothing-found message still show what
        // was typed, so the screen is drawn again.
        if browser.channel.is_some() && rows == browser.rows {
            self.dirty = true;
            return;
        }
        if browser.channel.is_none() {
            browser.channel = Some(Channel {
                rows: std::mem::take(&mut browser.rows),
                first_row: browser.first_row,
                first_card: std::mem::take(&mut browser.first_card),
                focus: match (&self.focus, browser.above) {
                    (focus @ Target::Film(..), _) => focus.clone(),
                    (_, Some((row, card))) => Target::Film(row, card),
                    _ => Target::Film(browser.first_row, browser.first_card(browser.first_row)),
                },
                page: None,
            });
        }
        // Results that change while one of them is focused (credits are still loading): the
        // film stays focused and on screen, wherever it has moved to. A new search has the
        // field focused instead, and starts at the top.
        let focused = match (&browser.detail, &self.focus) {
            (Some(detail), _) => Some(detail.film.id.clone()),
            (None, Target::Film(row, card)) => browser.film(*row, *card).map(|f| f.id.clone()),
            _ => None,
        };
        browser.above = None;
        browser.first_row = 0;
        browser.first_card = vec![0; rows.len()];
        browser.rows = rows;
        let was_focused = focused.is_some();
        let found = focused.and_then(|id| {
            browser.rows.iter().enumerate().find_map(|(r, row)| {
                let c = row.films.iter().position(|film| film.id == id)?;
                Some((r, c))
            })
        });
        // The focused film is gone: the top of the results, so Back from an open page does
        // not land on some other film.
        let (row, card) = found.unwrap_or((0, 0));
        browser.reveal(row, card);
        match &mut browser.detail {
            Some(detail) => (detail.row, detail.card) = (row, card),
            // A film was focused: it keeps the focus, or, when it is gone, the first result
            // takes it rather than whatever film now sits at its index. With the field
            // focused (a search being typed) there is nothing to move.
            None if was_focused => self.focus = Target::Film(row, card),
            None => {}
        }
        self.criterion.settle();
        // Results replace each other as typing goes on: a focused one may no longer exist.
        if self.criterion_open() {
            self.reconcile_criterion_focus();
        }
        self.dirty = true;
    }

    /// Puts the Channel's rows back where they were before the search.
    fn end_criterion_search(&mut self) {
        let browser = &mut self.criterion;
        let Some(channel) = browser.channel.take() else {
            return;
        };
        browser.above = None;
        browser.rows = channel.rows;
        browser.first_row = channel.first_row;
        browser.first_card = channel.first_card;
        browser.settle();
        if self.criterion_open() && self.criterion.detail.is_none() {
            self.focus = channel.focus;
            self.reconcile_criterion_focus();
        }
        self.dirty = true;
    }

    /// Whether to ask the catalog worker for the whole catalog now.
    pub fn criterion_catalog_requested(&mut self) -> bool {
        std::mem::take(&mut self.criterion.catalog_requested)
    }

    /// The whole catalog from the catalog worker. An empty one (no TMDB token, or TMDB away)
    /// does not replace one already had.
    pub fn accept_criterion_catalog(&mut self, Indexing { films, fresh_for }: Indexing) {
        if let Some(left) = fresh_for {
            // The copy's own remaining life, so rereading it does not put the next read off.
            self.criterion.catalog_fresh = Some(crate::clock::now() + left);
        }
        if films.is_empty() && !self.criterion.catalog.is_empty() {
            return;
        }
        let browser = &mut self.criterion;
        browser.by_tmdb = films
            .iter()
            .enumerate()
            .filter_map(|(index, film)| Some((film.listed.film.tmdb?, index)))
            .collect();
        browser.catalog = films;
        if browser.searching() {
            self.criterion_search_changed();
        }
    }

    /// The Channel's directors and actors from the catalog worker.
    pub fn accept_criterion_people(&mut self, Credited { people, complete }: Credited) {
        // The search field names what it searches, so it follows the first people known.
        self.dirty |= self.criterion.people.is_empty() != people.is_empty();
        self.criterion.people = people;
        self.criterion.people_complete = complete;
        if self.criterion.searching() {
            self.criterion_search_changed();
        }
    }

    /// Whether to ask the catalog worker for rows now.
    pub fn criterion_load_requested(&mut self) -> bool {
        std::mem::take(&mut self.criterion.requested)
    }

    /// Artwork to fetch for the cards on and near the screen, with every image the worker should
    /// still load (`posters::Service::want`), or None when nothing changed. Artwork that moved
    /// away from the screen is dropped.
    pub fn criterion_image_requests(
        &mut self,
    ) -> Option<(Vec<String>, Vec<crate::posters::Request>)> {
        if !self.criterion_visible() {
            return None;
        }
        let browser = &mut self.criterion;
        let nearby: Vec<(String, Film, Shape)> = browser
            .nearby()
            .into_iter()
            .map(|(film, shape)| (art_key(shape, &film.id), film.clone(), shape))
            .collect();
        let before = browser.images.len();
        browser
            .images
            .retain(|key, _| nearby.iter().any(|(wanted, ..)| wanted == key));
        let mut requests = Vec::new();
        for (key, film, shape) in &nearby {
            if browser.images.contains_key(key)
                || browser.pending.contains(key)
                || browser.failed.contains(key)
            {
                continue;
            }
            // TMDB has no 16:9 image for some films: their cards show the title.
            if film.image.is_empty() {
                browser.failed.insert(key.clone());
                continue;
            }
            browser.pending.insert(key.clone());
            requests.push(crate::posters::Request {
                show_id: image_key(key),
                url: film.card_image(),
                size: shape.decode(),
            });
        }
        // Requests for cards no longer nearby are skipped by the worker; forget them here.
        browser
            .pending
            .retain(|key| nearby.iter().any(|(wanted, ..)| wanted == key));
        let mut wanted: Vec<String> = nearby.iter().map(|(key, ..)| image_key(key)).collect();
        let mut hero_changed = false;
        if let Some(detail) = &mut browser.detail {
            wanted.push(hero_key(&detail.film.id));
            if detail.film.image.is_empty() {
                detail.hero_failed = true;
            }
            if detail.hero.is_none() && !detail.hero_pending && !detail.hero_failed {
                detail.hero_pending = true;
                hero_changed = true;
                requests.push(crate::posters::Request {
                    show_id: hero_key(&detail.film.id),
                    url: detail.film.hero(),
                    size: HERO_SIZE,
                });
            }
        }
        if requests.is_empty() && browser.images.len() == before && !hero_changed {
            return None;
        }
        Some((wanted, requests))
    }

    pub fn accept_criterion_image(&mut self, key: &str, image: Option<Arc<Frame>>) {
        if let Some(id) = key.strip_prefix(HERO_PREFIX) {
            if let Some(detail) = self
                .criterion
                .detail
                .as_mut()
                .filter(|detail| detail.film.id == id && detail.hero_pending)
            {
                detail.hero_pending = false;
                match image {
                    Some(image) => detail.hero = Some(image),
                    None => detail.hero_failed = true,
                }
                self.dirty = true;
            }
            return;
        }
        let Some(id) = key.strip_prefix(IMAGE_PREFIX) else {
            return;
        };
        let browser = &mut self.criterion;
        if !browser.pending.remove(id) {
            return;
        }
        match image {
            Some(image) => {
                browser.images.insert(id.to_owned(), image);
            }
            None => {
                browser.failed.insert(id.to_owned());
            }
        }
        self.dirty = true;
    }
}

const IMAGE_PREFIX: &str = "criterion:";
const HERO_PREFIX: &str = "criterion-hero:";

/// The image worker's ID for a film's detail-page backdrop.
pub fn hero_key(id: &str) -> String {
    format!("{HERO_PREFIX}{id}")
}

/// What a card's artwork is kept under: a film in a row of posters has other artwork than in
/// a row of stills.
pub fn art_key(shape: Shape, id: &str) -> String {
    match shape {
        Shape::Wide => id.to_owned(),
        shape => format!("{id}/{shape:?}"),
    }
}

/// The image worker's ID for a film's artwork, unique among Luma's posters.
pub fn image_key(id: &str) -> String {
    format!("{IMAGE_PREFIX}{id}")
}

#[cfg(test)]
#[path = "criterion-tests.rs"]
mod tests;
