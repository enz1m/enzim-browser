//! Pinch to zoom the page (phone).

use super::*;

impl App {
    /// Pinch to zoom (phone). WPE has no visual pinch zoom (its gesture controller knows tap and
    /// drag only) and page zoom reflows the page, far too slow to follow fingers. So the pinch
    /// is drawn: the page's last frame, scaled on the GPU about the fingers (`pinch_view`); as
    /// they lift the page zooms once and scrolls so the point between them stays put, and the
    /// scaled picture goes as soon as the page has drawn itself that way.
    pub(crate) fn page_pinch(&mut self, event: enzui_widgets::pinch::PinchEvent) -> Task<Message> {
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
                    let corner =
                        iced::Point::new(origin.x - sx as f32 * z0, origin.y - sy as f32 * z0);
                    to.x -= (to.x + s * (corner.x - from.x) - origin.x).max(0.0);
                    to.y -= (to.y + s * (corner.y - from.y) - origin.y).max(0.0);
                }
                self.browser.pinch_view = Some(PinchView { scale: s, from, to });
                // the page view's logical pixels: where the fingers landed
                self.browser.pinch_at = Some((
                    f64::from(from.x - origin.x),
                    f64::from(from.y - origin.y),
                    target,
                ));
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
                        let (cx1, cy1) = (
                            f64::from(view.to.x - origin.x),
                            f64::from(view.to.y - origin.y),
                        );
                        // the scaled picture stays on screen, unchanged, until the page shows the result
                        self.webview.borrow_mut().hold_frames = true;
                        let zoomed = if target != self.browser.zoom {
                            self.apply_page_zoom(target)
                        } else {
                            Task::none()
                        };
                        // the page point that was under the fingers as they landed, under them now:
                        // view = (page - scroll) × zoom before and after
                        let script = match self.browser.pinch_scroll.take() {
                            Some((sx, sy)) => {
                                let (z0, z1) =
                                    (f64::from(start) / 100.0, f64::from(target) / 100.0);
                                let (x, y) = (sx + cx0 / z0 - cx1 / z1, sy + cy0 / z0 - cy1 / z1);
                                format!("scrollTo({:.1}, {:.1})", x.max(0.0), y.max(0.0))
                            }
                            None => "0".into(),
                        };
                        // runs after the zoom on the page's queue: its reply means both are applied
                        let (job, reply) = crate::native_jobs::Job::new();
                        self.submit_browser_action(BrowserAction::Evaluate {
                            source: script,
                            world: enzui_webkit::page::ScriptWorld::Isolated(
                                "enzim-browser-chrome".into(),
                            ),
                            job,
                        });
                        Task::batch([
                            zoomed,
                            Task::perform(crate::native_jobs::receive(reply), |_| {
                                c(Command::PinchApplied)
                            }),
                            // never held for long, whatever becomes of the script
                            Task::perform(
                                tokio::time::sleep(std::time::Duration::from_secs(1)),
                                |()| c(Command::PinchSettle(0, 30)),
                            ),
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
    pub(crate) fn page_frames(&self) -> u64 {
        self.webview.borrow().frames_in
    }
    /// After a pinch: drop its scaled picture once the page drew a frame after its zoom and
    /// scroll (or after half a second at most)
    pub(crate) fn pinch_settle(&mut self, mark: u64, checks: u32) -> Task<Message> {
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
        Task::perform(
            tokio::time::sleep(std::time::Duration::from_millis(16)),
            move |()| c(Command::PinchSettle(mark, checks + 1)),
        )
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
