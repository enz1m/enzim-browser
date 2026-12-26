use super::*;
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
