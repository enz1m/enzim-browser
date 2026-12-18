use super::*;
#[test]
fn mock_service_flows_through_native_preview_before_page_action() {
    let mut app = suite();
    let target = show(&mut app, "segment-skip");
    let report = services::lookup_using(Tool::Segments, &target.url, |url| {
        assert!(!url.contains("abc_123-X9Z"));
        Ok(
            serde_json::to_vec(&json!([{"videoID":"abc_123-X9Z","segments":[
                {"actionType":"skip","category":"sponsor","segment":[2,4],"videoDuration":78},
                {"actionType":"skip","category":"intro","segment":[8,9]}
            ]}]))
            .unwrap(),
        )
    })
    .unwrap();
    let services::Report::Segments(values) = report else {
        panic!()
    };
    app.browser.extension_popup.tool.segments = values;
    from_more(&mut app, &target, "go-ranges");
    let op = page_choice(&app, &target, "preferred").unwrap();
    assert_eq!(
        op["tags"],
        json!({"skip":["sponsor"],"mark":["intro"],"mute":[]})
    );
    let (origin, _, rows) = app.action_rows(&target).unwrap();
    let op = rows
        .into_iter()
        .find_map(|r| match r {
            Row::Button(id, _, Action::Page(op)) if id == "only-sponsor" => Some(op),
            _ => None,
        })
        .unwrap();
    assert_eq!(op["ranges"], json!([[2.0, 4.0]]));
    assert_eq!(op["tags"]["skip"], json!(["sponsor"]));
    assert_eq!(op["durations"]["skip"], json!([78.]));
    assert!(!app.browser.extension_popup.tool.pending);
    let (job, _) = crate::native_jobs::Job::new();
    let BrowserAction::Evaluate { source, .. } =
        operation(&target.owner, &origin, &target.url, Some(op), None, job)
    else {
        panic!()
    };
    assert!(source.contains(r#""ranges":[[2.0,4.0]]"#));
    assert!(!source.contains("sponsor.ajay.app"));
}
fn suite() -> App {
    let mut app = browser_tests::app();
    app.browser_mode = true;
    app.browser.library = Some(InternalPage::Settings);
    for bytes in tools::DEV_FIXTURES {
        let addon = Manifest::parse(bytes).unwrap();
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Loaded(Ok(Arc::new(
            addon,
        )))));
        let token = app.browser.extension_review.as_ref().unwrap().token.clone();
        // These tests make every site choice explicitly.
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Lookups(
            token.clone(),
            false,
        )));
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Install(token)));
    }
    assert_eq!(app.browser.saved.extensions.entries().len(), 10);
    assert!(
        app.browser
            .saved
            .extensions
            .entries()
            .iter()
            .all(|e| e.enabled && e.grants.is_empty())
    );
    for bytes in tools::DEV_FIXTURES {
        let m = Manifest::parse(bytes).unwrap();
        let rev = app.browser.saved.extensions.revision().to_owned();
        let _ = app.browser_command(Command::Extension(ExtensionCommand::Change(
            rev,
            m.id,
            Some(true),
        )));
    }
    app.browser.library = None;
    let url = "https://www.youtube.com/watch?v=abc_123-X9Z";
    app.browser.saved.tabs[0].url = url.into();
    app.webview.borrow_mut().location = Some(url.into());
    app.webview.borrow_mut().tls = Some(crate::webview_native::CERTIFICATE_VERIFIED.into());
    let _ = app.browser_command(Command::Panel(Panel::Extensions));
    app
}
fn choose(app: &mut App, target: &Target, id: &str) {
    let _ = app.browser_command(gesture(target, Gesture::Tool(Input::Choose(id.into()))));
}
fn from_more(app: &mut App, t: &Target, id: &str) {
    choose(app, t, "go-more");
    assert_eq!(app.browser.extension_popup.tool.sheet, Sheet::More);
    assert!(
        app.action_rows(t)
            .unwrap()
            .2
            .iter()
            .any(|r| matches!(r,Row::Button(k,_,_) if k==id)),
        "missing {id}"
    );
    choose(app, t, id);
}
fn show(app: &mut App, id: &str) -> Target {
    let target = app.popup_target(id);
    let _ = app.browser_command(gesture(&target, Gesture::Show));
    target
}
#[test]
fn tools_do_not_match_wrong_or_mixed_sites() {
    let mut app = suite();
    let target = show(&mut app, "segment-skip");
    app.webview.borrow_mut().mixed_content = true;
    assert!(app.action_rows(&target).is_none());
    app.webview.borrow_mut().mixed_content = false;
    app.browser.saved.tabs[0].url = "https://www.youtube.com.example.org/".into();
    app.webview.borrow_mut().location = Some(app.browser.saved.tabs[0].url.clone());
    assert!(app.action_rows(&target).is_none());
    assert!(app.action_rows(&app.popup_target("segment-skip")).is_none());
    let next = app.popup_target("tab-gain");
    assert!(app.action_rows(&next).is_some());
    app.webview.borrow_mut().tls = None;
    assert!(app.action_rows(&next).is_none());
}

#[test]
fn right_click_image_requires_deliberate_search_provider_and_rechecks_url() {
    use enzui_core::context_menu::MenuMove;
    use enzui_webkit::{
        page::{ContextTarget, PageEvent},
        web::PolicyUrl,
    };
    use enzui_widgets::context_menu_host::ContextMenuEvent;
    let mut app = suite();
    let previous = show(&mut app, "page-recipes");
    assert_eq!(app.browser.panel, Panel::Extensions);
    let image = "https://cdn.example.org/picture.jpg";
    app.webview
        .borrow_mut()
        .page_events
        .push(PageEvent::ContextMenu(ContextTarget {
            image: Some(PolicyUrl::new(image)),
            ..Default::default()
        }));
    app.sync_browser_metadata();
    assert_eq!(app.browser.panel, Panel::None);
    assert_ne!(app.browser.extension_popup.epoch, previous.epoch);
    assert!(app.browser.extension_popup.selection.is_none());
    let _ = app.browser_command(Command::Context(ContextMenuEvent::Navigate(MenuMove::Last)));
    let cmd = app
        .browser
        .context
        .highlighted()
        .expect("search image")
        .clone();
    assert!(matches!(
        cmd,
        Command::Extension(ExtensionCommand::ReviewResource { .. })
    ));
    app.browser.context.close();
    let _ = app.browser_command(cmd.clone());
    let target = app.popup_target("image-lookup");
    assert_eq!(
        app.browser.extension_popup.selection.as_ref(),
        Some(&target)
    );
    assert_eq!(
        app.browser.saved.tabs.len(),
        1,
        "review must not contact a provider"
    );
    let rows = app.action_rows(&target).unwrap().2;
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(row, Row::Button(_, _, Action::Provider(_))))
            .count(),
        4
    );
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(row, Row::Button(_, _, Action::Open(_))))
            .count(),
        1
    );
    choose(&mut app, &target, "provider-TinEye");
    assert_eq!(app.browser.saved.tabs.len(), 1);
    assert!(app.action_rows(&target).unwrap().2.iter().any(|row|matches!(row,Row::Button(id,_,Action::Open(u)) if id=="find-image" && u.contains("tineye.com"))));
    let _ = app.browser_command(Command::Dismiss);
    app.webview.borrow_mut().extension_epoch += 1;
    let _ = app.browser_command(cmd.clone());
    assert_eq!(app.browser.panel, Panel::None);
    app.webview.borrow_mut().extension_epoch -= 1;
    app.browser.saved.tabs[0].url = "https://different.example.org/".into();
    let _ = app.browser_command(cmd);
    assert_eq!(app.browser.panel, Panel::None);
}
#[test]
fn time_filtered_cache_purge_and_archive_requests_are_two_step() {
    let mut app = suite();
    let target = show(&mut app, "cache-sweep");
    from_more(&mut app, &target, "go-profile");
    for (id, age) in [
        ("quarter-hour", 900),
        ("hour", 3600),
        ("day", 86400),
        ("week", 604800),
        ("four-weeks", 2419200),
    ] {
        choose(&mut app, &target, id);
        assert!(app.browser.extension_popup.tool.confirm);
        let (job, _) = crate::native_jobs::Job::new();
        assert!(
            matches!(operation(&target.owner,"https://www.youtube.com",&target.url,None,app.browser.extension_popup.tool.age,job),
            BrowserAction::ClearDataJob{data:enzui_webkit::page::WebsiteData::CACHE,since:Some(duration),..} if duration.as_secs()==age)
        );
        app.browser.extension_popup.tool.confirm = false;
    }
    let _ = app.browser_command(gesture(&target, Gesture::Back));
    let target = show(&mut app, "archive-lens");
    from_more(&mut app, &target, "go-date");
    choose(&mut app, &target, "save-public");
    assert_eq!(app.browser.saved.tabs.len(), 1);
    choose(&mut app, &target, "go-back");
    from_more(&mut app, &target, "go-archive");
    choose(&mut app, &target, "confirm");
    assert!(app.action_rows(&target).unwrap().2.iter().any(|r|matches!(r,Row::Button(_,_,Action::Open(url)) if url.starts_with("https://web.archive.org/save/")&&!url.contains('?'))));
}
#[test]
fn media_requires_a_same_origin_current_review_and_never_grants_startup_network() {
    let mut app = suite();
    let t = show(&mut app, "media-saver");
    app.browser.extension_popup.tool.complete(Tool::Media,Ok(Answer::Page(json!({"urls":["https://www.youtube.com/movie.m3u8","https://cdn.example.org/file.mp3"]}))));
    let op = |app: &App| {
        app.action_rows(&t)
            .unwrap()
            .2
            .into_iter()
            .find_map(|r| match r {
                Row::Button(id, _, Action::Page(v)) if id == "transfer" => Some(v),
                _ => None,
            })
    };
    choose(&mut app, &t, "pick-0");
    assert!(op(&app).is_none());
    choose(&mut app, &t, "prepare");
    let operation = op(&app).unwrap();
    let site = "https://www.youtube.com";
    assert!(!tools::script(site, None, std::slice::from_ref(&operation)).contains("await fetch("));
    assert!(tools::script(site, Some(&t.url), &[operation]).contains("await fetch("));
    choose(&mut app, &t, "cancel");
    from_more(&mut app, &t, "choices");
    assert_eq!(app.browser.extension_popup.tool.sheet, Sheet::Home);
    choose(&mut app, &t, "pick-1");
    choose(&mut app, &t, "prepare");
    assert!(op(&app).is_none());
}

fn page_choice(app: &App, t: &Target, key: &str) -> Option<Value> {
    app.action_rows(t)?.2.into_iter().find_map(|r| match r {
        Row::Button(id, _, Action::Page(op)) if id == key => Some(op),
        _ => None,
    })
}
#[test]
fn same_url_reloads_invalidate_tab_gestures_and_pending_replies() {
    let mut app = suite();
    let t = show(&mut app, "night-palette");
    app.browser.extension_popup.tool.pending = true;
    app.webview.borrow_mut().extension_epoch += 1;
    let _ = app.browser_command(gesture(
        &t,
        Gesture::Tool(Input::Result(Ok(Answer::Page(
            json!({"notice":"old reply"}),
        )))),
    ));
    assert!(app.browser.extension_popup.tool.status.is_empty());
    assert!(app.action_rows(&t).is_none());
    let _ = app.browser_command(gesture(&t, Gesture::Disable));
    let _ = show(&mut app, "night-palette");
    let now = app.browser.extension_popup.selection.clone().unwrap();
    assert_ne!(t, now);
    assert!(app.popup_entry(&now).is_some());
    assert!(!app.browser.extension_popup.tool.pending);
}
#[test]
fn extension_automatic_lookups_require_separate_visible_site_choices_and_pause_independently() {
    let mut app = suite();
    let t = show(&mut app, "youtube-tools");
    for id in [
        "apply-rate",
        "go-dislikes",
        "go-seek",
        "go-player",
        "rating",
        "ask-service",
        "auto-service",
    ] {
        choose(&mut app, &t, id);
    }
    assert_eq!(app.browser.extension_popup.tool.sheet, Sheet::Home);
    assert!(!app.browser.saved.extensions.plan().inline_video);
    choose(&mut app, &t, "player-mode");
    let t = show(&mut app, "youtube-tools");
    assert_eq!(
        app.popup_entry(&t).unwrap().grants[0].rule,
        Rule::Inline(Inline::Player)
    );
    choose(&mut app, &t, "ratings-service");
    let t = show(&mut app, "segment-skip");
    choose(&mut app, &t, "segments");
    assert!(!app.browser.extension_popup.tool.pending);
    choose(&mut app, &t, "ask-service");
    let t = show(&mut app, "segment-skip");
    assert_eq!(
        app.popup_entry(&t).unwrap().grants[0].rule,
        Rule::Inline(Inline::Ask)
    );
    choose(&mut app, &t, "auto-service");
    let t = show(&mut app, "segment-skip");
    assert_eq!(app.popup_entry(&t).unwrap().grants.len(), 1);
    assert_eq!(
        app.popup_entry(&t).unwrap().grants[0].rule,
        Rule::Inline(Inline::Auto)
    );
    from_more(&mut app, &t, "service-off");
    assert!(!app.browser.saved.extensions.plan().tools["enzim-toolbar-segment-skip"][0].enabled);
    let t = show(&mut app, "youtube-tools");
    assert_eq!(app.popup_entry(&t).unwrap().grants.len(), 2);
    choose(&mut app, &t, "ratings-service");
    let tools = &app.browser.saved.extensions.plan().tools["enzim-toolbar-youtube-tools"];
    assert!(tools[0].enabled && !tools[1].enabled);
    assert!(app.browser.saved.extensions.plan().startup.is_empty());
}
#[test]
fn extension_cache_single_destructive_button_no_stray_home_controls_and_safe_escape() {
    let mut app = suite();
    let t = show(&mut app, "cache-sweep");
    let keys = |a: &App| {
        a.action_rows(&t)
            .unwrap()
            .2
            .into_iter()
            .filter_map(|r| match r {
                Row::Button(id, _, _) => Some(id),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&app), ["site", "go-more"]);
    choose(&mut app, &t, "site");
    assert_eq!(
        keys(&app),
        ["go-back", "reload-choice", "cancel", "purge-site"]
    );
    choose(&mut app, &t, "reload-choice");
    assert_eq!(
        keys(&app),
        ["go-back", "reload-choice", "cancel", "purge-reload"]
    );
    choose(&mut app, &t, "purge-site");
    assert!(!app.browser.extension_popup.tool.pending);
    let _ = app.browser_command(Command::Escape);
    assert_eq!(keys(&app), ["site", "go-more"]);
    choose(&mut app, &t, "purge-reload");
    assert!(!app.browser.extension_popup.tool.pending);
    from_more(&mut app, &t, "go-profile");
    choose(&mut app, &t, "hour");
    assert!(keys(&app).contains(&"clear".to_owned()));
    let _ = app.browser_command(Command::Escape);
    assert_eq!(app.browser.extension_popup.tool.sheet, Sheet::Profile);
    assert!(
        !app.browser.extension_popup.tool.confirm && app.browser.extension_popup.tool.age.is_none()
    );
    choose(&mut app, &t, "clear");
    assert!(!app.browser.extension_popup.tool.pending);
    let _ = app.browser_command(Command::Escape);
    assert_eq!(keys(&app), ["site", "go-more"]);
    let _ = app.browser_command(Command::Escape);
    assert_eq!(app.browser.panel, Panel::None);
}

#[test]
fn extension_archive_single_lookup_is_sanitized_and_year_bound() {
    let mut app = suite();
    let t = show(&mut app, "archive-lens");
    let year = Adjust::Year.spec().3 - 1;
    let _ = app.browser_command(gesture(
        &t,
        Gesture::Tool(Input::Adjust(Adjust::Year, year)),
    ));
    let open = app
        .action_rows(&t)
        .unwrap()
        .2
        .into_iter()
        .filter_map(|r| match r {
            Row::Button(_, _, Action::Open(url)) => Some(url),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        open,
        [format!(
            "https://web.archive.org/web/{year}0101/https://www.youtube.com/watch"
        )]
    );
    assert_eq!(app.browser.saved.tabs.len(), 1);
}
