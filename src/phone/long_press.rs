//! Touch has no right click: a long press on the page opens the menu a right click would
//! (phone).

use super::*;
use enzui_webkit::page::ContextTarget;

impl App {
    pub(crate) fn page_long_press(&mut self, window: iced::Point, x: f32, y: f32) -> Task<Message> {
        // what is under the finger, asked of the page in its own pixels (the view's
        // over the zoom), in the chrome's isolated world
        let zoom = (self.browser.zoom as f32 / 100.0).max(0.01);
        let (job, receiver) = crate::native_jobs::Job::new();
        self.submit_browser_action(crate::webview_native::BrowserAction::Evaluate {
            source: long_press_script(x / zoom, y / zoom),
            world: enzui_webkit::page::ScriptWorld::Isolated("enzim-browser-chrome".into()),
            job,
        });
        Task::perform(crate::native_jobs::receive(receiver), move |reply| {
            c(Command::PageLongPressTarget(
                window,
                match reply {
                    Ok(crate::native_jobs::Payload::Json(value)) => Some(value),
                    _ => None,
                },
            ))
        })
    }
    pub(crate) fn grow_selection(&mut self, granularity: &'static str) -> Task<Message> {
        let Some(window) = self.browser.long_press_at else {
            return Task::none();
        };
        let (job, receiver) = crate::native_jobs::Job::new();
        self.submit_browser_action(crate::webview_native::BrowserAction::Evaluate {
            source: grow_selection_script(granularity),
            world: enzui_webkit::page::ScriptWorld::Isolated("enzim-browser-chrome".into()),
            job,
        });
        // the menu comes back for the wider selection (Copy, Search …)
        Task::perform(crate::native_jobs::receive(receiver), move |reply| {
            c(Command::PageLongPressTarget(
                window,
                match reply {
                    Ok(crate::native_jobs::Payload::Json(value)) => Some(value),
                    _ => None,
                },
            ))
        })
    }
    pub(crate) fn page_long_press_target(
        &mut self,
        window: iced::Point,
        value: Option<serde_json::Value>,
    ) {
        self.browser.long_press_at = Some(window);
        let target = long_press_target(value.as_ref());
        let items = page_menu::page_menu(&target, self.browser.private);
        self.browser.context.open(
            self.browser.saved.active,
            enzui_core::context_menu::InvocationKind::Pointer(enzui_core::context_menu::Point {
                x: window.x,
                y: window.y,
            }),
            items.into_iter().map(decorate_context).collect(),
        );
    }
}

/// The script a long press asks the page (touch: no right click): what is under the finger at
/// (`x`, `y`) CSS pixels, as WebKit's hit test would report it for a right click there.
pub(crate) fn long_press_script(x: f32, y: f32) -> String {
    format!(
        r#"(() => {{
  const e = document.elementFromPoint({x}, {y});
  const r = {{ link: null, image: null, media: null, editable: false, selection: false }};
  if (!e) return r;
  const a = e.closest('a[href]');
  if (a) r.link = a.href;
  const i = e.closest('img');
  if (i) r.image = i.currentSrc || i.src || null;
  const m = e.closest('video, audio');
  if (m) r.media = m.currentSrc || m.src || null;
  r.editable = !!(e.isContentEditable || e.closest('input, textarea, [contenteditable=""], [contenteditable="true"]'));
  const s = getSelection();
  r.selection = !!(s && String(s).length && s.rangeCount && s.getRangeAt(0).intersectsNode(e));
  // plain text: a finger's long press selects the word under it, as on any phone
  if (!r.link && !r.image && !r.media && !r.editable && !r.selection && s && document.caretRangeFromPoint) {{
    const c = document.caretRangeFromPoint({x}, {y});
    if (c && c.startContainer.nodeType === 3) {{
      s.removeAllRanges();
      s.addRange(c);
      s.modify('move', 'backward', 'word');
      s.modify('extend', 'forward', 'word');
      if (String(s).trim().length) r.selection = true; else s.removeAllRanges();
    }}
  }}
  return r;
}})()"#
    )
}

/// Widen the page's selection to whole sentences / paragraphs around it (`granularity` is
/// "sentence" or "paragraph"), answering as the long-press script does for a selection.
pub(crate) fn grow_selection_script(granularity: &str) -> String {
    let unit = if granularity == "paragraph" {
        "paragraphboundary"
    } else {
        "sentenceboundary"
    };
    format!(
        r#"(() => {{
  const s = getSelection();
  if (!s || !s.rangeCount) return {{ selection: false }};
  const r = s.getRangeAt(0);
  const end = [r.endContainer, r.endOffset];
  s.collapse(r.startContainer, r.startOffset);
  s.modify('move', 'backward', '{unit}');
  const start = [s.anchorNode, s.anchorOffset];
  s.collapse(end[0], end[1]);
  s.modify('move', 'forward', '{unit}');
  s.setBaseAndExtent(start[0], start[1], s.focusNode, s.focusOffset);
  return {{ selection: String(s).trim().length > 0, editable: false }};
}})()"#
    )
}

/// The long-press script's answer as the context target a right click would have had.
pub(crate) fn long_press_target(value: Option<&serde_json::Value>) -> ContextTarget {
    let url = |key: &str| {
        value
            .and_then(|v| v.get(key))
            .and_then(serde_json::Value::as_str)
            .filter(|s| {
                s.starts_with("http:")
                    || s.starts_with("https:")
                    || s.starts_with("data:")
                    || s.starts_with("blob:")
                    || s.starts_with("file:")
            })
            .map(enzui_webkit::web::PolicyUrl::new)
    };
    let flag = |key: &str| {
        value
            .and_then(|v| v.get(key))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    ContextTarget {
        link: url("link"),
        image: url("image"),
        media: url("media"),
        editable: flag("editable"),
        selection: flag("selection"),
        spelling: None,
    }
}
