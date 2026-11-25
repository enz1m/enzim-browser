use super::*;
use enzui_core::menu_model::{CheckState, CloseCause, MenuEntryModel, MenuModel};
use enzui_widgets::menu_button::{MenuButtonEvent, apply_event};
use iced::widget::{Space, row, text};

pub(super) fn preset_model(current: i32, pdf: bool) -> MenuModel {
    let mut entries = vec![
        MenuEntryModel::command("reset", "Reset to 100%")
            .icon("rotate-ccw")
            .shortcut("Ctrl+0"),
    ];
    entries.push(MenuEntryModel::separator("presets"));
    entries.extend(
        (25..=if pdf { 400 } else { 300 })
            .step_by(25)
            .map(|percent| {
                MenuEntryModel::command(format!("zoom:{percent}"), format!("{percent}%"))
                    .radio(true)
                    .check(if percent == current {
                        CheckState::Checked
                    } else {
                        CheckState::Unchecked
                    })
            }),
    );
    MenuModel::new(entries)
}
fn adjacent(current: i32, increase: bool, maximum: i32) -> i32 {
    if increase {
        ((current / 25 + 1) * 25).clamp(25, maximum)
    } else {
        (((current - 1) / 25) * 25).clamp(25, maximum)
    }
}
impl App {
    fn current_zoom(&self) -> i32 {
        if self.browser.library.is_some() {
            return 100;
        }
        if self.browser.pdf.is_none()
            && InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                .is_some()
        {
            return 100;
        }
        self.browser.pdf.as_ref().map_or(self.browser.zoom, |page| {
            let size = self
                .browser
                .input
                .bounds
                .map_or(iced::Size::new(800., 600.), |(_, bounds)| bounds.size());
            (page.scale(size) * 100.).round() as i32
        })
    }
    /// Pinch to zoom (phone). WPE has no visual pinch zoom (its gesture controller knows tap and
    /// drag only) and page zoom reflows the page, far too slow to follow fingers. So the pinch
    /// is drawn: the page's last frame, scaled on the GPU about the fingers (`pinch_view`); as
    /// they lift the page zooms once and scrolls so the point between them stays put, and the
    /// scaled picture goes as soon as the page has drawn itself that way.
    pub(super) fn page_pinch(&mut self, event: enzui_widgets::pinch::PinchEvent) -> Task<Message> {
        use enzui_widgets::pinch::{PinchEvent, PinchView};
        match event {
            PinchEvent::Start => {
                if self.browser.pdf.is_some() {
                    return Task::none();
                }
                self.browser.pinch_first_frame = None;
                self.browser.pinch = Some((self.browser.zoom, false));
                self.browser.pinch_at = None;
                self.browser.pinch_scroll = None;
                self.browser.pinch_view = None;
                self.webview.borrow_mut().release_frames();
                // where the page is scrolled to as the fingers land
                let (job, reply) = crate::native_jobs::Job::new();
                self.submit_browser_action(BrowserAction::Evaluate {
                    source: "[scrollX, scrollY]".into(),
                    world: enzui_webkit::page::ScriptWorld::Isolated("enzim-browser-chrome".into()),
                    job,
                });
                Task::perform(crate::native_jobs::receive(reply), |reply| {
                    let at = match reply {
                        Ok(crate::native_jobs::Payload::Json(v)) => v
                            .as_array()
                            .and_then(|a| Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))),
                        _ => None,
                    };
                    c(Command::PinchScrolled(at))
                })
            }
            PinchEvent::Change { scale, center } => {
                let Some((start, _)) = self.browser.pinch else {
                    return Task::none();
                };
                let target = pinch_zoom(start, scale);
                // the drawn scale follows the fingers exactly, within the zoom's bounds
                let raw = (start as f32 * scale).clamp(50.0, 300.0);
                let from = self.browser.pinch_view.map_or(center, |view| view.from);
                let s = raw / start as f32;
                let origin = self
                    .browser
                    .input
                    .bounds
                    .map_or(iced::Point::ORIGIN, |(_, bounds)| bounds.position());
                // the page's top-left corner never comes past the view's (the page can't scroll
                // there either, and the drawn pinch would jump back to it at the end)
                let mut to = center;
                if let Some((sx, sy)) = self.browser.pinch_scroll {
                    let z0 = start as f32 / 100.0;
                    let corner = iced::Point::new(origin.x - sx as f32 * z0, origin.y - sy as f32 * z0);
                    to.x -= (to.x + s * (corner.x - from.x) - origin.x).max(0.0);
                    to.y -= (to.y + s * (corner.y - from.y) - origin.y).max(0.0);
                }
                self.browser.pinch_view = Some(PinchView { scale: s, from, to });
                // the page view's logical pixels: where the fingers landed
                self.browser.pinch_at = Some((f64::from(from.x - origin.x), f64::from(from.y - origin.y), target));
                Task::none()
            }
            PinchEvent::End => {
                let start = self.browser.pinch.take().map(|(start, _)| start);
                let view = self.browser.pinch_view;
                match (self.browser.pinch_at.take(), start, view) {
                    (Some((cx0, cy0, target)), Some(start), Some(view)) => {
                        let origin = self
                            .browser
                            .input
                            .bounds
                            .map_or(iced::Point::ORIGIN, |(_, bounds)| bounds.position());
                        let (cx1, cy1) = (f64::from(view.to.x - origin.x), f64::from(view.to.y - origin.y));
                        // the scaled picture stays on screen, unchanged, until the page shows the result
                        self.webview.borrow_mut().hold_frames = true;
                        let zoomed = if target != self.browser.zoom { self.apply_page_zoom(target) } else { Task::none() };
                        // the page point that was under the fingers as they landed, under them now:
                        // view = (page - scroll) × zoom before and after
                        let script = match self.browser.pinch_scroll.take() {
                            Some((sx, sy)) => {
                                let (z0, z1) = (f64::from(start) / 100.0, f64::from(target) / 100.0);
                                let (x, y) = (sx + cx0 / z0 - cx1 / z1, sy + cy0 / z0 - cy1 / z1);
                                format!("scrollTo({:.1}, {:.1})", x.max(0.0), y.max(0.0))
                            }
                            None => "0".into(),
                        };
                        // runs after the zoom on the page's queue: its reply means both are applied
                        let (job, reply) = crate::native_jobs::Job::new();
                        self.submit_browser_action(BrowserAction::Evaluate {
                            source: script,
                            world: enzui_webkit::page::ScriptWorld::Isolated("enzim-browser-chrome".into()),
                            job,
                        });
                        Task::batch([
                            zoomed,
                            Task::perform(crate::native_jobs::receive(reply), |_| c(Command::PinchApplied)),
                            // never held for long, whatever becomes of the script
                            Task::perform(tokio::time::sleep(std::time::Duration::from_secs(1)), |()| {
                                c(Command::PinchSettle(0, 30))
                            }),
                        ])
                    }
                    _ => {
                        self.browser.pinch_view = None;
                        self.browser.pinch_scroll = None;
                        Task::none()
                    }
                }
            }
        }
    }
    /// GPU frames the page has delivered so far
    pub(super) fn page_frames(&self) -> u64 {
        self.webview.borrow().frames_in
    }
    /// After a pinch: drop its scaled picture once the page drew a frame after its zoom and
    /// scroll (or after half a second at most)
    pub(super) fn pinch_settle(&mut self, mark: u64, checks: u32) -> Task<Message> {
        if self.browser.pinch.is_some() || self.browser.pinch_view.is_none() {
            self.webview.borrow_mut().release_frames();
            return Task::none();
        }
        // the first frame after the zoom's reply may have been drawn before it (WebKit's
        // compositor had it in flight): wait for a second one, or a moment (a still page draws one)
        let frames = self.page_frames();
        if frames > mark && self.browser.pinch_first_frame.is_none() {
            self.browser.pinch_first_frame = Some(std::time::Instant::now());
        }
        let first_waited = self
            .browser
            .pinch_first_frame
            .is_some_and(|at| at.elapsed() >= std::time::Duration::from_millis(120));
        if frames > mark + 1 || first_waited || checks >= 40 {
            self.browser.pinch_first_frame = None;
            // the new frame and the end of the scaling in one redraw
            self.webview.borrow_mut().release_frames();
            self.browser.pinch_view = None;
            return Task::none();
        }
        Task::perform(tokio::time::sleep(std::time::Duration::from_millis(16)), move |()| {
            c(Command::PinchSettle(mark, checks + 1))
        })
    }
    pub(super) fn apply_page_zoom(&mut self, percent: i32) -> Task<Message> {
        if !(25..=400).contains(&percent) {
            return Task::none();
        }
        self.browser.input.anchor = None;
        if self.browser.pdf.is_some() {
            let current = self.current_zoom();
            if current == percent {
                return Task::none();
            }
            return self.pdf_command(crate::browser_pdf::PdfCommand::Zoom(if percent == 100 {
                0
            } else {
                percent - current
            }));
        }
        let percent = percent.min(300);
        self.browser.zoom = percent;
        self.webview.borrow_mut().zoom_percent = percent;
        self.remember_site_zoom(percent);
        self.sync_zoom_model();
        if percent == 100 {
            self.browser.zoom_menu_state.close(CloseCause::Activated);
        }
        self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
        self.submit_browser_action(BrowserAction::Zoom(f64::from(percent) / 100.));
        Task::none()
    }
    pub(super) fn zoom_menu_event(&mut self, event: MenuButtonEvent) -> Task<Message> {
        if matches!(event, MenuButtonEvent::Open(_)) {
            self.browser.panel = Panel::None;
            self.browser.menu_state.close(CloseCause::Escape);
        }
        let task = enzui_widgets::menu_button::focus_restore_operation(
            &event,
            Some(&iced::widget::Id::new("address-zoom")),
        )
        .map_or_else(Task::none, iced::advanced::widget::operate);
        if let Some(id) = apply_event(
            &mut self.browser.zoom_menu_model,
            &mut self.browser.zoom_menu_state,
            &event,
        ) {
            let percent = if id.as_str() == "reset" {
                Some(100)
            } else {
                id.as_str()
                    .strip_prefix("zoom:")
                    .and_then(|v| v.parse().ok())
            };
            if let Some(percent) = percent {
                return Task::batch([task, self.browser_command(Command::ZoomTo(percent))]);
            }
        }
        task
    }
    pub(crate) fn sync_zoom_model(&mut self) {
        let key = (self.current_zoom(), self.browser.pdf.is_some());
        if self.browser.zoom_menu_key != key {
            self.browser.zoom_menu_key = key;
            self.browser.zoom_menu_model = preset_model(key.0, key.1);
        }
    }
    pub(super) fn address_zoom_button(&self) -> Element<'_, Message> {
        let percent = self.current_zoom();
        if percent == 100 {
            return Space::new().width(0).into();
        }
        enzui_widgets::menu_button::enz_menu_button(
            format!("{percent}%"),
            &self.browser.zoom_menu_model,
            &self.browser.zoom_menu_state,
            |event| c(Command::ZoomMenu(event)),
        )
        .kind(enzui_widgets::menu_button::MenuButtonKind::Quiet(
            enzui_widgets::button::ButtonSize::Sm,
        ))
        .aria_label("Page zoom")
        .menu_id(iced::widget::Id::new("address-zoom"))
        .popup_width(220.)
        .alignment(enzui_core::placement::Alignment::End)
        .into_element()
    }
    pub(super) fn clear_browser_menu_hover(&mut self) {
        let _ = apply_event(
            &mut self.browser.menu_model,
            &mut self.browser.menu_state,
            &MenuButtonEvent::SubmenuClosed,
        );
        self.browser.menu_model.clear_active();
    }
    pub(super) fn browser_zoom_row(&self) -> Element<'_, Message> {
        let percent = self.current_zoom();
        let enabled = self.browser.library.is_none()
            && (self.browser.pdf.is_some()
                || InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                    .is_none());
        let maximum = if self.browser.pdf.is_some() { 400 } else { 300 };
        let control = |symbol, label, value, available| {
            enzui_widgets::toolbar_icon::enz_toolbar_icon(symbol, c(Command::MenuZoom(value)))
                .aria_label(label)
                .id(iced::widget::Id::from(format!(
                    "browser-menu-zoom-{symbol}"
                )))
                .enabled(enabled && available)
                .into_element()
        };
        iced::widget::mouse_area(
            iced::widget::container(
                row![
                    text("Zoom").size(13).width(Length::Fill),
                    control(
                        "minus",
                        "Zoom out",
                        adjacent(percent, false, maximum),
                        percent > 25
                    ),
                    text(format!("{percent}%"))
                        .size(13)
                        .width(46)
                        .align_x(iced::Alignment::Center),
                    control(
                        "plus",
                        "Zoom in",
                        adjacent(percent, true, maximum),
                        percent < maximum
                    ),
                    control("rotate-ccw", "Reset zoom", 100, percent != 100)
                ]
                .spacing(4)
                .align_y(iced::Alignment::Center),
            )
            .padding([6, 8])
            .id(iced::widget::Id::new("browser-menu-zoom-row")),
        )
        .on_enter(c(Command::MenuZoomHover))
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_tests_zoom_hover_clears_previous_rows_and_submenus_without_closing_menu() {
        use enzui_core::menu_model::OpenCause;
        for (theme_name, theme) in [
            ("dark", enzui_theme::EnzTheme::dark()),
            ("light", enzui_theme::EnzTheme::light()),
        ] {
            for previous in ["containers", "bookmarks"] {
                for target in ["label", "minus", "plus", "padding"] {
                    let mut app = super::super::browser_tests::app();
                    app.theme = enzui_core::theme_file::integration::ThemeIntegration::unmanaged_compiled_theme(theme.clone()).0;
                    app.browser.private = true;
                    app.browser_mode = true;
                    app.browser.saved.tabs[0].url = "https://example.test/".into();
                    let _ = app
                        .browser_command(Command::Menu(MenuButtonEvent::Open(OpenCause::Pointer)));
                    let _ = app.browser_command(Command::Menu(MenuButtonEvent::Highlight(
                        previous.into(),
                    )));
                    assert_eq!(
                        app.browser
                            .menu_model
                            .active()
                            .map(enzui_core::menu_model::EntryId::as_str),
                        Some(previous)
                    );
                    assert_eq!(
                        app.browser.menu_state.open_submenu().is_some(),
                        previous == "containers"
                    );
                    let mut ui = iced_test::Simulator::with_size(
                        Default::default(),
                        iced::Size::new(700., 900.),
                        app.browser_menu_level(&app.browser.menu_model, true),
                    );
                    let row = ui
                        .find(iced::widget::Id::new("browser-menu-zoom-row"))
                        .expect("zoom row")
                        .bounds();
                    let point = match target {
                        "label" => ui.find("Zoom").expect("zoom label").bounds().center(),
                        "padding" => iced::Point::new(row.x + 1., row.center_y()),
                        _ => ui
                            .find(iced::widget::Id::from(format!(
                                "browser-menu-zoom-{target}"
                            )))
                            .expect("zoom control")
                            .bounds()
                            .center(),
                    };
                    if previous == "containers"
                        && target == "plus"
                        && let Some(output) = std::env::var_os("ENZIM_VISUAL_OUTPUT")
                    {
                        let path = std::path::PathBuf::from(output)
                            .join(format!("zoom-hover-{theme_name}-before"));
                        assert!(
                            ui.snapshot(&app.theme.iced_theme())
                                .expect("open submenu render")
                                .matches_image(path)
                                .expect("PNG capture")
                        );
                    }
                    ui.point_at(point);
                    ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                        position: point,
                    })]);
                    let messages = ui.into_messages().collect::<Vec<_>>();
                    assert!(
                        messages.iter().any(|message| matches!(
                            message,
                            Message::Chrome(Command::MenuZoomHover)
                        )),
                        "zoom hover must route from the whole row, including controls and padding"
                    );
                    for message in messages {
                        let _ = app.update(message);
                    }
                    assert!(
                        app.browser.menu_state.is_open(),
                        "zoom hover keeps the root menu open"
                    );
                    assert!(
                        app.browser.menu_model.active().is_none(),
                        "previous menu highlight must clear"
                    );
                    assert!(
                        app.browser.menu_state.open_submenu().is_none(),
                        "previous submenu must close"
                    );
                    let mut ui = iced_test::Simulator::with_size(
                        Default::default(),
                        iced::Size::new(700., 900.),
                        app.browser_menu_level(&app.browser.menu_model, true),
                    );
                    if previous == "containers"
                        && target == "plus"
                        && let Some(output) = std::env::var_os("ENZIM_VISUAL_OUTPUT")
                    {
                        let path = std::path::PathBuf::from(output)
                            .join(format!("zoom-hover-{theme_name}-after"));
                        assert!(
                            ui.snapshot(&app.theme.iced_theme())
                                .expect("cleared menu render")
                                .matches_image(path)
                                .expect("PNG capture")
                        );
                    }
                    ui.click(iced::widget::Id::new("browser-menu-zoom-plus"))
                        .expect("zoom in remains clickable");
                    for message in ui.into_messages().collect::<Vec<_>>() {
                        let _ = app.update(message);
                    }
                    assert_eq!(app.current_zoom(), 125);
                    assert!(app.browser.menu_state.is_open());
                    assert!(app.browser.menu_state.open_submenu().is_none());
                }
            }
        }
    }
    #[test]
    fn browser_tests_zoom_controls_keep_menu_open_and_presets_follow_the_selected_tab() {
        use enzui_core::menu_model::OpenCause;
        let mut app = App::new(enzui_theme::EnzTheme::dark());
        app.browser.saved = Saved::default();
        app.browser.saved.tabs.push(TabInfo {
            key: next_tab_key(),
            favicon: None,
            page_copy: None,
            title: "Example".into(),
            url: "https://example.org/".into(),
            pinned: false,
            group: None,
            container: None,
        });
        app.browser.sleeping = vec![None];
        app.browser_mode = true;
        app.browser.private = true;
        let first = app.browser.saved.tabs[0].key;
        let _ = app.browser_command(Command::Menu(MenuButtonEvent::Open(OpenCause::Pointer)));
        let _ = app.browser_command(Command::MenuZoom(adjacent(110, true, 300)));
        assert!(app.browser.menu_state.is_open());
        assert_eq!(app.browser.zoom, 125);
        assert_eq!(app.webview.borrow().zoom_percent, 125);
        let _ = app.browser_command(Command::ZoomMenu(MenuButtonEvent::Open(OpenCause::Pointer)));
        assert!(app.browser.zoom_menu_state.is_open());
        assert!(!app.browser.menu_state.is_open());
        let _ = app.browser_command(Command::ZoomMenu(MenuButtonEvent::Activated {
            id: "zoom:150".into(),
            check: CheckState::Checked,
        }));
        assert_eq!(app.browser.zoom, 150);
        assert!(!app.browser.zoom_menu_state.is_open());
        let _ = app.browser_command(Command::ZoomTo(150));
        assert_eq!(app.browser.zoom, 150);
        app.new_tab("https://example.net/".into());
        assert_eq!(app.browser.zoom, 100);
        let _ = app.browser_command(Command::ZoomTo(75));
        let index = app
            .browser
            .saved
            .tabs
            .iter()
            .position(|tab| tab.key == first)
            .unwrap();
        app.select_tab(index);
        assert_eq!(app.browser.zoom, 150);
        let _ = app.browser_command(Command::ZoomMenu(MenuButtonEvent::Open(OpenCause::Pointer)));
        let _ = app.browser_command(Command::ZoomMenu(MenuButtonEvent::Activated {
            id: "reset".into(),
            check: CheckState::None,
        }));
        assert_eq!(app.browser.zoom, 100);
        assert_eq!(app.webview.borrow().zoom_percent, 100);
        let _ = app.browser_command(Command::ZoomTo(-50));
        assert_eq!(app.browser.zoom, 100);
        assert_eq!(adjacent(110, false, 300), 100);
        assert_eq!(adjacent(25, false, 300), 25);
        assert_eq!(adjacent(300, true, 300), 300);
    }
}

/// The zoom a pinch asks for: the zoom it started at times the fingers' spread, in 5 % steps,
/// between 50 % and 300 %
pub(crate) fn pinch_zoom(start: i32, scale: f32) -> i32 {
    if !scale.is_finite() || scale <= 0.0 {
        return start;
    }
    let raw = f64::from(start) * f64::from(scale);
    (raw.round() as i32).clamp(50, 300)
}

#[cfg(test)]
mod pinch_tests {
    use super::pinch_zoom;

    #[test]
    fn a_pinch_zooms_within_bounds() {
        assert_eq!(pinch_zoom(100, 1.0), 100);
        assert_eq!(pinch_zoom(100, 1.52), 152);
        assert_eq!(pinch_zoom(100, 0.3), 50);
        assert_eq!(pinch_zoom(150, 4.0), 300);
        assert_eq!(pinch_zoom(100, f32::NAN), 100);
    }
}
