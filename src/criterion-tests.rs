use super::*;
use crate::model::Preferences;
use crate::state::Page;

const PAGE: &str = include_str!("../tests/fixtures/criterion/home.html");
const FILM_PAGE: &str = include_str!("../tests/fixtures/criterion/film.html");
const SERIES_PAGE: &str = include_str!("../tests/fixtures/criterion/series.html");
const SEARCH_REPLY: &str = include_str!("../tests/fixtures/criterion/search.json");
const SERIES_LINK: &str = "https://www.criterionchannel.com/series/u6s4Vv2S/the-prisoner";

fn film(id: &str, title: &str) -> Film {
    Film {
        id: id.into(),
        title: title.into(),
        year: "1944".into(),
        length: "1 hr 28 min".into(),
        link: Some(format!(
            "{ORIGIN}/films/{id}/{}",
            title.to_lowercase().replace(' ', "-")
        )),
        tmdb: None,
        image: format!("https://img.jwplayer.com/v1/media/{id}/images/regalia_16x9.webp"),
        kind: Kind::Film,
    }
}

/// A series card, as the Channel's rows carry them.
fn prisoner() -> Film {
    Film {
        id: "u6s4Vv2S".into(),
        title: "The Prisoner".into(),
        year: "1967".into(),
        length: String::new(),
        link: Some(SERIES_LINK.into()),
        tmdb: None,
        image: "https://img.jwplayer.com/v1/media/u6s4Vv2S/images/regalia_16x9.webp".into(),
        kind: Kind::Series,
    }
}

/// Rows with a series among the films of the first.
fn rows_with_a_series(sizes: &[usize]) -> Vec<Row> {
    let mut listing = rows(sizes);
    listing[0].films.push(prisoner());
    listing
}

fn rows(sizes: &[usize]) -> Vec<Row> {
    sizes
        .iter()
        .enumerate()
        .map(|(r, &n)| {
            Row::new(
                format!("Row {r}"),
                (0..n)
                    .map(|c| film(&format!("film{r}x{c:02}"), &format!("Film {r} {c}")))
                    .collect(),
            )
        })
        .collect()
}

fn opened(sizes: &[usize]) -> State {
    let mut state = State::new(Preferences::default());
    state.sync_custom_tiles();
    // Opened from its tile among the Home favorites, where Back returns.
    state.preferences.favorites = Some(vec![APP.into()]);
    state.page = Page::Home;
    state.focus = Target::App(APP.into());
    assert_eq!(state.activate(), vec![Effect::Launch(APP.into())]);
    state.open_criterion();
    state.accept_criterion(Reply {
        rows: Ok(rows(sizes)),
        stale: false,
    });
    state
}

fn cache(name: &str) -> DiskCache {
    let dir = std::env::temp_dir().join(format!("luma-criterion-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    DiskCache::new(dir, 1024 * 1024)
}

#[test]
fn the_home_page_gives_its_film_rows_in_order() {
    let rows = parse(PAGE);
    let titles: Vec<_> = rows.iter().map(|row| row.title.as_str()).collect();
    // The hero has no heading of its own.
    assert_eq!(
        titles,
        [
            "",
            "Popular Movies",
            "Leaving November 30",
            "Featured Collections"
        ]
    );
    // The hero: one card for what it features, with the Channel's words about it.
    let hero = &rows[0];
    assert_eq!(hero.shape, Shape::Hero);
    assert!(hero.text.starts_with("The Hollywood icon"));
    assert_eq!(
        hero.films,
        [Film {
            id: "lWUAMRZo".into(),
            title: "Starring Gene Tierney".into(),
            year: String::new(),
            length: String::new(),
            link: Some(
                "https://www.criterionchannel.com/collections/lWUAMRZo/starring-gene-tierney"
                    .into()
            ),
            tmdb: None,
            image: "https://cc.criterion.com/uploads/storyBlocks/493/thumbnails/S_TIERNEY_GENE_collection_hero_wide_1920x0.webp".into(),
            kind: Kind::Page,
        }]
    );
    let popular = &rows[1].films;
    // Ten films, then "See more": the category the row is drawn from.
    assert_eq!(popular.len(), 11);
    assert_eq!(
        (popular[10].kind, popular[10].link.as_deref()),
        (
            Kind::Page,
            Some("https://www.criterionchannel.com/categories/QGtQj94z/popular-now")
        )
    );
    // Collections are cards too, with how many films they hold.
    let collection = &rows[3].films[0];
    assert_eq!(
        (
            collection.kind,
            collection.title.as_str(),
            collection.year.as_str()
        ),
        (Kind::Page, "Starring Gene Tierney", "10 Films")
    );
    assert_eq!(
        popular[1],
        Film {
            id: "oZkRW7X1".into(),
            title: "Laura".into(),
            year: "1944".into(),
            length: "1 hr 28 min".into(),
            link: Some("https://www.criterionchannel.com/films/oZkRW7X1/laura".into()),
            tmdb: None,
            image: "https://img.jwplayer.com/v1/media/oZkRW7X1/images/regalia_16x9.webp?fallback=default_16x9&width=480".into(),
            kind: Kind::Film,
        }
    );
    assert_eq!(popular[1].details(), "1944 · 1 hr 28 min");
    // Every film appears once per row, with a title.
    for row in &rows {
        for (i, film) in row.films.iter().enumerate() {
            assert!(!film.title.is_empty());
            assert!(row.films[..i].iter().all(|other| other.id != film.id));
        }
    }
}

fn collection_page(films: &[(&str, &str)]) -> String {
    let cards: String = films
        .iter()
        .map(|(id, title)| {
            format!(
                r#"<li><a href="/films/{id}/a-film"></a><h3 id="playlist-card-title-{id}">{title}</h3></li>"#
            )
        })
        .collect();
    format!(r#"<h1>Collection</h1><section><ul class="x_grid">{cards}</ul></section>"#)
}

#[test]
fn featured_collections_follow_the_home_pages_rows() {
    let featured = featured(&parse(PAGE));
    assert_eq!(
        featured[0],
        Collection {
            title: "Starring Gene Tierney".into(),
            link: "https://www.criterionchannel.com/collections/lWUAMRZo/starring-gene-tierney"
                .into(),
        }
    );
    assert!(featured.len() > 12 && featured.len() < COLLECTION_LIMIT);
    let asked = std::sync::Mutex::new(Vec::new());
    let get = |url: &str| {
        asked.lock().unwrap().push(url.to_owned());
        match url {
            "https://www.criterionchannel.com/" => Ok(PAGE.to_owned()),
            url if url == featured[1].link => Err("HTTP 503".into()),
            url if url == featured[2].link => Ok(collection_page(&[("only1234", "Alone")])),
            _ => Ok(collection_page(&[
                ("abcd1234", "First"),
                ("efgh5678", "Second"),
            ])),
        }
    };
    let refresh = channel_rows(&get).unwrap();
    // A collection whose page failed is missing: the rows are read again next visit.
    assert!(!refresh.complete);
    let rows = refresh.rows;
    let titles: Vec<_> = rows.iter().map(|row| row.title.as_str()).collect();
    // The page's own rows first; a collection that fails or holds one film gives no row.
    assert_eq!(
        titles[..6],
        [
            "",
            "Popular Movies",
            "Leaving November 30",
            "Featured Collections",
            "Starring Gene Tierney",
            featured[3].title.as_str()
        ]
    );
    // Every featured collection is read.
    assert_eq!(rows.len(), 4 + featured.len() - 2);
    assert_eq!(asked.lock().unwrap().len(), 1 + featured.len());
    assert_eq!(rows[4].films[1].title, "Second");

    // A collection the home page already shows as a row is not read again.
    let home = format!(
        r#"{PAGE}<section><h2>starring gene tierney</h2>{}</section>"#,
        collection_page(&[("ijkl9012", "Laura"), ("mnop3456", "Whirlpool")])
            .replace("<section>", "")
            .replace("</section>", "")
    );
    let get = |url: &str| match url {
        "https://www.criterionchannel.com/" => Ok(home.clone()),
        url if url == featured[0].link => panic!("read a collection that is already a row"),
        _ => Err("offline".into()),
    };
    let refresh = channel_rows(&get).unwrap();
    assert_eq!((refresh.rows.len(), refresh.complete), (5, false));
    assert!(channel_rows(&|_| Ok("<html>Service unavailable</html>".into())).is_err());
    assert!(channel_rows(&|_| Err("offline".into())).is_err());
}

#[test]
fn card_markup_is_read_defensively() {
    let html = r#"<section><h2 class="a_title">Noir &amp; Neo&#x2d;Noir</h2><ul class="x_rail">
        <li><a href="/films/abcd1234/people-s-hero"></a>
            <h3 id="playlist-card-title-abcd1234">People&#x27;s   Hero</h3>
            <span class="z_metaLeft">1988</span></li>
        <li><a href="/films/abcd1234/people-s-hero"></a></li>
        <li><a href="/films/bad/x"></a><h3 id="playlist-card-title-bad">Short id</h3></li>
        <li><a href="/films/efgh5678/Bad Slug"></a></li>
        <li><a href="/films/ijkl9012/untitled"></a></li>
        <li><a href="/films/mnop3456/m"></a><h3 id="playlist-card-title-mnop3456">M</h3>
            <span class="z_metaRight">1 hr 39 min</span></li>
        </ul></section><section><h2>One film</h2><ul class="x_rail"><li><a href="/films/qrst7890/x"></a>
        <h3 id="playlist-card-title-qrst7890">X</h3></li></ul></section>
        <section><h2>Not a list of cards</h2><ul class="x_menu"><li><a href="/films/uvwx1234/y"></a>
        <h3 id="playlist-card-title-uvwx1234">Y</h3></li><li><a href="/films/yzab5678/z"></a>
        <h3 id="playlist-card-title-yzab5678">Z</h3></li></ul></section>"#;
    let rows = parse(html);
    assert_eq!(rows.len(), 1, "a row of one is not a row");
    assert_eq!(rows[0].title, "Noir & Neo-Noir");
    let films: Vec<_> = rows[0]
        .films
        .iter()
        .map(|film| (film.id.as_str(), film.title.as_str(), film.details()))
        .collect();
    assert_eq!(
        films,
        [
            ("abcd1234", "People's Hero", "1988".to_owned()),
            ("mnop3456", "M", "1 hr 39 min".to_owned()),
        ]
    );
    assert!(parse("<html>Service unavailable</html>").is_empty());
    assert_eq!(
        clean("a &bogus; b &#0; &#xD800;"),
        "a &bogus; b &#0; &#xD800;"
    );
}

#[test]
fn the_catalog_uses_a_fresh_copy_and_shows_an_old_one_while_reloading() {
    let cache = cache("load");
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let page = || Ok(parse(PAGE).into());
    let offline = || Err("offline".to_owned());

    // Nothing stored and no network: an error.
    let replies = load(&cache, &offline, now);
    assert!(matches!(&replies[..], [Reply { rows: Err(_), .. }]));

    let replies = load(&cache, &page, now);
    assert!(matches!(&replies[..], [Reply { rows: Ok(rows), stale: false }] if rows.len() == 4));
    // Fresh: from disk, without the network.
    let replies = load(&cache, &offline, now + Duration::from_secs(3600));
    assert!(matches!(
        &replies[..],
        [Reply {
            rows: Ok(_),
            stale: false
        }]
    ));
    // Old: shown at once, and kept when the network fails.
    let later = now + Duration::from_secs(24 * 3600);
    let replies = load(&cache, &offline, later);
    assert!(matches!(
        &replies[..],
        [Reply {
            rows: Ok(_),
            stale: true
        }]
    ));
    let replies = load(&cache, &page, later);
    assert!(matches!(
        &replies[..],
        [
            Reply { stale: true, .. },
            Reply {
                rows: Ok(_),
                stale: false
            }
        ]
    ));
}

/// TMDB's replies, by path, for `tmdb_rows`.
fn tmdb(
    providers: Value,
    discover: impl Fn(&[(&'static str, String)]) -> Result<Value, String>,
) -> impl Fn(&str, &[(&'static str, String)]) -> Result<Value, String> {
    move |path, query| match path {
        "/3/watch/providers/movie" => Ok(providers.clone()),
        "/3/discover/movie" => discover(query),
        _ => Err(format!("unexpected {path}")),
    }
}

fn movie(id: u64, title: &str) -> Value {
    serde_json::json!({
        "id": id, "title": title, "release_date": "1995-05-31",
        "backdrop_path": format!("/b{id}.jpg"),
    })
}

#[test]
fn tmdb_lists_the_channels_films_by_its_provider_id() {
    let providers = serde_json::json!({"results": [
        {"provider_id": 8, "provider_name": "Netflix"},
        {"provider_id": 258, "provider_name": "Criterion Channel"},
    ]});
    let asked = std::sync::Mutex::new(Vec::new());
    let get = tmdb(providers, |query| {
        asked.lock().unwrap().push(query.to_vec());
        let genre = query.iter().find(|(name, _)| *name == "with_genres");
        Ok(match genre.map(|(_, value)| value.as_str()) {
            // A genre with one film is not a row.
            Some("99") => serde_json::json!({"results": [movie(1, "One")]}),
            _ => serde_json::json!({"results": [
                movie(406, "La Haine"),
                movie(407, "Rope"),
                // No 16:9 image, or an odd path: left out.
                {"id": 408, "title": "No image", "backdrop_path": null},
                {"id": 409, "title": "Odd", "backdrop_path": "/../x.jpg"},
            ]}),
        })
    });
    let rows = tmdb_rows(&get).unwrap();
    assert_eq!(rows.len(), TMDB_ROWS.len() - 1);
    assert_eq!(rows[0].title, "Popular on the Criterion Channel");
    assert_eq!(
        rows[0].films[0],
        Film {
            id: "tmdb406".into(),
            title: "La Haine".into(),
            year: "1995".into(),
            length: String::new(),
            link: None,
            tmdb: Some(406),
            image: "https://image.tmdb.org/t/p/w780/b406.jpg".into(),
            kind: Kind::Film,
        }
    );
    assert_eq!(rows[0].films.len(), 2);
    for query in asked.lock().unwrap().iter() {
        assert!(query.contains(&("with_watch_providers", "258".into())));
        assert!(query.contains(&("watch_region", "US".into())));
    }

    let none = tmdb(serde_json::json!({"results": []}), |_| {
        Ok(serde_json::json!({}))
    });
    assert!(tmdb_rows(&none).is_err(), "no Criterion provider");
    let failing = tmdb(
        serde_json::json!({"results": [{"provider_id": 258, "provider_name": "Criterion Channel"}]}),
        |_| Err("TMDB: offline".into()),
    );
    assert_eq!(tmdb_rows(&failing), Err("TMDB: offline".into()));
}

struct Fixed(
    Option<Result<Option<String>, String>>,
    std::sync::Mutex<u32>,
);

impl Source for Fixed {
    fn rows(&self) -> Result<Refresh, String> {
        Ok(rows(&[2]).into())
    }
    fn link(&self, _: u64) -> Option<Result<Option<String>, String>> {
        *self.1.lock().unwrap() += 1;
        self.0.clone()
    }
    fn details(&self, film: &Film) -> Result<Details, String> {
        *self.1.lock().unwrap() += 1;
        match film.link {
            Some(_) => Ok(parse_details(FILM_PAGE)),
            None => Err("offline".into()),
        }
    }
}

#[test]
fn a_films_page_comes_from_movie_of_the_night_once_else_the_channels_search() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let page = "https://www.criterionchannel.com/films/3sWhDjsA/la-haine";
    let found = Fixed(Some(Ok(Some(page.into()))), Default::default());
    let cache = cache("links");
    assert_eq!(link(&cache, &found, 406, "La Haine", now), page);
    assert_eq!(link(&cache, &found, 406, "La Haine", now), page);
    assert_eq!(*found.1.lock().unwrap(), 1, "asked once, then from disk");
    let search = "https://www.criterionchannel.com/search?q=La%20Haine%3A%20%C3%A9";
    for source in [
        Fixed(Some(Ok(None)), Default::default()),
        Fixed(Some(Err("quota".into())), Default::default()),
        Fixed(None, Default::default()),
    ] {
        assert_eq!(link(&cache, &source, 1, "La Haine: é", now), search);
    }
    // A search is not kept: the next try asks again.
    let missing = Fixed(Some(Ok(None)), Default::default());
    link(&cache, &missing, 2, "x", now);
    link(&cache, &missing, 2, "x", now);
    assert_eq!(*missing.1.lock().unwrap(), 2);
}

#[test]
fn movie_of_the_night_gives_the_channels_page_for_a_film() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../tests/fixtures/streaming/search-title-bluey.json"
    ))
    .unwrap();
    let shows: Vec<crate::motn_api::Show> =
        serde_json::from_value(fixture["response"].clone()).unwrap();
    let links: Vec<_> = shows.iter().filter_map(criterion_link).collect();
    assert!(
        links.contains(&"https://www.criterionchannel.com/films/3sWhDjsA/three-colors-blue".into()),
        "{links:?}"
    );
}

#[test]
fn a_tmdb_film_opens_once_its_page_is_found() {
    let mut state = opened(&[2]);
    let mut listed = state.criterion.rows[0].films[1].clone();
    listed.link = None;
    listed.tmdb = Some(406);
    state.criterion.rows[0].films[1] = listed.clone();
    state.direction(Direction::Right, &[]);
    assert_eq!(state.activate(), vec![], "the film's page");
    assert_eq!(
        state.criterion_resolve_request(),
        None,
        "Play not chosen yet"
    );
    assert_eq!(state.activate(), vec![], "Play");
    assert_eq!(state.criterion_resolve_request(), Some(listed.clone()));
    assert_eq!(state.criterion_resolve_request(), None, "asked once");
    // A late answer for another film opens nothing.
    assert_eq!(state.criterion_resolved("other", "x".into()), vec![]);
    let page = "https://www.criterionchannel.com/films/3sWhDjsA/la-haine";
    assert_eq!(
        state.criterion_resolved(&listed.id, page.into()),
        vec![Effect::LaunchTitle {
            app: PLAYER.into(),
            service: SERVICE.into(),
            link: page.into(),
        }]
    );
    // Kept on the film: Play opens it at once next time.
    assert_eq!(state.criterion.rows[0].films[1].link.as_deref(), Some(page));
    assert_eq!(state.activate().len(), 1);
    state.back();
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.activate().len(), 1);
}

#[test]
fn the_tile_opens_the_screen_and_back_returns_to_it() {
    let mut state = opened(&[6, 3]);
    assert!(state.criterion_open());
    assert_eq!(state.focus, Target::Film(0, 0));
    assert!(state.criterion_load_requested());
    assert!(!state.criterion_load_requested(), "asked once");
    state.back();
    assert!(!state.criterion_open());
    assert_eq!(state.focus, Target::App(APP.into()));
    assert!(!crate::platform::can_uninstall(APP));
}

#[test]
fn arrows_move_along_rows_and_keep_the_place_on_screen_between_rows() {
    let mut state = opened(&[8, 3, 6]);
    for _ in 0..5 {
        state.direction(Direction::Right, &[]);
    }
    assert_eq!(state.focus, Target::Film(0, 5));
    // The row scrolled: cards 2-5 are on screen, the focused one last.
    assert_eq!(state.criterion.first_card(0), 2);
    // Down: the same place on screen, clamped to the shorter row's end. Focus moves into the
    // second row on screen without scrolling; the third scrolls one row.
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::Film(1, 2));
    assert_eq!(state.criterion.first_row, 0);
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::Film(2, 2));
    assert_eq!(state.criterion.first_row, 1);
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::Film(2, 2), "the last row stays");
    // Up returns to the first row where it was scrolled to.
    state.direction(Direction::Up, &[]);
    assert_eq!(state.criterion.first_row, 1, "row 1 is still on screen");
    state.direction(Direction::Up, &[]);
    assert_eq!(state.focus, Target::Film(0, 4));
    assert_eq!(state.criterion.first_row, 0);
    assert_eq!(state.criterion.first_card(0), 2);
    for _ in 0..10 {
        state.direction(Direction::Right, &[]);
    }
    assert_eq!(state.focus, Target::Film(0, 7), "the row's end stays");
    for _ in 0..10 {
        state.direction(Direction::Left, &[]);
    }
    assert_eq!(state.focus, Target::Film(0, 0));
    assert_eq!(state.criterion.first_card(0), 0);
}

#[test]
fn ok_opens_the_focused_film_in_the_player() {
    let mut state = opened(&[3]);
    state.direction(Direction::Right, &[]);
    // OK opens the film's page, with Play focused and its details asked for.
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.focus, Target::CriterionPlay);
    let detail = state.criterion.detail.as_ref().unwrap();
    assert_eq!(detail.film.id, "film0x01");
    assert_eq!(
        state.criterion_details_request().map(|film| film.id),
        Some("film0x01".into())
    );
    assert_eq!(state.criterion_details_request(), None, "asked once");
    // Arrows stay on Play.
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::CriterionPlay);
    assert_eq!(
        state.activate(),
        vec![Effect::LaunchTitle {
            app: PLAYER.into(),
            service: SERVICE.into(),
            link: "https://www.criterionchannel.com/films/film0x01/film-0-1".into(),
        }]
    );
    assert!(
        state.criterion_open(),
        "the screen stays for Back from the film"
    );
}

#[test]
fn a_failed_load_offers_try_again() {
    let mut state = State::new(Preferences::default());
    state.open_criterion();
    assert!(state.criterion.loading);
    assert_eq!(state.focus, Target::CriterionRetry);
    state.criterion_load_requested();
    state.accept_criterion(Reply {
        rows: Err("offline".into()),
        stale: false,
    });
    assert!(!state.criterion.loading);
    assert!(state.criterion.error.is_some());
    assert_eq!(state.activate(), vec![]);
    assert!(state.criterion_load_requested());
    assert!(state.criterion.loading);
}

#[test]
fn new_rows_keep_the_focused_film() {
    let mut state = opened(&[4, 4]);
    state.direction(Direction::Down, &[]);
    state.direction(Direction::Right, &[]);
    assert_eq!(state.focus, Target::Film(1, 1));
    let mut moved = rows(&[4, 4]);
    moved.swap(0, 1);
    state.accept_criterion(Reply {
        rows: Ok(moved),
        stale: false,
    });
    assert_eq!(state.focus, Target::Film(0, 1));
}

fn frame() -> Arc<Frame> {
    Arc::new(Frame {
        key: "x".into(),
        serial: 1,
        pixels: image::RgbaImage::new(1, 1),
        live: false,
    })
}

fn requested(state: &mut State) -> Vec<String> {
    state
        .criterion_image_requests()
        .map(|(_, requests)| requests.into_iter().map(|r| r.show_id).collect())
        .unwrap_or_default()
}

#[test]
fn artwork_loads_only_near_the_screen_and_a_failure_is_tried_again_next_visit() {
    let mut state = opened(&[10, 10, 10, 10, 10, 10, 10, 10]);
    let first = state.criterion_image_requests().unwrap();
    // Five rows from the top, each the cards on screen and two beyond: not all 80 films.
    assert_eq!(first.1.len(), 5 * (VISIBLE_CARDS + 2));
    assert_eq!(first.0.len(), first.1.len());
    assert_eq!(first.1[0].show_id, image_key("film0x00"));
    assert_eq!(first.1[0].size, IMAGE_SIZE);
    assert!(state.criterion_image_requests().is_none(), "asked once");

    state.accept_criterion_image(&image_key("film0x00"), Some(frame()));
    state.accept_criterion_image(&image_key("film0x01"), None);
    state.accept_criterion_image("poster-for-search", None);
    assert!(state.criterion.images.contains_key("film0x00"));
    // A failure is not asked again during this visit.
    assert!(requested(&mut state).is_empty());

    // Moving down drops artwork that left the screen and asks for the new rows.
    for _ in 0..4 {
        state.direction(Direction::Down, &[]);
    }
    let asked = requested(&mut state);
    assert!(asked.contains(&image_key("film5x00")), "{asked:?}");
    assert!(!state.criterion.images.contains_key("film0x00"));

    state.back();
    assert!(state.criterion_image_requests().is_none(), "closed");
    state.open_criterion();
    for _ in 0..4 {
        state.direction(Direction::Up, &[]);
    }
    // The failed one is tried again on the next visit.
    assert!(requested(&mut state).contains(&image_key("film0x01")));
}

#[test]
fn back_from_a_film_keeps_the_grid_but_the_home_key_closes_it() {
    let mut state = opened(&[3, 3]);
    state.direction(Direction::Down, &[]);
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.activate().len(), 1);
    // Leaving the player relaunches Luma as Home: the film's page is still there.
    state.return_home();
    assert!(state.criterion_open());
    assert_eq!(state.focus, Target::CriterionPlay);
    // Back from the page returns to its card.
    state.back();
    assert!(state.criterion_open());
    assert!(state.criterion.detail.is_none());
    assert_eq!(state.focus, Target::Film(1, 0));
    // Home pressed with Luma in front.
    state.return_home();
    assert!(!state.criterion_open());
}

#[test]
fn a_film_given_up_on_does_not_start_when_its_page_is_found() {
    let page = "https://www.criterionchannel.com/films/3sWhDjsA/la-haine";
    let unlinked = |state: &mut State| {
        let film = &mut state.criterion.rows[0].films[0];
        film.link = None;
        film.tmdb = Some(406);
        film.id.clone()
    };
    // Another film chosen while it was looked up.
    let mut state = opened(&[2]);
    let id = unlinked(&mut state);
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.activate(), vec![]);
    state.back();
    state.direction(Direction::Right, &[]);
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.activate().len(), 1);
    assert_eq!(state.criterion_resolve_request(), None);
    assert_eq!(state.criterion_resolved(&id, page.into()), vec![]);
    // Its page is still kept.
    assert_eq!(state.criterion.rows[0].films[0].link.as_deref(), Some(page));

    // The screen closed and opened again while it was looked up.
    let mut state = opened(&[2]);
    let id = unlinked(&mut state);
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.activate(), vec![]);
    state.back();
    state.back();
    state.open_criterion();
    assert_eq!(state.criterion_resolved(&id, page.into()), vec![]);
}

#[test]
fn a_film_page_gives_its_details() {
    let details = parse_details(FILM_PAGE);
    assert_eq!(details.directors, vec!["Brian De Palma"]);
    assert_eq!(
        details.cast,
        vec!["Nicolas Cage", "Gary Sinise", "Carla Gugino"]
    );
    assert_eq!(details.genres, vec!["Mystery", "Thriller"]);
    assert_eq!(details.countries, vec!["United States"]);
    assert_eq!(details.year, "1998");
    assert_eq!(details.length, "1 hr 38 min");
    // The long synopsis, not the structured data's one line.
    assert!(
        details
            .synopsis
            .starts_with("Opening with a bravura, thirteen-minute Steadicam")
    );
    assert!(details.synopsis.ends_with("contributes the score."));
    assert_eq!(parse_details("<html></html>"), Details::default());
    assert_eq!(iso_minutes("PT1H38M20S"), Some(98));
    assert_eq!(iso_minutes("PT45M"), Some(45));
    assert_eq!(iso_minutes("P1D"), None);
    assert_eq!(running_time(120), "2 hr");
}

#[test]
fn tmdb_gives_details_for_films_it_listed() {
    let get = |path: &str, query: &[(&'static str, String)]| {
        assert_eq!(path, "/3/movie/406");
        assert_eq!(query, &[("append_to_response", "credits".to_owned())]);
        Ok(serde_json::json!({
            "overview": "Three friends drift through a day in the banlieue.",
            "release_date": "1995-05-31",
            "runtime": 98,
            "genres": [{"name": "Drama"}, {"name": "Crime"}],
            "production_countries": [{"name": "France"}],
            "credits": {
                "cast": [{"name": "Vincent Cassel"}, {"name": "Hubert Koundé"}],
                "crew": [{"name": "Someone", "job": "Editor"}, {"name": "Mathieu Kassovitz", "job": "Director"}]
            }
        }))
    };
    let details = tmdb_details(&get, 406).unwrap();
    assert_eq!(details.directors, vec!["Mathieu Kassovitz"]);
    assert_eq!(details.cast, vec!["Vincent Cassel", "Hubert Koundé"]);
    assert_eq!(details.genres, vec!["Drama", "Crime"]);
    assert_eq!(details.year, "1995");
    assert_eq!(details.length, "1 hr 38 min");
    let empty = |_: &str, _: &[(&'static str, String)]| Ok(serde_json::json!({}));
    assert!(tmdb_details(&empty, 1).is_err());
}

#[test]
fn details_are_kept_on_disk_and_reach_the_open_page() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let source = Fixed(None, Default::default());
    let cache = cache("details");
    let channel = film("JEnAxeoh", "Snake Eyes");
    let first = details(&cache, &source, &channel, now).unwrap();
    assert_eq!(details(&cache, &source, &channel, now), Ok(first.clone()));
    assert_eq!(*source.1.lock().unwrap(), 1, "the second came from disk");
    let mut unlinked = channel.clone();
    unlinked.id = "tmdb1".into();
    unlinked.link = None;
    assert!(details(&cache, &source, &unlinked, now).is_err());
    assert!(details(&cache, &source, &unlinked, now).is_err());
    assert_eq!(*source.1.lock().unwrap(), 3, "failures are asked again");

    let mut state = opened(&[2]);
    state.activate();
    let id = state.criterion_details_request().unwrap().id;
    // An answer for a film no longer open is kept for later but changes nothing.
    state.accept_criterion_details(("other".into(), Ok(first.clone())));
    assert_eq!(state.criterion.detail.as_ref().unwrap().details, None);
    state.accept_criterion_details((id.clone(), Ok(first.clone())));
    assert_eq!(
        state.criterion.detail.as_ref().unwrap().details,
        Some(first)
    );
    // Opening it again needs no new request.
    state.back();
    state.activate();
    assert_eq!(state.criterion_details_request(), None);
    assert!(state.criterion.detail.as_ref().unwrap().details.is_some());
}

#[test]
fn the_film_page_loads_its_backdrop_and_drops_it_on_back() {
    let mut state = opened(&[3]);
    state.criterion_image_requests();
    state.activate();
    let (wanted, requests) = state.criterion_image_requests().unwrap();
    let hero = hero_key("film0x00");
    assert!(wanted.contains(&hero));
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].show_id, hero);
    assert_eq!(requests[0].size, HERO_SIZE);
    assert!(
        requests[0]
            .url
            .starts_with("https://img.jwplayer.com/v1/media/film0x00/images/hero_wide"),
        "{}",
        requests[0].url
    );
    assert!(state.criterion_image_requests().is_none(), "asked once");
    state.accept_criterion_image(&hero, Some(frame()));
    assert!(state.criterion.detail.as_ref().unwrap().hero.is_some());
    state.back();
    assert!(state.criterion.detail.is_none());
    // A late backdrop for a page no longer open is ignored.
    state.accept_criterion_image(&hero, Some(frame()));
    assert!(state.criterion.detail.is_none());
}

#[test]
fn rows_glide_to_where_focus_scrolled_them() {
    let mut state = opened(&[8, 8, 8, 8]);
    assert!(!state.criterion.settling());
    for _ in 0..5 {
        state.direction(Direction::Right, &[]);
    }
    state.direction(Direction::Down, &[]);
    state.direction(Direction::Down, &[]);
    assert!(state.criterion.settling());
    assert!(state.animating());
    let start = crate::clock::now();
    assert!(
        state
            .criterion
            .animate(false, start + Duration::from_millis(16))
    );
    let row = state.criterion.scroll_row;
    assert!(row > 0. && row < 1., "{row}");
    state
        .criterion
        .animate(false, start + Duration::from_millis(32));
    assert!(state.criterion.scroll_row > row, "still moving");
    for frame in 3..60 {
        state
            .criterion
            .animate(false, start + Duration::from_millis(16 * frame));
    }
    assert!(!state.criterion.settling());
    assert_eq!(state.criterion.scroll_row, 1.);
    assert_eq!(state.criterion.scroll_card(0), 2.);
    // Reduced motion jumps straight there.
    state.direction(Direction::Down, &[]);
    assert!(
        state
            .criterion
            .animate(true, start + Duration::from_secs(5))
    );
    assert_eq!(state.criterion.scroll_row, 2.);
    assert!(!state.criterion.settling());
}

#[test]
fn artwork_cached_at_the_old_video_host_address_is_fetched_from_the_new_one() {
    let mut film = film("oZkRW7X1", "Laura");
    film.image =
        "https://cdn.jwplayer.com/v2/media/oZkRW7X1/images/regalia_16x9.webp?width=480".into();
    assert_eq!(
        film.card_image(),
        "https://img.jwplayer.com/v1/media/oZkRW7X1/images/regalia_16x9.webp?width=480"
    );
    assert!(
        film.hero()
            .starts_with("https://img.jwplayer.com/v1/media/oZkRW7X1/images/hero_wide")
    );
    film.image = "https://image.tmdb.org/t/p/w780/abc.jpg".into();
    assert_eq!(film.hero(), "https://image.tmdb.org/t/p/w1280/abc.jpg");
}

#[test]
fn back_from_a_film_page_cancels_its_play_lookup() {
    let page = "https://www.criterionchannel.com/films/3sWhDjsA/la-haine";
    let mut state = opened(&[2]);
    let film = &mut state.criterion.rows[0].films[0];
    film.link = None;
    film.tmdb = Some(406);
    let id = film.id.clone();
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.activate(), vec![], "Play looks up the page");
    assert!(state.criterion_resolve_request().is_some());
    state.back();
    assert!(state.criterion.detail.is_none());
    // The answer only keeps the film's page.
    assert_eq!(state.criterion_resolved(&id, page.into()), vec![]);
    assert_eq!(state.criterion.rows[0].films[0].link.as_deref(), Some(page));
}

#[test]
fn a_film_page_asks_for_its_details_once_while_they_load() {
    let mut state = opened(&[2]);
    state.activate();
    let film = state.criterion_details_request().unwrap();
    state.back();
    state.activate();
    assert_eq!(state.criterion_details_request(), None, "still loading");
    state.accept_criterion_details((film.id.clone(), Err("offline".into())));
    assert!(state.criterion.detail.as_ref().unwrap().failed);
    // After a failure, the next visit asks again.
    state.back();
    state.activate();
    let again = state.criterion_details_request().unwrap();
    state.accept_criterion_details((again.id, Err("offline".into())));
    // A request Back cancels before it was sent does not block the next visit.
    state.back();
    state.activate();
    state.back();
    state.activate();
    assert!(state.criterion_details_request().is_some());
}

#[test]
fn odd_durations_are_rejected_without_panicking() {
    assert_eq!(iso_minutes("PT90分"), None);
    assert_eq!(iso_minutes("PT4294967295H"), None);
    assert_eq!(iso_minutes("PT99999999999M"), None);
    assert_eq!(iso_minutes("PT"), None);
    assert_eq!(iso_minutes("PT1H"), Some(60));
}

// ---- Search ---------------------------------------------------------------------------------

fn listed(id: u64, title: &str, original: &str, popularity: f64) -> Listed {
    Listed {
        film: Film {
            id: format!("tmdb{id}"),
            title: title.into(),
            year: String::new(),
            length: String::new(),
            link: None,
            tmdb: Some(id),
            image: format!("https://image.tmdb.org/t/p/w780/b{id}.jpg"),
            kind: Kind::Film,
        },
        original: original.into(),
        popularity,
    }
}

fn catalog() -> Vec<Listed> {
    vec![
        listed(1, "Se7en", "Se7en", 90.),
        listed(2, "Seven Samurai", "七人の侍", 60.),
        listed(3, "The Seventh Seal", "Det sjunde inseglet", 40.),
        listed(4, "Amélie", "Le Fabuleux Destin d'Amélie Poulain", 50.),
        listed(5, "Seven Chances", "Seven Chances", 5.),
        listed(6, "Ran", "乱", 30.),
        listed(
            7,
            "The Umbrellas of Cherbourg",
            "Les Parapluies de Cherbourg",
            20.,
        ),
        listed(8, "Eleven Men Out", "", 1.),
    ]
}

fn titles(films: &[Film]) -> Vec<&str> {
    films.iter().map(|film| film.title.as_str()).collect()
}

#[test]
fn search_ranks_title_matches_before_popularity() {
    let catalog = index(catalog());
    // Titles starting with the text first, most popular first; then a word starting with it.
    assert_eq!(
        titles(&search("seven", &catalog)),
        ["Seven Samurai", "Seven Chances", "The Seventh Seal"],
    );
    assert_eq!(
        titles(&search("sev", &catalog)),
        ["Seven Samurai", "Seven Chances", "The Seventh Seal"]
    );
    // Accents and punctuation do not matter; original titles count.
    assert_eq!(titles(&search("amelie", &catalog)), ["Amélie"]);
    assert_eq!(
        titles(&search("parapluies", &catalog)),
        ["The Umbrellas of Cherbourg"]
    );
    assert_eq!(titles(&search("sjunde", &catalog)), ["The Seventh Seal"]);
    // One letter is already a search: titles starting with it first.
    assert_eq!(search("r", &catalog)[0].title, "Ran");
    assert!(search("zzz", &catalog).is_empty());
    assert!(search("  ", &catalog).is_empty());
}

#[test]
fn search_is_capped() {
    let many: Vec<Listed> = (0..200)
        .map(|n| listed(n, &format!("Film {n}"), "", n as f64))
        .collect();
    let many = index(many);
    let found = search("film", &many);
    assert_eq!(found.len(), RESULT_LIMIT);
    assert_eq!(found[0].title, "Film 199", "the most popular first");
}

#[test]
fn without_a_catalog_search_covers_the_rows_once_each() {
    let rows = rows(&[3, 3]);
    let mut shared = rows.clone();
    shared[1].films.push(rows[0].films[1].clone());
    assert_eq!(
        titles(&search("film 0", &index_rows(&shared))),
        ["Film 0 0", "Film 0 1", "Film 0 2"]
    );
}

#[test]
fn tmdb_catalog_reads_every_page_and_keeps_films_without_a_still() {
    let providers = serde_json::json!({"results": [
        {"provider_id": 258, "provider_name": "Criterion Channel"},
    ]});
    let pages = std::sync::Mutex::new(Vec::new());
    let get = tmdb(providers.clone(), |query| {
        let page: u64 = query
            .iter()
            .find(|(name, _)| *name == "page")
            .unwrap()
            .1
            .parse()
            .unwrap();
        pages.lock().unwrap().push(page);
        assert!(query.contains(&("with_watch_providers", "258".into())));
        Ok(match page {
            1 => serde_json::json!({"total_pages": 3, "results": [
                {"id": 1, "title": "Seven Samurai", "original_title": "七人の侍",
                 "popularity": 60.5, "release_date": "1954-04-26", "backdrop_path": "/a.jpg"},
                {"id": 2, "title": "Short", "backdrop_path": null},
            ]}),
            // Popularity moved a film onto the next page too: listed once.
            2 => serde_json::json!({"total_pages": 3, "results": [
                {"id": 1, "title": "Seven Samurai", "backdrop_path": "/a.jpg"},
                {"id": 3, "title": "", "backdrop_path": "/c.jpg"},
            ]}),
            _ => serde_json::json!({"total_pages": 3, "results": [
                {"id": 4, "title": "Ran", "backdrop_path": "/../x.jpg"},
            ]}),
        })
    });
    let Catalog { films, complete } = tmdb_catalog(&get).unwrap();
    assert!(complete);
    assert_eq!(*pages.lock().unwrap(), [1, 2, 3]);
    assert_eq!(
        films
            .iter()
            .map(|l| (l.film.id.as_str(), l.film.image.as_str()))
            .collect::<Vec<_>>(),
        [
            ("tmdb1", "https://image.tmdb.org/t/p/w780/a.jpg"),
            ("tmdb2", ""),
            ("tmdb4", ""),
        ]
    );
    assert_eq!(films[0].original, "七人の侍");
    assert_eq!(films[0].popularity, 60.5);
    assert_eq!(films[0].film.year, "1954");

    // A page failing part way keeps the pages before it; the first failing is an error.
    let partial = tmdb(providers.clone(), |query| {
        if query.contains(&("page", "1".into())) {
            Ok(serde_json::json!({"total_pages": 9, "results": [movie(1, "One")]}))
        } else {
            Err("TMDB: offline".into())
        }
    });
    let catalog = tmdb_catalog(&partial).unwrap();
    assert_eq!((catalog.films.len(), catalog.complete), (1, false));
    let failing = tmdb(providers, |_| Err("TMDB: offline".into()));
    assert_eq!(tmdb_catalog(&failing), Err("TMDB: offline".into()));
}

/// Every reply `load_catalog` gives, in order, each with whether the copy is still fresh.
fn loaded(
    cache: &DiskCache,
    fetch: &dyn Fn() -> Result<Catalog, String>,
    now: SystemTime,
) -> Vec<(Vec<Listed>, bool)> {
    aged(cache, fetch, now)
        .into_iter()
        .map(|(films, fresh_for)| (films, fresh_for.is_some()))
        .collect()
}

/// Every reply `load_catalog` gives, with how long each copy stays fresh.
fn aged(
    cache: &DiskCache,
    fetch: &dyn Fn() -> Result<Catalog, String>,
    now: SystemTime,
) -> Vec<(Vec<Listed>, Option<Duration>)> {
    let mut replies = Vec::new();
    load_catalog(cache, fetch, now, &mut |films, fresh_for| {
        replies.push((films, fresh_for))
    });
    replies
}

#[test]
fn an_old_catalog_is_searched_before_tmdb_is_read_again() {
    let cache = cache("stale-first");
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let full = || {
        Ok(Catalog {
            films: catalog(),
            complete: true,
        })
    };
    loaded(&cache, &full, now);
    let later = now + Duration::from_secs(2 * 24 * 3600);
    let replies = std::cell::RefCell::new(0);
    // While TMDB is read, the old copy has already been handed over.
    let fetch = || {
        assert_eq!(*replies.borrow(), 1, "the old copy came first");
        full()
    };
    load_catalog(&cache, &fetch, later, &mut |_, _| {
        *replies.borrow_mut() += 1
    });
    assert_eq!(*replies.borrow(), 2);
}

#[test]
fn the_catalog_is_read_once_a_day_and_none_means_the_rows() {
    let cache = cache("catalog");
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let offline = || Err("No TMDB token".to_owned());
    let found = || {
        Ok(Catalog {
            films: catalog(),
            complete: true,
        })
    };
    assert_eq!(loaded(&cache, &offline, now), [(Vec::new(), false)]);
    assert_eq!(loaded(&cache, &found, now), [(catalog(), true)]);
    // Within a day: from disk.
    let soon = now + Duration::from_secs(3600);
    assert_eq!(loaded(&cache, &offline, soon), [(catalog(), true)]);
    // Later: the old copy at once, then a new one; a failure keeps the old one.
    let later = now + Duration::from_secs(2 * 24 * 3600);
    assert_eq!(loaded(&cache, &offline, later), [(catalog(), false)]);
    assert_eq!(
        loaded(&cache, &found, later),
        [(catalog(), false), (catalog(), true)]
    );
}

#[test]
fn a_partial_catalog_is_not_kept_and_does_not_replace_a_longer_one() {
    let cache = cache("partial");
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let partial = || {
        Ok(Catalog {
            films: catalog()[..2].to_vec(),
            complete: false,
        })
    };
    // Nothing better: searched this visit, not stored, so the next visit tries again.
    assert_eq!(
        loaded(&cache, &partial, now),
        [(catalog()[..2].to_vec(), false)]
    );
    assert_eq!(loaded(&cache, &partial, now).len(), 1, "not from disk");
    // A full copy, a day later: the shorter list is not offered and does not replace it.
    let full = || {
        Ok(Catalog {
            films: catalog(),
            complete: true,
        })
    };
    loaded(&cache, &full, now);
    let later = now + Duration::from_secs(2 * 24 * 3600);
    assert_eq!(loaded(&cache, &partial, later), [(catalog(), false)]);
    assert_eq!(loaded(&cache, &partial, later), [(catalog(), false)]);
}

/// The catalog as the worker sends it: a fresh copy has its whole life left.
fn indexing(films: Vec<Listed>, fresh: bool) -> Indexing {
    Indexing {
        films: index(films),
        fresh_for: fresh.then_some(CATALOG_FRESH),
    }
}

#[test]
fn a_catalog_reread_from_disk_keeps_its_own_age() {
    let cache = cache("catalog-age");
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let full = || {
        Ok(Catalog {
            films: catalog(),
            complete: true,
        })
    };
    assert_eq!(aged(&cache, &full, now)[0].1, Some(CATALOG_FRESH));
    // Read again most of a day later: what is left of the day, not another whole one, so
    // carrying a credits run on does not put off the next read from TMDB.
    let later = now + Duration::from_secs(23 * 3600);
    assert_eq!(
        aged(&cache, &full, later)[0].1,
        Some(Duration::from_secs(3600))
    );
    // The screen counts from that, so the visit after it asks for a new catalog.
    let mut state = opened(&[3]);
    assert!(state.criterion_catalog_requested());
    state.accept_criterion_catalog(Indexing {
        films: index(catalog()),
        fresh_for: Some(Duration::from_secs(0)),
    });
    state.accept_criterion_people(credited_people(Vec::new()));
    state.back();
    state.open_criterion();
    assert!(state.criterion_catalog_requested());
}

#[test]
fn a_fresh_catalog_is_not_asked_for_again_on_the_next_visit() {
    let mut state = opened(&[3]);
    assert!(state.criterion_catalog_requested());
    // A stale or partial copy: the next visit asks again.
    state.accept_criterion_catalog(indexing(catalog(), false));
    state.accept_criterion_people(credited_people(Vec::new()));
    state.back();
    state.open_criterion();
    assert!(state.criterion_catalog_requested());
    state.accept_criterion_catalog(indexing(catalog(), true));
    state.back();
    state.open_criterion();
    assert!(!state.criterion_catalog_requested());
    // Credits cut short: the next visit carries the run on, though the catalog is fresh.
    state.accept_criterion_people(Credited {
        people: Vec::new(),
        complete: false,
    });
    state.back();
    state.open_criterion();
    assert!(state.criterion_catalog_requested());
    state.accept_criterion_people(credited_people(Vec::new()));
    state.back();
    state.open_criterion();
    assert!(!state.criterion_catalog_requested());
}

#[test]
fn lgs_keyboard_starts_a_new_search_over_a_kept_one() {
    let mut state = searching(&[3]);
    state.text("seven");
    state.submit_text_input();
    state.back();
    assert_eq!(state.focus, Target::CriterionSearch);
    // LG's keyboard opens empty: the first letter starts a new search.
    state.criterion.typing = Some(Target::App(APP.into()));
    state.open_system_keyboard(crate::state::TextField::Criterion);
    state.text("r");
    assert_eq!(state.criterion.query, "r");
    // Backspace first clears the kept search, as does the text model's deletion.
    for clear in [
        (|state: &mut State| state.delete()) as fn(&mut State),
        |state| state.delete_surrounding_text(-1, 1),
    ] {
        state.finish_text_input();
        state.set_editing_text("seven");
        state.finish_text_input();
        state.criterion.typing = Some(Target::App(APP.into()));
        state.open_system_keyboard(crate::state::TextField::Criterion);
        clear(&mut state);
        assert!(state.criterion.query.is_empty());
        assert!(!state.criterion.searching());
    }
}

#[test]
fn a_word_begun_mid_title_ranks_above_text_inside_a_word() {
    let films = index(vec![
        listed(1, "Dumbrella", "", 90.),
        listed(2, "The Umbrellas of Cherbourg", "", 10.),
    ]);
    assert_eq!(
        titles(&search("umbr", &films)),
        ["The Umbrellas of Cherbourg", "Dumbrella"]
    );
}

/// The screen with the catalog loaded and the keyboard open over it from the search field.
fn searching(sizes: &[usize]) -> State {
    let mut state = opened(sizes);
    assert!(state.criterion_catalog_requested());
    assert!(!state.criterion_catalog_requested(), "asked once");
    state.accept_criterion_catalog(indexing(catalog(), true));
    state.direction(Direction::Up, &[]);
    assert_eq!(state.focus, Target::CriterionSearch);
    state.activate();
    assert_eq!(state.criterion.typing, Some(Target::App(APP.into())));
    assert!(!state.criterion_open() && state.criterion_visible());
    state
}

#[test]
fn typing_replaces_the_rows_with_results_and_back_restores_them() {
    let mut state = opened(&[8, 3]);
    state.accept_criterion_catalog(indexing(catalog(), true));
    // Somewhere in the rows, to come back to.
    for _ in 0..5 {
        state.direction(Direction::Right, &[]);
    }
    for _ in 0..6 {
        state.direction(Direction::Up, &[]);
    }
    assert_eq!(state.focus, Target::CriterionSearch);
    state.activate();
    state.text("sev");
    assert!(state.criterion.searching());
    assert_eq!(state.criterion.rows.len(), 1);
    assert_eq!(state.criterion.rows[0].title, "Films matching “sev”");
    assert_eq!(
        titles(&state.criterion.rows[0].films),
        ["Seven Samurai", "Seven Chances", "The Seventh Seal"]
    );
    // Enter: the first result.
    state.submit_text_input();
    assert!(state.criterion_open());
    assert_eq!(state.focus, Target::Film(0, 0));
    // OK opens its page; Back returns to it, then to the field, then to the rows as they were.
    state.direction(Direction::Right, &[]);
    state.activate();
    assert_eq!(
        state.criterion.detail.as_ref().unwrap().film.title,
        "Seven Chances"
    );
    state.back();
    assert_eq!(state.focus, Target::Film(0, 1));
    state.back();
    assert_eq!(state.focus, Target::CriterionSearch);
    assert_eq!(state.criterion.query, "sev", "the field keeps the search");
    state.back();
    assert!(!state.criterion.searching());
    assert!(state.criterion.query.is_empty());
    assert_eq!(state.criterion.rows, rows(&[8, 3]));
    assert_eq!(state.focus, Target::Film(0, 5));
    assert_eq!(state.criterion.first_card(0), 2);
    state.back();
    assert!(!state.criterion_open());
}

#[test]
fn results_follow_each_keystroke_and_nothing_found_says_so() {
    let mut state = searching(&[3]);
    // "seven" also finds what starts with it: *The Seventh Seal*.
    state.text("seven");
    assert_eq!(state.criterion.rows[0].films.len(), 3);
    state.text(" s");
    assert_eq!(titles(&state.criterion.rows[0].films), ["Seven Samurai"]);
    state.text("x");
    assert!(state.criterion.rows.is_empty());
    assert!(state.criterion.searching());
    // A letter that leaves the results as they are still redraws: the field and the
    // nothing-found message show what was typed.
    state.dirty = false;
    state.text("x");
    assert_eq!(state.criterion.query, "seven sxx");
    assert!(state.criterion.rows.is_empty());
    assert!(state.dirty, "the screen is drawn again");
    state.delete();
    state.delete();
    assert_eq!(state.criterion.rows[0].films.len(), 1);
    // Clearing the text brings the rows back while still typing.
    state.set_editing_text("");
    assert!(!state.criterion.searching());
    assert_eq!(state.criterion.rows, rows(&[3]));
    // Back closes the keyboard onto the field.
    state.text("ran");
    state.back();
    assert!(state.criterion_open());
    assert_eq!(state.focus, Target::CriterionSearch);
    assert_eq!(titles(&state.criterion.rows[0].films)[0], "Ran");
    // Down from the field: the results.
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::Film(0, 0));
}

#[test]
fn many_title_results_share_one_row() {
    let mut state = opened(&[3]);
    let many: Vec<Listed> = (0..10)
        .map(|n| listed(n, &format!("Seven {n}"), "", 10. - n as f64))
        .collect();
    state.accept_criterion_catalog(indexing(many, true));
    state.direction(Direction::Up, &[]);
    state.activate();
    state.text("seven");
    let sizes: Vec<_> = state.criterion.rows.iter().map(|r| r.films.len()).collect();
    assert_eq!(sizes, [10]);
    state.submit_text_input();
    for _ in 0..6 {
        state.direction(Direction::Right, &[]);
    }
    assert_eq!(state.focus, Target::Film(0, 6));
    assert_eq!(state.criterion.first_card(0), 3, "the row scrolls");
}

// ---- People ---------------------------------------------------------------------------------

fn person(id: u64, name: &str) -> (u64, String) {
    (id, name.into())
}

/// Who made the films in [`catalog`].
fn credits() -> HashMap<u64, Credits> {
    let kurosawa = person(100, "Akira Kurosawa");
    let mifune = person(101, "Toshirō Mifune");
    HashMap::from([
        (
            2,
            Credits {
                directors: vec![kurosawa.clone()],
                cast: vec![mifune.clone(), person(102, "Takashi Shimura")],
            },
        ),
        (
            3,
            Credits {
                directors: vec![person(103, "Ingmar Bergman")],
                cast: vec![person(104, "Max von Sydow")],
            },
        ),
        (
            5,
            Credits {
                // Directs and stars: found as either.
                directors: vec![person(105, "Buster Keaton")],
                cast: vec![person(105, "Buster Keaton")],
            },
        ),
        (
            6,
            Credits {
                directors: vec![kurosawa],
                cast: vec![person(106, "Tatsuya Nakadai")],
            },
        ),
        (
            7,
            Credits {
                directors: vec![person(107, "Jacques Demy")],
                cast: vec![person(108, "Catherine Deneuve")],
            },
        ),
    ])
}

/// People as the worker sends them, every film's credits known.
fn credited_people(people: Vec<Person>) -> Credited {
    Credited {
        people,
        complete: true,
    }
}

fn ids() -> Vec<u64> {
    catalog().iter().filter_map(|film| film.film.tmdb).collect()
}

fn found(query: &str, people: &[Person]) -> Vec<(Role, String, Vec<u64>)> {
    search_people(query, people)
        .into_iter()
        .map(|person| (person.role, person.name.clone(), person.films.clone()))
        .collect()
}

#[test]
fn tmdb_gives_a_films_directors_and_top_billed_cast() {
    let cast: Vec<Value> = (0..10)
        .map(|n| serde_json::json!({"id": 200 + n, "name": format!("Actor {n}")}))
        .collect();
    let get = |path: &str, _: &[(&'static str, String)]| {
        assert_eq!(path, "/3/movie/346/credits");
        Ok(serde_json::json!({
            "cast": cast,
            "crew": [
                {"id": 1, "name": "Asakazu Nakai", "job": "Director of Photography"},
                {"id": 100, "name": "Akira  Kurosawa", "job": "Director"},
                {"id": 100, "name": "Akira Kurosawa", "job": "Director"},
                {"name": "Nobody", "job": "Director"},
            ],
        }))
    };
    let credits = tmdb_credits(&get, 346).unwrap();
    assert_eq!(credits.directors, [person(100, "Akira Kurosawa")]);
    assert_eq!(credits.cast.len(), CAST_LIMIT);
    assert_eq!(credits.cast[0], person(200, "Actor 0"));
}

#[test]
fn people_are_found_by_name_with_their_films_most_popular_first() {
    let people = people(&ids(), &credits());
    // A surname, a name begun, and accents left out all find them.
    let kurosawa = (Role::Director, "Akira Kurosawa".to_owned(), vec![2, 6]);
    for query in ["kurosawa", "kuro", "akira k"] {
        assert_eq!(found(query, &people), std::slice::from_ref(&kurosawa));
    }
    assert_eq!(
        found("toshiro", &people),
        [(Role::Actor, "Toshirō Mifune".to_owned(), vec![2])]
    );
    // Someone who directs and acts has a row for each.
    assert_eq!(
        found("keaton", &people),
        [
            (Role::Director, "Buster Keaton".to_owned(), vec![5]),
            (Role::Actor, "Buster Keaton".to_owned(), vec![5]),
        ]
    );
    // A name the text starts before a word it begins; then whoever has the most films.
    let names: Vec<_> = found("de", &people).into_iter().map(|p| p.1).collect();
    assert_eq!(names, ["Jacques Demy", "Catherine Deneuve"]);
    let names: Vec<_> = found("ta", &people).into_iter().map(|p| p.1).collect();
    assert_eq!(names, ["Takashi Shimura", "Tatsuya Nakadai"]);
    // A lowercased Turkish "İ" leaves a combining dot, which must not split the name.
    let turkish = HashMap::from([(
        2,
        Credits {
            directors: vec![person(109, "İlker Çatak")],
            cast: Vec::new(),
        },
    )]);
    let turkish = super::people(&ids(), &turkish);
    for query in ["ilker", "ilker c", "catak"] {
        assert_eq!(
            found(query, &turkish).first().map(|p| p.1.as_str()),
            Some("İlker Çatak"),
            "{query}"
        );
    }
    // Text inside a name, or one letter, finds nobody.
    assert!(found("osawa", &people).is_empty());
    assert!(found("k", &people).is_empty());
    assert!(found("", &people).is_empty());
}

#[test]
fn people_rows_are_capped() {
    let credits: HashMap<u64, Credits> = (0..20)
        .map(|n| {
            let cast = vec![person(n, &format!("John {n}"))];
            (
                n,
                Credits {
                    directors: Vec::new(),
                    cast,
                },
            )
        })
        .collect();
    let films: Vec<u64> = (0..20).collect();
    assert_eq!(
        search_people("john", &people(&films, &credits)).len(),
        PEOPLE_LIMIT
    );
}

/// Every reply `load_people` gives, as how many people each holds and whether every film's
/// credits are known, and the films it asked TMDB about.
fn credited(
    cache: &DiskCache,
    films: &[u64],
    complete: bool,
    fetch: &(dyn Fn(u64) -> Result<Credits, String> + Sync),
) -> (Vec<(usize, bool)>, Vec<u64>) {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let asked = std::sync::Mutex::new(Vec::new());
    let mut replies = Vec::new();
    load_people(
        cache,
        films,
        complete,
        &|| {
            Ok(Box::new(|film| {
                asked.lock().unwrap().push(film);
                fetch(film)
            }))
        },
        now,
        &mut |people, complete| replies.push((people.len(), complete)),
    );
    let mut asked = asked.into_inner().unwrap();
    asked.sort();
    (replies, asked)
}

#[test]
fn credits_are_read_once_a_film_and_kept() {
    let cache = cache("people");
    let all = credits();
    let fetch = |film: u64| Ok(all.get(&film).cloned().unwrap_or_default());
    // The first visit asks about every film, those nobody is known for included.
    let (replies, asked) = credited(&cache, &ids(), true, &fetch);
    assert_eq!(replies, [(people(&ids(), &all).len(), true)]);
    assert_eq!(asked, ids());
    // After that they come from disk.
    let (replies, asked) = credited(&cache, &ids(), true, &fetch);
    assert_eq!((replies.len(), asked), (1, vec![]));
    // A film new to the Channel is the only one asked about: what is on disk comes first.
    let mut more = ids();
    more.push(9);
    let (replies, asked) = credited(&cache, &more, true, &fetch);
    assert_eq!((replies.len(), asked), (2, vec![9]));
    // Films that left the Channel are dropped once the whole catalog is known...
    let (_, asked) = credited(&cache, &[2, 3], false, &fetch);
    assert!(asked.is_empty());
    let (_, asked) = credited(&cache, &ids(), false, &fetch);
    assert!(asked.is_empty(), "a partial catalog drops nothing");
    credited(&cache, &[2, 3], true, &fetch);
    // ...and asked about again if they return.
    let (_, asked) = credited(&cache, &[2, 3, 6], true, &fetch);
    assert_eq!(asked, [6]);
}

#[test]
fn credits_that_fail_are_tried_again_and_tmdb_away_ends_the_run() {
    let cache = cache("people-failures");
    let all = credits();
    // One film fails: the rest are kept, and it alone is asked about next time.
    let flaky = |film: u64| match film {
        3 => Err("HTTP 500".to_owned()),
        film => Ok(all.get(&film).cloned().unwrap_or_default()),
    };
    // The run is not complete while a film is missing, so the next visit carries it on.
    let (replies, _) = credited(&cache, &ids(), true, &flaky);
    assert_eq!(replies.len(), 1);
    assert!(!replies[0].1);
    let (_, asked) = credited(&cache, &ids(), true, &flaky);
    assert_eq!(asked, [3]);
    // TMDB away: not every film is asked about, and nobody is offered.
    let cache = self::cache("people-away");
    let films: Vec<u64> = (0..500).collect();
    let (replies, asked) = credited(&cache, &films, true, &|_| Err("offline".to_owned()));
    assert_eq!(replies, [(0, false)], "nobody, and the run is unfinished");
    assert!(asked.len() < CREDIT_FAILURES + CREDIT_WORKERS + 1);
    // No TMDB token: no credits to wait for, so visits do not ask again.
    let (replies, asked) = credited_without(&cache, &films);
    assert_eq!(replies, [(0, true)]);
    assert!(asked.is_empty());
    // No films (no catalog): nothing is asked.
    let (replies, asked) = credited(&cache, &[], false, &|_| Err("offline".to_owned()));
    assert!(replies.is_empty() && asked.is_empty());
}

/// `load_people` when credits cannot be read at all (no TMDB token).
fn credited_without(cache: &DiskCache, films: &[u64]) -> (Vec<(usize, bool)>, Vec<u64>) {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let mut replies = Vec::new();
    load_people(
        cache,
        films,
        false,
        &|| Err("No TMDB token".to_owned()),
        now,
        &mut |people, complete| replies.push((people.len(), complete)),
    );
    (replies, Vec::new())
}

#[test]
fn a_director_or_actor_typed_gives_rows_of_their_films() {
    let mut state = searching(&[3]);
    // The field names what it searches, so the first people known redraw it.
    state.dirty = false;
    state.accept_criterion_people(credited_people(people(&ids(), &credits())));
    assert!(state.dirty, "the search field follows the people known");
    state.text("kurosawa");
    let headings: Vec<_> = state.criterion.rows.iter().map(|r| &r.title).collect();
    assert_eq!(headings, ["Directed by Akira Kurosawa"]);
    assert_eq!(
        titles(&state.criterion.rows[0].films),
        ["Seven Samurai", "Ran"]
    );
    // Enter focuses the first of them; OK opens its page.
    state.submit_text_input();
    assert_eq!(state.focus, Target::Film(0, 0));
    state.direction(Direction::Right, &[]);
    state.activate();
    assert_eq!(state.criterion.detail.as_ref().unwrap().film.title, "Ran");
    state.back();
    state.back();
    assert_eq!(state.focus, Target::CriterionSearch);
    // Title matches come first, then directors and actors.
    state.activate();
    state.set_editing_text("se");
    let headings: Vec<_> = state.criterion.rows.iter().map(|r| &r.title).collect();
    assert_eq!(headings, ["Films matching “se”"]);
    state.set_editing_text("ran");
    assert_eq!(state.criterion.rows.len(), 1);
    state.set_editing_text("max");
    let headings: Vec<_> = state.criterion.rows.iter().map(|r| &r.title).collect();
    assert_eq!(headings, ["With Max von Sydow"]);
    assert_eq!(titles(&state.criterion.rows[0].films), ["The Seventh Seal"]);
    state.set_editing_text("keaton");
    let headings: Vec<_> = state.criterion.rows.iter().map(|r| &r.title).collect();
    assert_eq!(
        headings,
        ["Directed by Buster Keaton", "With Buster Keaton"]
    );
}

#[test]
fn titles_and_people_share_the_results() {
    let mut state = searching(&[3]);
    let mut films = catalog();
    films.push(listed(9, "Kurosawa's Way", "", 2.));
    state.accept_criterion_catalog(indexing(films, true));
    state.accept_criterion_people(credited_people(people(&ids(), &credits())));
    state.text("kurosawa");
    let headings: Vec<_> = state.criterion.rows.iter().map(|r| &r.title).collect();
    assert_eq!(
        headings,
        ["Films matching “kurosawa”", "Directed by Akira Kurosawa"]
    );
    state.submit_text_input();
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::Film(1, 0));
}

#[test]
fn credits_arriving_during_a_search_keep_the_focused_film() {
    let mut state = searching(&[3]);
    state.text("seven");
    state.submit_text_input();
    state.direction(Direction::Right, &[]);
    assert_eq!(state.focus, Target::Film(0, 1));
    // Credits that change nothing on screen leave it be.
    state.accept_criterion_people(credited_people(people(&ids(), &credits())));
    assert_eq!(state.focus, Target::Film(0, 1));
    // Credits that move a focused film: it stays focused, wherever it moved to.
    state.back();
    state.activate();
    let mut films = catalog();
    films.push(listed(9, "Kurosawa's Way", "", 2.));
    state.accept_criterion_catalog(indexing(films, true));
    state.set_editing_text("kurosawa");
    assert_eq!(
        titles(&state.criterion.rows[1].films),
        ["Seven Samurai", "Ran"]
    );
    state.submit_text_input();
    state.direction(Direction::Down, &[]);
    state.direction(Direction::Right, &[]);
    assert_eq!(state.focus, Target::Film(1, 1));
    assert_eq!(state.criterion.film(1, 1).unwrap().title, "Ran");
    // *Seven Samurai*'s credits are no longer known: *Ran* moves up the row, with it.
    let mut fewer = credits();
    fewer.remove(&2);
    state.accept_criterion_people(credited_people(people(&ids(), &fewer)));
    assert_eq!(titles(&state.criterion.rows[1].films), ["Ran"]);
    assert_eq!(state.focus, Target::Film(1, 0));
    // An open film page follows it too, so Back returns to the film itself.
    state.activate();
    assert_eq!(state.criterion.detail.as_ref().unwrap().film.title, "Ran");
    state.accept_criterion_people(credited_people(people(&ids(), &credits())));
    assert_eq!(titles(&state.criterion.rows[1].films).len(), 2);
    state.back();
    assert_eq!(state.focus, Target::Film(1, 1));
    assert_eq!(state.criterion.film(1, 1).unwrap().title, "Ran");
    // The focused film goes from the results altogether: the first result takes the focus,
    // not whatever film now sits at its index.
    state.accept_criterion_people(credited_people(super::people(&[], &credits())));
    let headings: Vec<_> = state.criterion.rows.iter().map(|r| &r.title).collect();
    assert_eq!(headings, ["Films matching “kurosawa”"]);
    assert_eq!(state.focus, Target::Film(0, 0));
    assert_eq!(state.criterion.film(0, 0).unwrap().title, "Kurosawa's Way");
    // The films a person made are no longer listed: no empty row.
    state.back();
    state.activate();
    state.accept_criterion_catalog(indexing(catalog()[..1].to_vec(), true));
    state.text("kurosawa");
    assert!(state.criterion.rows.is_empty());
}

#[test]
fn a_catalog_or_rows_arriving_during_a_search_update_it_without_losing_it() {
    let mut state = opened(&[3]);
    state.direction(Direction::Up, &[]);
    state.activate();
    // No catalog yet: the rows on screen are searched.
    state.text("film 0 2");
    assert_eq!(titles(&state.criterion.rows[0].films), ["Film 0 2"]);
    state.accept_criterion_catalog(indexing(catalog(), true));
    assert!(
        state.criterion.rows.is_empty(),
        "the catalog has no such film"
    );
    // An empty catalog (TMDB away) does not replace the one had.
    state.accept_criterion_catalog(indexing(Vec::new(), false));
    state.set_editing_text("ran");
    assert_eq!(titles(&state.criterion.rows[0].films), ["Ran"]);
    // New rows wait behind the results.
    state.accept_criterion(Reply {
        rows: Ok(rows(&[5])),
        stale: false,
    });
    assert_eq!(titles(&state.criterion.rows[0].films), ["Ran"]);
    state.back();
    state.back();
    assert_eq!(state.criterion.rows, rows(&[5]));
    assert_eq!(state.focus, Target::Film(0, 0));
}

#[test]
fn the_home_key_while_typing_closes_the_keyboard_and_the_screen() {
    let mut state = searching(&[3]);
    state.text("ran");
    state.return_home();
    assert!(!state.criterion_visible());
    assert!(state.overlay.is_none());
    assert!(!state.criterion.searching());
    assert!(state.criterion.query.is_empty());
    // The next visit starts on the rows.
    state.open_criterion();
    assert_eq!(state.criterion.rows, rows(&[3]));
}

#[test]
fn a_result_without_a_still_shows_its_title_and_fetches_nothing() {
    let mut state = opened(&[1]);
    let mut bare = listed(9, "Seven Shorts", "", 1.);
    bare.film.image.clear();
    state.accept_criterion_catalog(indexing(vec![bare], true));
    state.direction(Direction::Up, &[]);
    state.activate();
    state.text("seven");
    let (_, requests) = state.criterion_image_requests().unwrap_or_default();
    assert!(requests.iter().all(|request| !request.url.is_empty()));
    state.submit_text_input();
    state.activate();
    assert!(state.criterion.detail.is_some());
    let requests = state
        .criterion_image_requests()
        .map(|(_, requests)| requests)
        .unwrap_or_default();
    assert!(requests.is_empty(), "no backdrop to fetch");
}

/// A page as the Channel writes them: a rail of posters with a "See more", tiles, a category's
/// description and its grid of films.
const CATEGORY: &str = r#"<h1 class="x_title">Noir &amp; Shadows</h1>
    <section><p class="x_description x_more">Dark <b>streets</b> at night.</p></section>
    <section><h2>Fresh</h2><a href="/categories/abcd1234/fresh">See more</a>
    <div style="--cards-per-view-desktop:5;--card-aspect-ratio:150"><ul class="x_rail">
      <li><a href="/films/film0001/one"></a><h3 id="playlist-card-title-film0001">One</h3></li>
      <li><a href="/series/seri0001/a-series"></a><h3 id="playlist-card-title-seri0001">Series</h3></li>
      <li><a href="/films/film0002/two"></a><h3 id="playlist-card-title-film0002">Two</h3></li>
    </ul></div></section>
    <section><div style="--card-aspect-ratio:100"><ul class="x_rail">
      <li><a href="/discover/shorts"><img alt="Short Films" data-src="https://cc.criterion.com/uploads/storyBlocks/7/thumbnails/Shorts_square_1024x0.webp"/></a></li>
      <li><a href="/new"><img alt="Newly Added" data-src="https://evil.example/x_1024x0.webp"/></a></li>
      <li><a href="https://www.criterionchannel.com/subscribe"><img alt="Subscribe"/></a></li>
    </ul></div></section>
    <ul class="x_grid">
      <li><a href="/films/film0003/three"></a><h3 id="playlist-card-title-film0003">Three</h3></li>
      <li><a href="/films/film0004/four"></a><h3 id="playlist-card-title-film0004">Four</h3></li>
      <li><a href="/films/film0005/five"></a><h3 id="playlist-card-title-film0005">Five</h3></li>
      <li><a href="/films/film0006/six"></a><h3 id="playlist-card-title-film0006">Six</h3></li>
      <li><a href="/films/film0007/seven"></a><h3 id="playlist-card-title-film0007">Seven</h3></li>
    </ul>"#;

#[test]
fn a_page_gives_rows_in_the_channels_shapes() {
    let listing = parse_page(CATEGORY);
    assert_eq!(listing.title, "Noir & Shadows");
    assert_eq!(listing.text, "Dark streets at night.");
    let rows: Vec<_> = listing
        .rows
        .iter()
        .map(|row| {
            let ids: Vec<_> = row.films.iter().map(|film| film.id.as_str()).collect();
            (row.title.as_str(), row.shape, ids)
        })
        .collect();
    assert_eq!(
        rows,
        [
            // Posters, the series among them, then the page the heading links to.
            (
                "Fresh",
                Shape::Poster,
                vec!["film0001", "seri0001", "film0002", "more-abcd1234"]
            ),
            // Tiles with no heading of their own; the link off the Channel is no card.
            ("Browse", Shape::Square, vec!["discover-shorts", "new"]),
            // A grid of films wraps four to a row.
            (
                "",
                Shape::Wide,
                vec!["film0003", "film0004", "film0005", "film0006"]
            ),
            ("", Shape::Wide, vec!["film0007"]),
        ]
    );
    let poster = &listing.rows[0].films[0];
    assert!(poster.image.contains("/film0001/images/default_2x3.webp"));
    let tiles = &listing.rows[1].films;
    assert_eq!(
        (tiles[0].title.as_str(), tiles[0].image.as_str()),
        (
            "Short Films",
            "https://cc.criterion.com/uploads/storyBlocks/7/thumbnails/Shorts_square_640x0.webp"
        )
    );
    // Artwork from anywhere but the Channel's own hosts is not fetched.
    assert!(tiles[1].image.starts_with("https://img.jwplayer.com/"));
    for (link, expected) in [
        ("https://www.criterionchannel.com/new", true),
        ("https://www.criterionchannel.com/discover/shorts", true),
        (
            "https://www.criterionchannel.com/collections/abcd1234/noir",
            true,
        ),
        (
            "https://www.criterionchannel.com/films/abcd1234/noir",
            false,
        ),
        ("https://www.criterionchannel.com/subscribe", false),
        ("https://www.criterionchannel.com.evil.example/new", false),
        ("/new", false),
    ] {
        assert_eq!(opens(link), expected, "{link}");
    }
}

fn page_card(id: &str, title: &str) -> Film {
    Film {
        link: Some(format!(
            "https://www.criterionchannel.com/collections/{id}/a-collection"
        )),
        kind: Kind::Page,
        year: "5 Films".into(),
        ..film(id, title)
    }
}

/// The screen on rows whose first card of the second row is a collection.
fn with_a_collection() -> State {
    let mut state = opened(&[4, 4]);
    state.accept_criterion(Reply {
        rows: Ok(collection_rows()),
        stale: false,
    });
    state
}

fn collection_rows() -> Vec<Row> {
    let mut rows = rows(&[4, 4]);
    rows[1].films[0] = page_card("coll0001", "Directed by Someone");
    rows
}

fn listing(sizes: &[usize]) -> Listing {
    let mut rows = rows(sizes);
    for row in &mut rows {
        for film in &mut row.films {
            film.id = format!("page{}", film.id);
        }
    }
    Listing {
        title: "Directed by Someone Else".into(),
        text: "About them.".into(),
        rows,
    }
}

#[test]
fn a_collection_opens_as_a_page_and_back_returns_to_its_card() {
    let mut state = with_a_collection();
    state.criterion_direction(Direction::Down);
    assert_eq!(state.focus, Target::Film(1, 0));
    assert!(state.criterion_activate().is_empty());
    let link = "https://www.criterionchannel.com/collections/coll0001/a-collection";
    // The page loads in place of the rows; no film page opens.
    assert!(state.criterion.detail.is_none());
    assert!(state.criterion.rows.is_empty());
    assert_eq!(state.criterion_page_request().as_deref(), Some(link));
    assert_eq!(state.criterion_page_request(), None, "asked for once");
    let page = state.criterion.page.clone().unwrap();
    assert_eq!(
        (page.title.as_str(), page.loading),
        ("Directed by Someone", true)
    );

    // Another page's rows, answered late, are not shown.
    state.accept_criterion_page((
        "https://www.criterionchannel.com/new".into(),
        Ok(listing(&[3])),
    ));
    assert!(state.criterion.rows.is_empty());

    state.accept_criterion_page((link.into(), Ok(listing(&[4, 2]))));
    let page = state.criterion.page.clone().unwrap();
    assert_eq!(
        (page.title.as_str(), page.text.as_str(), page.loading),
        ("Directed by Someone Else", "About them.", false)
    );
    assert_eq!(state.criterion.rows.len(), 2);
    assert_eq!(state.focus, Target::Film(0, 0));
    // A page that says something about itself starts its rows lower.
    assert!(state.criterion.top() > TOP);
    // A page has no search field above its rows.
    state.criterion_direction(Direction::Up);
    assert_eq!(state.focus, Target::Film(0, 0));
    state.open_criterion_search();
    assert!(state.criterion.typing.is_none());

    // The Channel's home rows, read again meanwhile, stay under the page.
    state.accept_criterion(Reply {
        rows: Ok(collection_rows()),
        stale: false,
    });
    assert_eq!(state.criterion.rows[0].films[0].id, "pagefilm0x00");

    // A film on the page opens and closes as anywhere; Back then leaves the page.
    state.criterion_activate();
    assert!(state.criterion.detail.is_some());
    state.criterion_back();
    assert!(state.criterion.page.is_some());
    state.criterion_back();
    assert!(state.criterion.page.is_none());
    assert!(state.criterion_open());
    assert_eq!(state.focus, Target::Film(1, 0));
    assert_eq!(state.criterion.rows.len(), 2);
    assert_eq!(state.criterion.top(), TOP);
}

#[test]
fn a_page_that_fails_offers_try_again_and_closing_the_screen_leaves_it() {
    let mut state = with_a_collection();
    state.criterion_direction(Direction::Down);
    state.criterion_activate();
    let link = state.criterion_page_request().unwrap();
    state.accept_criterion_page((link.clone(), Err("offline".into())));
    let page = state.criterion.page.clone().unwrap();
    assert!(page.failed && !page.loading);
    assert_eq!(state.focus, Target::CriterionRetry);
    state.criterion_activate();
    assert_eq!(state.criterion_page_request(), Some(link.clone()));
    assert!(state.criterion.page.as_ref().unwrap().loading);

    // The Home key closes the screen; the next visit is on the Channel's own rows.
    state.close_criterion();
    assert!(state.criterion.page.is_none());
    assert_eq!(state.criterion.rows.len(), 2);
    state.accept_criterion_page((link, Ok(listing(&[4]))));
    assert_eq!(
        state.criterion.rows.len(),
        2,
        "a late answer changes nothing"
    );
}

#[test]
fn rows_of_other_shapes_scroll_by_their_height_and_keep_focus_in_place() {
    let mut state = opened(&[1, 8, 8, 8]);
    let mut rows = rows(&[1, 8, 8, 8]);
    rows[0].shape = Shape::Hero;
    rows[0].title.clear();
    rows[2].shape = Shape::Poster;
    state.accept_criterion(Reply {
        rows: Ok(rows),
        stale: false,
    });
    assert_eq!(state.focus, Target::Film(0, 0));
    // The hero and the row under it share the screen.
    state.criterion_direction(Direction::Down);
    assert_eq!(state.criterion.first_row, 0);
    for _ in 0..3 {
        state.criterion_direction(Direction::Right);
    }
    assert_eq!(state.focus, Target::Film(1, 3));
    // Posters are taller and narrower: the rows scroll until the whole row shows, and focus
    // lands on the poster under the card it left.
    state.criterion_direction(Direction::Down);
    assert_eq!(state.focus, Target::Film(2, 4));
    assert_eq!(state.criterion.first_row, 2);
    state.criterion.settle();
    assert_eq!(
        state.criterion.scroll_top(),
        state.criterion.rows[0].height() + state.criterion.rows[1].height()
    );
    // Five posters show at once; the sixth scrolls the row.
    state.criterion_direction(Direction::Right);
    assert_eq!(state.criterion.first_card(2), 1);

    // A film's poster and its still are different artwork.
    let (_, requests) = state.criterion_image_requests().unwrap();
    let poster = requests
        .iter()
        .find(|request| request.show_id == image_key("film2x05/Poster"))
        .unwrap();
    assert_eq!(poster.size, (320, 480));
    state.accept_criterion_image(&image_key("film2x05/Poster"), Some(frame()));
    let browser = &state.criterion;
    assert!(
        browser
            .art(Shape::Poster, &browser.rows[2].films[5])
            .is_some()
    );
    assert!(
        browser
            .art(Shape::Wide, &browser.rows[2].films[5])
            .is_none()
    );
}

#[test]
fn rows_missing_a_page_are_shown_but_read_again_next_visit() {
    let cache = cache("partial");
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let partial = || {
        Ok(Refresh {
            rows: rows(&[2]),
            complete: false,
        })
    };
    let replies = load(&cache, &partial, now);
    assert!(matches!(&replies[..], [Reply { rows: Ok(rows), stale: false }] if rows.len() == 1));
    // A minute later they are an old copy: shown at once, then the Channel is read again.
    let whole = || Ok(rows(&[2, 2]).into());
    let replies = load(&cache, &whole, now + Duration::from_secs(60));
    assert!(matches!(
        &replies[..],
        [Reply { rows: Ok(old), stale: true }, Reply { rows: Ok(new), stale: false }]
            if old.len() == 1 && new.len() == 2
    ));
    // The whole rows are kept as fresh.
    let offline = || Err("offline".to_owned());
    let replies = load(&cache, &offline, now + Duration::from_secs(120));
    assert!(matches!(&replies[..], [Reply { rows: Ok(rows), stale: false }] if rows.len() == 2));
}

#[test]
fn a_series_page_gives_its_episodes() {
    let details = parse_series(SERIES_PAGE, SERIES_LINK);
    assert_eq!(details.directors, vec!["Various"]);
    assert_eq!(details.year, "1967");
    // Under a series' name the Channel writes how many episodes it holds, not a running time.
    assert_eq!(details.length, "17 Episodes");
    assert!(details.synopsis.starts_with("Long before TWIN PEAKS"));
    let episodes: Vec<_> = details
        .episodes
        .iter()
        .map(|episode| (episode.id.as_str(), episode.title.as_str()))
        .collect();
    assert_eq!(
        episodes,
        [
            ("VeqHdsCt", "S1 E1 · Arrival"),
            ("GohO5oMt", "S1 E2 · The Chimes of Big Ben"),
            ("L0S5eVu5", "S1 E3 · A.B. and C."),
        ]
    );
    let first = &details.episodes[0];
    assert_eq!(first.kind, Kind::Episode);
    assert_eq!(first.length, "51 min");
    // Episodes have no page of their own: they play on their series'.
    assert_eq!(
        first.link.as_deref(),
        Some(
            "https://www.criterionchannel.com/series/u6s4Vv2S/the-prisoner?play=1&mediaId=VeqHdsCt"
        )
    );
    assert_eq!(
        first.image,
        "https://img.jwplayer.com/v1/media/VeqHdsCt/images/default_16x9.webp?width=480"
    );
    // A film's page has no episode list, and is no less complete for it.
    assert!(parse_series(FILM_PAGE, SERIES_LINK).episodes.is_empty());
}

#[test]
fn a_series_lists_its_episodes_and_plays_them() {
    let mut state = opened(&[2]);
    state.accept_criterion(Reply {
        rows: Ok(rows_with_a_series(&[2])),
        stale: false,
    });
    state.direction(Direction::Right, &[]);
    state.direction(Direction::Right, &[]);
    assert_eq!(state.focus, Target::Film(0, 2));
    // OK opens the series' detail page, like a film's, and asks for its page.
    assert_eq!(state.activate(), vec![]);
    assert_eq!(state.focus, Target::CriterionPlay);
    let asked = state.criterion_details_request().unwrap();
    assert_eq!((asked.id.as_str(), asked.kind), ("u6s4Vv2S", Kind::Series));
    state.accept_criterion_details((asked.id, Ok(parse_series(SERIES_PAGE, SERIES_LINK))));
    assert_eq!(state.criterion.detail.as_ref().unwrap().episodes().len(), 3);

    // Down from Play reaches the episodes, Left and Right move along them.
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::CriterionEpisode(0));
    state.direction(Direction::Right, &[]);
    state.direction(Direction::Right, &[]);
    state.direction(Direction::Right, &[]);
    assert_eq!(state.focus, Target::CriterionEpisode(2), "the last of them");
    state.direction(Direction::Left, &[]);
    assert_eq!(state.focus, Target::CriterionEpisode(1));
    assert_eq!(
        state.activate(),
        vec![Effect::LaunchTitle {
            app: PLAYER.into(),
            service: SERVICE.into(),
            link: format!("{SERIES_LINK}?play=1&mediaId=GohO5oMt"),
        }]
    );
    // Up returns to Play, which starts the first episode.
    state.direction(Direction::Up, &[]);
    assert_eq!(state.focus, Target::CriterionPlay);
    assert_eq!(
        state.activate(),
        vec![Effect::LaunchTitle {
            app: PLAYER.into(),
            service: SERVICE.into(),
            link: format!("{SERIES_LINK}?play=1&mediaId=VeqHdsCt"),
        }]
    );
    // Back leaves the detail page for the card it was opened from.
    state.back();
    assert_eq!(state.focus, Target::Film(0, 2));
}

#[test]
fn a_series_whose_page_is_not_read_yet_opens_at_the_channels_own() {
    let mut state = opened(&[2]);
    state.accept_criterion(Reply {
        rows: Ok(rows_with_a_series(&[2])),
        stale: false,
    });
    state.direction(Direction::Right, &[]);
    state.direction(Direction::Right, &[]);
    state.activate();
    let asked = state.criterion_details_request().unwrap();
    state.accept_criterion_details((asked.id, Err("offline".into())));
    // Nothing to list and nothing to start: the Channel's own page, which plays it.
    assert_eq!(state.criterion.detail.as_ref().unwrap().episodes(), []);
    state.direction(Direction::Down, &[]);
    assert_eq!(state.focus, Target::CriterionPlay, "no episodes to reach");
    assert_eq!(
        state.activate(),
        vec![Effect::LaunchTitle {
            app: PLAYER.into(),
            service: SERVICE.into(),
            link: format!("{SERIES_LINK}?play=1"),
        }]
    );
}

#[test]
fn a_series_detail_page_loads_its_episode_stills() {
    let mut state = opened(&[2]);
    state.accept_criterion(Reply {
        rows: Ok(rows_with_a_series(&[2])),
        stale: false,
    });
    state.criterion_image_requests();
    state.direction(Direction::Right, &[]);
    state.direction(Direction::Right, &[]);
    state.activate();
    let asked = state.criterion_details_request().unwrap();
    state.accept_criterion_details((asked.id, Ok(parse_series(SERIES_PAGE, SERIES_LINK))));
    let (wanted, requests) = state.criterion_image_requests().unwrap();
    for id in ["VeqHdsCt", "GohO5oMt", "L0S5eVu5"] {
        assert!(
            wanted.contains(&image_key(&art_key(Shape::Wide, id))),
            "{id}"
        );
        assert!(
            requests.iter().any(|request| request.url.contains(id)),
            "{id}"
        );
    }
}

#[test]
fn search_finds_the_channels_series_though_the_catalog_lists_none() {
    let mut state = opened(&[2]);
    state.accept_criterion(Reply {
        rows: Ok(rows_with_a_series(&[2])),
        stale: false,
    });
    // TMDB's catalog is films only, however popular they are.
    state.accept_criterion_catalog(indexing(
        vec![Listed {
            film: film("tmdb1", "The Prisoner of Zenda"),
            original: String::new(),
            popularity: 99.,
        }],
        true,
    ));
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    let found: Vec<_> = state.criterion.rows[0]
        .films
        .iter()
        .map(|film| (film.title.as_str(), film.kind))
        .collect();
    assert_eq!(
        found,
        [
            ("The Prisoner", Kind::Series),
            ("The Prisoner of Zenda", Kind::Film),
        ],
        "the series is named exactly, so it comes first"
    );
}

#[test]
fn search_keeps_to_the_channels_series_while_a_page_is_open_and_after_it() {
    // Home has The Prisoner among its films, and a collection card to open.
    let mut home = rows_with_a_series(&[2, 2]);
    home[1].films[0] = page_card("coll0001", "Directed by Someone");
    let mut state = opened(&[2, 2]);
    state.accept_criterion(Reply {
        rows: Ok(home.clone()),
        stale: false,
    });
    state.accept_criterion_catalog(indexing(Vec::new(), true));

    // The collection's own rows carry a different series.
    state.criterion_direction(Direction::Down);
    assert!(state.criterion_activate().is_empty());
    let link = state.criterion_page_request().unwrap();
    let mut page = listing(&[2]);
    page.rows[0].films.push(Film {
        id: "pageSer1".into(),
        title: "The Prisoner of the Page".into(),
        ..prisoner()
    });
    state.accept_criterion_page((link, Ok(page)));

    let series = |state: &State| -> Vec<String> {
        state
            .criterion
            .rows
            .first()
            .map(|row| row.films.iter().map(|film| film.title.clone()).collect())
            .unwrap_or_default()
    };
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    assert_eq!(
        series(&state),
        ["The Prisoner"],
        "a page's series are not the Channel's"
    );

    // New rows for the Channel arrive under the open page: search follows them.
    state.criterion.query.clear();
    state.end_criterion_search();
    let mut later = home.clone();
    later[0].films[2] = Film {
        id: "laterSer".into(),
        title: "The Prisoner of Later".into(),
        ..prisoner()
    };
    state.accept_criterion(Reply {
        rows: Ok(later),
        stale: false,
    });
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    assert_eq!(series(&state), ["The Prisoner of Later"]);

    // And Back to them leaves search where it was.
    state.criterion.query.clear();
    state.end_criterion_search();
    assert!(state.criterion_back().is_empty());
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    assert_eq!(series(&state), ["The Prisoner of Later"]);
}

#[test]
fn the_channels_own_search_gives_its_films_and_series_but_not_its_extras() {
    let films = parse_found(SEARCH_REPLY).unwrap();
    assert_eq!(
        films
            .iter()
            .map(|film| (film.title.as_str(), film.year.as_str(), film.kind))
            .collect::<Vec<_>>(),
        [
            ("The Prisoner", "1967", Kind::Series),
            ("The Shop Around the Corner", "1940", Kind::Film),
            ("The Falcon and the Snowman", "1985", Kind::Film),
        ],
        "the supplement's /supplements/ link is not something to watch"
    );
    let prisoner = &films[0];
    assert_eq!(prisoner.id, "u6s4Vv2S");
    assert_eq!(
        prisoner.link.as_deref(),
        Some("https://www.criterionchannel.com/series/u6s4Vv2S/the-prisoner")
    );
    assert!(
        prisoner
            .image
            .starts_with("https://img.jwplayer.com/v1/media/u6s4Vv2S/"),
        "artwork by ID, as the rows' cards are: {}",
        prisoner.image
    );
    assert_eq!(
        found_url("the prisoner"),
        format!("{ORIGIN}/api/search?q=the%20prisoner")
    );
}

#[test]
fn search_finds_a_series_on_none_of_the_channels_rows() {
    let mut state = opened(&[2]);
    state.accept_criterion(Reply {
        rows: Ok(rows(&[2])),
        stale: false,
    });
    state.accept_criterion_catalog(indexing(Vec::new(), true));
    // The rows and TMDB between them have never heard of it.
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    assert!(
        state.criterion.rows.is_empty(),
        "nothing of ours matches, so the screen waits on the Channel"
    );
    // Typing pauses and the Channel answers.
    crate::clock::advance_by(FOUND_DEBOUNCE);
    let asked = state.criterion_find_request().expect("asks the Channel");
    assert_eq!(asked, "the prisoner");
    assert_eq!(
        state.criterion_find_request(),
        None,
        "asked once for the one query"
    );
    state.accept_criterion_found((asked, Ok(parse_found(SEARCH_REPLY).unwrap())));
    let titles: Vec<_> = state.criterion.rows[0]
        .films
        .iter()
        .map(|film| (film.title.as_str(), film.kind))
        .collect();
    // The Channel matches loosely ("The Shop Around the Corner" answers "the prisoner");
    // its answers are searched again by Luma's own tiers, which keep what the viewer meant.
    assert_eq!(titles, [("The Prisoner", Kind::Series)]);
}

#[test]
fn the_channel_is_asked_only_once_typing_pauses_and_only_for_enough_of_a_word() {
    let mut state = opened(&[2]);
    state.criterion.query = "th".into();
    state.criterion_search_changed();
    assert_eq!(
        state.criterion_find_request(),
        None,
        "two letters match too much to be worth a request"
    );
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    crate::clock::advance_by(FOUND_DEBOUNCE / 2);
    assert_eq!(state.criterion_find_request(), None, "still typing");
    crate::clock::advance_by(FOUND_DEBOUNCE);
    assert_eq!(
        state.criterion_find_request().as_deref(),
        Some("the prisoner")
    );
}

#[test]
fn one_card_for_a_title_the_rows_the_catalog_and_the_channel_all_know() {
    let mut state = opened(&[2]);
    state.accept_criterion(Reply {
        rows: Ok(rows_with_a_series(&[2])),
        stale: false,
    });
    // TMDB's catalog knows one of the films the Channel's answer carries, under its own ID
    // and with no page on the Channel.
    state.accept_criterion_catalog(indexing(
        vec![listed(10, "The Shop Around the Corner", "", 9.)],
        true,
    ));
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    crate::clock::advance_by(FOUND_DEBOUNCE);
    let asked = state.criterion_find_request().expect("asks the Channel");
    state.accept_criterion_found((asked, Ok(parse_found(SEARCH_REPLY).unwrap())));
    let found = |state: &State| -> Vec<Film> { state.criterion.rows[0].films.clone() };
    // The series is on a row and in the Channel's answer, under the same ID.
    assert_eq!(
        found(&state)
            .iter()
            .map(|film| film.title.clone())
            .collect::<Vec<_>>(),
        ["The Prisoner"]
    );
    // The film is in the catalog and in the Channel's answer, under different IDs.
    state.criterion.query = "the shop around the corner".into();
    state.criterion_search_changed();
    let films = found(&state);
    assert_eq!(
        films
            .iter()
            .map(|film| film.title.clone())
            .collect::<Vec<_>>(),
        ["The Shop Around the Corner"]
    );
    assert_eq!(
        films[0].link.as_deref(),
        Some("https://www.criterionchannel.com/films/heZPFVpH/the-shop-around-the-corner"),
        "the copy that already knows its page on the Channel"
    );
}

#[test]
fn a_query_typed_again_is_answered_without_asking_the_channel_twice() {
    let mut state = opened(&[2]);
    state.accept_criterion_catalog(indexing(Vec::new(), true));
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    crate::clock::advance_by(FOUND_DEBOUNCE);
    let asked = state.criterion_find_request().expect("asks the Channel");
    state.accept_criterion_found((asked, Ok(parse_found(SEARCH_REPLY).unwrap())));
    // A letter deleted, then typed again.
    state.criterion.query = "the prisone".into();
    state.criterion_search_changed();
    state.criterion.query = "the prisoner".into();
    state.criterion_search_changed();
    crate::clock::advance_by(FOUND_DEBOUNCE);
    assert_eq!(
        state.criterion_find_request(),
        None,
        "the Channel has already answered this one"
    );
    assert_eq!(
        state.criterion.rows[0]
            .films
            .iter()
            .map(|film| film.title.clone())
            .collect::<Vec<_>>(),
        ["The Prisoner"],
        "and its answer is still searched"
    );
}

#[test]
fn a_series_detail_page_lays_out_its_episodes_on_screen() {
    let mut state = opened(&[2]);
    state.accept_criterion(Reply {
        rows: Ok(rows_with_a_series(&[2])),
        stale: false,
    });
    state.direction(Direction::Right, &[]);
    state.direction(Direction::Right, &[]);
    state.activate();
    let asked = state.criterion_details_request().unwrap();
    state.accept_criterion_details((asked.id, Ok(parse_series(SERIES_PAGE, SERIES_LINK))));
    let controls = |state: &State| -> Vec<(usize, crate::state::Rect)> {
        crate::tests::scene(state)
            .controls
            .into_iter()
            .filter_map(|control| match control.target {
                Target::CriterionEpisode(episode) => Some((episode, control.rect)),
                _ => None,
            })
            .collect()
    };
    let play = crate::tests::scene(&state)
        .controls
        .into_iter()
        .find(|control| control.target == Target::CriterionPlay)
        .expect("Play")
        .rect;
    let episodes = controls(&state);
    assert_eq!(
        episodes
            .iter()
            .map(|(episode, _)| *episode)
            .collect::<Vec<_>>(),
        [0, 1, 2],
        "the three the page lists, in order"
    );
    for (episode, rect) in &episodes {
        assert!(rect.y >= play.y + play.h, "episode {episode} is under Play");
        assert!(
            rect.x >= 0. && rect.x + rect.w <= 1920.,
            "episode {episode} across"
        );
        assert!(
            rect.y + rect.h <= 1080.,
            "episode {episode} down the screen"
        );
    }
    // Side by side, left to right, without overlapping.
    assert!(episodes[0].1.x < episodes[1].1.x);
    assert!(episodes[0].1.x + episodes[0].1.w <= episodes[1].1.x);

    // A long series: the row scrolls to keep the focused episode on screen.
    let mut details = parse_series(SERIES_PAGE, SERIES_LINK);
    let first = details.episodes[0].clone();
    details.episodes = (0..10)
        .map(|index| Film {
            id: format!("episode{index:02}"),
            title: format!("S1 E{} · Episode {index}", index + 1),
            ..first.clone()
        })
        .collect();
    state.accept_criterion_details((prisoner().id, Ok(details)));
    state.direction(Direction::Down, &[]);
    for _ in 0..9 {
        state.direction(Direction::Right, &[]);
    }
    assert_eq!(state.focus, Target::CriterionEpisode(9));
    assert_eq!(
        state.criterion.detail.as_ref().unwrap().first_episode,
        10 - EPISODES_VISIBLE
    );
    state.criterion.settle();
    let episodes = controls(&state);
    assert!(episodes.iter().any(|(episode, _)| *episode == 9));
    for (episode, rect) in &episodes {
        // Those drawn beyond the row's edges are clipped, not laid out wrongly.
        assert!(
            rect.y + rect.h <= 1080.,
            "episode {episode} down the screen"
        );
    }
}
