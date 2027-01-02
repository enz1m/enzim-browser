use crate::{App, Message, webview::WebViewService, webview_native::BrowserAction};
use enzui_theme::text_scale::ui_px;
use enzui_widgets::scroll_view::enz_scrollable as scrollable;
use iced::{Element, Length, Task};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
#[path = "browser_containers.rs"]
pub(crate) mod containers;
#[path = "browser_export.rs"]
pub(crate) mod export;
#[path = "browser_extensions.rs"]
pub(crate) mod extensions_ui;
use export::ExportCommand;
#[path = "browser_import.rs"]
pub(crate) mod import_page;
use import_page::ImportCommand;
#[path = "browser_devtools.rs"]
pub(crate) mod devtools;
use devtools::DevCommand;
#[path = "browser_inspector.rs"]
mod inspector;
#[path = "browser_network.rs"]
mod network;
use inspector::InspectCommand;
use network::NetworkCommand;
#[path = "browser_local.rs"]
pub(crate) mod local;
#[path = "browser_permissions.rs"]
mod permissions;
use permissions::PermissionCommand;
#[path = "browser_find.rs"]
mod find_bar;
#[path = "browser_sharing.rs"]
mod sharing;
#[path = "browser_shields.rs"]
pub(crate) mod shields;
#[path = "browser_toasts.rs"]
pub(crate) mod toasts;
use shields::ShieldCommand;
#[path = "browser_cookies.rs"]
pub(crate) mod cookies;
use cookies::CookieCommand;
#[path = "browser_error.rs"]
mod error_page;
pub(crate) use error_page::http_destination;
#[path = "browser_history.rs"]
mod history_page;
#[path = "browser_pages.rs"]
mod pages;
#[path = "browser_privacy.rs"]
mod privacy_settings;
#[path = "browser_search.rs"]
mod search_settings;
#[path = "browser_settings_search.rs"]
pub(crate) mod settings_search;
use privacy_settings::PrivacyCommand;
#[path = "browser_downloads.rs"]
pub(crate) mod download_panel;
#[path = "browser_tabs.rs"]
mod tabs;
#[path = "browser_zoom.rs"]
mod zoom;
use download_panel::DownloadCommand;
#[path = "browser_credentials.rs"]
pub(crate) mod credentials_ui;
use credentials_ui::CredentialCommand;
#[path = "browser_appearance.rs"]
pub(crate) mod appearance_ui;
use appearance_ui::AppearanceCommand;
#[path = "browser_actions.rs"]
pub(crate) mod actions;
use actions::ActionCommand;
#[path = "browser_bookmarks.rs"]
pub(crate) mod bookmarks;
use bookmarks::BookmarkCommand;
#[path = "browser_bookmark_bar.rs"]
pub(crate) mod bookmark_bar;
#[path = "browser_color.rs"]
pub(crate) mod color;
#[path = "browser_popups.rs"]
pub(crate) mod popups;
use color::ColorCommand;
#[path = "browser_dates.rs"]
pub(crate) mod dates;
#[path = "browser_page_menu.rs"]
mod page_menu;
#[path = "browser_sound.rs"]
pub(crate) mod sound;
#[path = "browser_spelling.rs"]
pub(crate) mod spelling;
#[path = "browser_tab_move.rs"]
pub(crate) mod tab_move;
use dates::DateCommand;
#[path = "browser_fullscreen.rs"]
pub(crate) mod fullscreen;
#[path = "browser_immersive.rs"]
pub(crate) mod immersive;
#[path = "browser_preferences.rs"]
pub(crate) mod preferences;
#[path = "browser_save_place.rs"]
pub(crate) mod save_place;
use preferences::PreferenceCommand;
#[path = "browser_print.rs"]
pub(crate) mod print;
use print::PrintCommand;
#[path = "browser_leaving.rs"]
mod leaving;
#[path = "browser_web_apps.rs"]
pub(crate) mod web_apps_ui;
use web_apps_ui::WebAppCommand;
#[path = "browser_prompts.rs"]
pub(crate) mod prompts;
use prompts::PromptCommand;

#[derive(Debug, Clone)]
pub(crate) enum ContainerCommand {
    Open,
    NewTab(Option<u64>),
    Reopen(u64, Option<u64>),
    Edit(Option<u64>),
    Back,
    Override(&'static str, Option<bool>),
    Identity(crate::user_agent::Change),
    Proxy(String),
    DenyAgents(bool),
    ProxyUsername(String),
    ProxyPassword(crate::credentials::Secret),
    Name(String),
    Color(usize),
    Icon(usize),
    Menu(enzui_widgets::menu_button::MenuButtonEvent),
    Save,
    DeleteRequest(u64),
    DeleteConfirm(u64),
    StorageRemoved(u64, Result<(), String>),
}
#[derive(Clone, Debug)]
pub(crate) struct DroppedFilesBatch {
    pub(crate) uris: Vec<String>,
    pub(crate) total: usize,
    pub(crate) no_copy_warning: bool,
    pub(crate) no_space_refused: usize,
    pub(crate) too_large_refused: usize,
    pub(crate) _guard: Option<std::sync::Arc<crate::local_copies::BatchGuard>>,
}

#[derive(Debug, Clone)]
pub(crate) enum Command {
    /// Ends the screen sharing of a tab's page.
    StopSharing(u64),
    /// The pointer came onto or left the sharing line over a fullscreen page.
    SharingHovered(bool),
    Appearance(AppearanceCommand),
    Prompt(PromptCommand),
    Action(ActionCommand),
    Preference(PreferenceCommand),
    Extension(extensions_ui::ExtensionCommand),
    Settings(settings_search::SettingsCommand),
    PrintJob(PrintCommand),
    Bookmarks(BookmarkCommand),
    /// Files another app dropped on the page area.
    FilesDropped(enzui_widgets::file_drop::FileDrop),
    /// Result of validating and copying dropped files off the UI thread.
    DroppedFilesPrepared(DroppedFilesBatch),
    /// Continue to the page whose certificate failed validation.
    TrustCertificate,
    /// Leaves an error for the page behind it, with what was typed there.
    ReturnToPage,
    /// F11: the window takes the screen, or gives it back.
    Fullscreen,
    Credential(CredentialCommand),
    Download(DownloadCommand),
    Export(ExportCommand),
    Dev(DevCommand),
    Inspect(InspectCommand),
    Network(NetworkCommand),
    Permission(PermissionCommand),
    Notifications(crate::website_notifications::Command),
    Welcome(crate::welcome::Command),
    Shields(ShieldCommand),
    Cookies(CookieCommand),
    Privacy(PrivacyCommand),
    Container(ContainerCommand),
    Import(ImportCommand),
    WebApp(WebAppCommand),
    OpenLocal,
    /// The interstitial's "Don't ask again for local network addresses",
    /// applied when the person opens the address.
    LocalDontAsk(bool),
    /// The setting that opens local network addresses without asking.
    LocalWithoutAsking(bool),
    /// The address bar's address, chosen by the person.
    AddressSubmit,
    ChooseProfile,
    ExternalVisit(String),
    /// An address opened from outside in a new tab of this container, or of
    /// none.
    ExternalVisitIn(String, Option<u64>),
    MaintenancePoll,
    Toast(enzui_widgets::toast_host::ToastEvent),
    Window(enzui_widgets::title_bar_gesture::WindowCommand),
    ChooserWake,
    ChooserEvent(enzui_widgets::file_chooser::FallbackEvent),
    FilesChosen(
        (u64, enzui_webkit::page::PageRequestId),
        enzui_core::portal::PortalOutcome<enzui_core::portal::op::FileResult>,
    ),
    TabContext(usize, iced::Point),
    ChromeContext(iced::Point),
    GroupContext(usize, iced::Point),
    Context(enzui_widgets::context_menu_host::ContextMenuEvent),
    Menu(enzui_widgets::menu_button::MenuButtonEvent),
    Pointer(iced::Point),
    Viewport(iced::Size),
    Reload,
    Stop,
    CopyText(String),
    CopySelection,
    Paste,
    Edit(&'static str),
    AnswerOption(usize),
    AnswerDialog(bool),
    PromptText(String),
    New,
    CloseActive,
    Cycle(bool),
    ToggleTabs,
    Immersive(immersive::ImmersiveCommand),
    DropTabs(enzui_core::drag::DropRequest),
    DropVisibleTabs(enzui_core::drag::DropRequest, Vec<u64>),
    TopTabsMenu,
    StartGo,
    Startup(usize),
    StartupPage(String),
    Navigate(String),
    BookmarkSearch(String),
    BookmarkMore,
    RemoveBookmark(String),
    Modal(enzui_widgets::modal_host::ModalHostEvent),
    /// Moves the keyboard through a permission question; backwards when set.
    QuestionFocus(bool),
    Dismiss,
    Escape,
    Submit,
    Query(String),
    SuggestionMove(bool),
    AddressSuggestionMove(bool),
    AddressSuggestionsDismiss,
    Select(usize),
    Close(usize),
    /// Closes a tab once its page agrees.
    AskClose(usize),
    /// Closes what waits for pages that have not answered in time.
    CloseUnanswered,
    /// Stops the running downloads and goes on closing the window.
    StopDownloads,
    /// Every page agreed to the window closing.
    CloseWindow,
    Pin(usize),
    Panel(Panel),
    Layout(Layout),
    Right(bool),
    Bookmark,
    Visit(String),
    /// The wave on a sounding tab moves on.
    SoundBeat,
    /// The colour dialog of a page's colour field.
    Color(ColorCommand),
    /// The calendar or list of times of a page's date or time field.
    Date(DateCommand),
    /// Spelling: the setting, and the corrections in the page menu.
    Spelling(spelling::SpellingCommand),
    NewWindow,
    NewPrivateWindow,
    Minimize,
    Maximize,
    Exit,
    Find(String),
    FindCase,
    FindNext(bool),
    Input(crate::browser_input::InputCommand),
    Pdf(crate::browser_pdf::PdfCommand),
    Zoom(i32),
    ZoomTo(i32),
    MenuZoom(i32),
    MenuZoomHover,
    ZoomMenu(enzui_widgets::menu_button::MenuButtonEvent),
    AssignGroup(usize, usize),
    Group(usize),
    NewGroup,
    GroupDrop(enzui_core::drag::DropRequest, u64),
    GroupName(String),
    GroupColor(usize),
    Ungroup(usize),
    /// Ends a group; its tabs stay where it was, in no group.
    RemoveGroup(usize),
    /// Closes a group's tabs and ends the group.
    CloseGroup(usize),
    Print,
    OpenPdf,
    PdfOpen(std::path::PathBuf),
    PdfReady(u64, Result<crate::pdf::Page, String>),
    PdfClose,
    Reopen,
    Duplicate(usize),
    CopyUrl,
    HistoryFilter(String),
    HistoryRange(crate::history::Range),
    HistoryDelete(i64),
    HistoryPage(i32),
    HistoryClearRequest,
    HistoryClearConfirm,
    SelectEngine(usize),
    SearchSuggestionsEnabled(bool),
    SearchSuggestionsReady(u64, Vec<String>),
    EngineName(String),
    EngineTemplate(String),
    AddEngine,
    RemoveEngine(String),
    ToggleEngineEditor,
    ExternalPdfs(bool),
    MemoryMode(crate::webview_native::MemoryMode),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Panel {
    None,
    New,
    Options,
    Script,
    /// A server's request to sign in (HTTP authentication).
    SignIn,
    /// A bookmark's name and folder.
    BookmarkEdit,
    /// The colour for a page's colour field.
    Color,
    Downloads,
    Extensions,
    Security,
    Passwords,
    Permissions,
    /// A site's request for a permission.
    PermissionQuestion,
    Shields,
    Settings,
    Export,
    History,
    Bookmarks,
    Find,
    Group(usize),
    HistoryClear,
    StopDownloads,
    ContainerDelete,
    CookieClear,
    /// Cookies and site data, opened from Settings.
    Cookies,
    PermissionSettings,
    /// A page's passkey request.
    Passkey,
    /// The Appearance popup.
    Theme,
    /// The question that installs a website as an app.
    WebAppInstall,
    WebAppRemove,
    WebAppContainer,
    WebAppExtensions,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub(crate) enum Layout {
    Top,
    #[default]
    Sidebar,
    Icons,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InternalPage {
    New,
    Settings,
    Bookmarks,
    History,
    Containers,
    Cookies,
    Passwords,
    Import,
}
impl InternalPage {
    pub(crate) fn from_url(url: &str) -> Option<Self> {
        match url.trim_end_matches('/') {
            "" | "enzim://newtab" | "about:newtab" => Some(Self::New),
            "enzim://settings" => Some(Self::Settings),
            "enzim://bookmarks" => Some(Self::Bookmarks),
            "enzim://history" => Some(Self::History),
            "enzim://containers" => Some(Self::Containers),
            "enzim://cookies" => Some(Self::Cookies),
            "enzim://passwords" => Some(Self::Passwords),
            "enzim://import" => Some(Self::Import),
            "enzim://qa" => None,
            settings if settings.starts_with("enzim://settings/") => Some(Self::Settings),
            unknown if unknown.starts_with("enzim://") => Some(Self::New),
            _ => None,
        }
    }
    pub(crate) fn is_library(self) -> bool {
        matches!(
            self,
            Self::Bookmarks | Self::History | Self::Containers | Self::Passwords
        )
    }
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::New => "New tab",
            Self::Settings => "Settings",
            Self::Bookmarks => "Bookmarks",
            Self::History => "History",
            Self::Containers => "Containers",
            Self::Cookies => "Cookies and site data",
            Self::Passwords => "Passwords",
            Self::Import => "Import browser data",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Self::New => "compass",
            Self::Settings => "settings",
            Self::Bookmarks => "bookmark",
            Self::History => "history",
            Self::Containers => "container",
            Self::Cookies => "cookie",
            Self::Passwords => "key-round",
            Self::Import => "folder-input",
        }
    }
    pub(crate) fn url(self) -> &'static str {
        match self {
            Self::New => "",
            Self::Settings => "enzim://settings",
            Self::Bookmarks => "enzim://bookmarks",
            Self::History => "enzim://history",
            Self::Containers => "enzim://containers",
            Self::Cookies => "enzim://cookies",
            Self::Passwords => "enzim://passwords",
            Self::Import => "enzim://import",
        }
    }
}
static NEXT_TAB_KEY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
pub(crate) fn next_tab_key() -> u64 {
    NEXT_TAB_KEY.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct TabInfo {
    #[serde(default = "next_tab_key")]
    pub(crate) key: u64,
    #[serde(skip)]
    pub(crate) favicon: Option<iced::widget::image::Handle>,
    #[serde(skip)]
    pub(crate) page_copy: Option<std::sync::Arc<actions::PageCopy>>,
    pub(crate) url: String,
    pub(crate) title: String,
    pub(crate) pinned: bool,
    pub(crate) group: Option<usize>,
    #[serde(default)]
    pub(crate) container: Option<u64>,
    /// Kept documents this tab has shown. Their copies stay while the tab can
    /// be used or reopened, also after it has moved on to another page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) local_documents: Vec<String>,
}
impl TabInfo {
    fn blank() -> Self {
        Self {
            local_documents: Vec::new(),
            key: next_tab_key(),
            favicon: None,
            page_copy: None,
            url: String::new(),
            title: "New tab".into(),
            pinned: false,
            group: None,
            container: None,
        }
    }
    fn note_local_document(&mut self) {
        if self.url.starts_with("file:")
            && !self.local_documents.contains(&self.url)
            && crate::local_copies::may_be_kept(&self.url)
        {
            self.local_documents.push(self.url.clone());
        }
    }

    pub(crate) fn local_copy_urls(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.url)
            .chain(&self.local_documents)
            .filter(|url| url.starts_with("file:"))
    }
}
pub(crate) struct SleepingTab {
    pub(crate) pdf: Option<crate::pdf::Page>,
    pub(crate) host: RefCell<WebViewService>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) color: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum TabStripEntry {
    Tab(u64),
    Group(usize),
}
/// The tabs of one normal window.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct SavedWindow {
    pub(crate) tabs: Vec<TabInfo>,
    pub(crate) active: usize,
    pub(crate) groups: Vec<Group>,
    pub(crate) tab_order: Vec<TabStripEntry>,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) delegated_tabs: std::collections::BTreeSet<u64>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Saved {
    pub(crate) tabs: Vec<TabInfo>,
    pub(crate) active: usize,
    /// The normal windows after the first, whose tabs are in the fields here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) windows: Vec<SavedWindow>,
    pub(crate) layout: Layout,
    pub(crate) right: bool,
    pub(crate) bookmarks: Vec<TabInfo>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) bookmark_folders: std::collections::BTreeMap<String, Vec<String>>,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) folders: std::collections::BTreeSet<Vec<String>>,
    #[serde(skip_serializing)]
    pub(crate) history: Vec<crate::history::Visit>,
    /// Visits of an old session the history database could not take yet.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) unmigrated_history: Vec<crate::history::Visit>,
    pub(crate) groups: Vec<Group>,
    pub(crate) tab_order: Vec<TabStripEntry>,
    pub(crate) downloads: Vec<crate::downloads::Archive>,
    pub(crate) containers: Vec<crate::profiles::Container>,
    pub(crate) search: crate::search::Search,
    pub(crate) local_sites: Vec<local::LocalSite>,
    /// Local network addresses open without the Open address step when the
    /// Browser or a page on the local network opens them.
    pub(crate) local_without_asking: bool,
    /// Tabs whose address an agent or another app chose last; they never
    /// open a local address without asking, also once restored.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub(crate) delegated_tabs: std::collections::BTreeSet<u64>,
    pub(crate) site_permissions: Vec<crate::site_permissions::Choice>,
    pub(crate) middle_autoscroll: bool,
    pub(crate) external_pdfs: bool,
    pub(crate) startup: crate::startup::Mode,
    pub(crate) startup_page: String,
    pub(crate) notifications: crate::website_notifications::Policy,
    pub(crate) welcome_version: Option<u32>,
    pub(crate) privacy: crate::privacy::Privacy,
    #[serde(skip_serializing_if = "crate::extensions::Registry::is_empty")]
    pub(crate) extensions: crate::extensions::Registry,
    pub(crate) store_clock: crate::extensions::store::Clock,
    /// The zoom chosen for a site, by host and port; 100 is not kept.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(crate) site_zoom: std::collections::BTreeMap<String, i32>,
    /// The folder downloads are saved to; `None` for the default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) download_folder: Option<String>,
    /// Whether each download asks where it is saved.
    pub(crate) ask_download_place: bool,
    /// Whether the bookmarks bar is shown under the toolbar.
    pub(crate) bookmarks_bar: bool,
    /// Immersive view: the page fills the window inside a thin frame, and
    /// the top bar and the tab sidebar slide over it when the pointer reaches
    /// their edge.
    pub(crate) immersive: bool,
    /// What the immersive bars are made of.
    pub(crate) immersive_style: immersive::ImmersiveStyle,
    /// Whether spelling is checked in what is typed into pages.
    pub(crate) spell_check: bool,
    /// The languages to check in; empty for the desktop's own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) spell_languages: Vec<String>,
    pub(crate) assistant: crate::assistant::Settings,
    /// How readily hidden tabs give back memory.
    #[serde(default)]
    pub(crate) memory_mode: crate::webview_native::MemoryMode,
}
impl Default for Saved {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            windows: Vec::new(),
            layout: Layout::default(),
            right: false,
            bookmarks: Vec::new(),
            bookmark_folders: Default::default(),
            folders: Default::default(),
            history: Vec::new(),
            unmigrated_history: Vec::new(),
            groups: Vec::new(),
            tab_order: Vec::new(),
            downloads: Vec::new(),
            containers: crate::profiles::defaults(),
            search: crate::search::Search::default(),
            local_sites: Vec::new(),
            local_without_asking: false,
            delegated_tabs: std::collections::BTreeSet::new(),
            site_permissions: Vec::new(),
            middle_autoscroll: false,
            external_pdfs: false,
            startup: Default::default(),
            startup_page: String::new(),
            notifications: Default::default(),
            welcome_version: None,
            privacy: Default::default(),
            extensions: Default::default(),
            store_clock: Default::default(),
            site_zoom: Default::default(),
            download_folder: None,
            ask_download_place: false,
            bookmarks_bar: false,
            immersive: false,
            immersive_style: immersive::ImmersiveStyle::default(),
            spell_check: true,
            spell_languages: Vec::new(),
            assistant: Default::default(),
            memory_mode: Default::default(),
        }
    }
}
pub(crate) struct Browser {
    /// Set in the windows of a website installed as an app.
    pub(crate) web_app: Option<Box<web_apps_ui::AppWindow>>,
    /// A window without a tab strip: it saves the last normal window's tabs.
    pub(crate) borrows_session: bool,
    /// Names this window among the normal ones of the session.
    pub(crate) session_window: u64,
    launcher_available: bool,
    pub(crate) web_app_install: Option<web_apps_ui::Install>,
    pub(crate) web_app_removal: Option<web_apps_ui::Removal>,
    pub(crate) extension_popup: extensions_ui::popup::Popup,
    pub(crate) video_tools: extensions_ui::youtube::Session,
    pub(crate) extension_menu: crate::extensions::menu::Offered,
    pub(crate) extension_review: Option<extensions_ui::InstallReview>,
    pub(crate) store_request: Option<crate::extensions::store::Request>,
    pub(crate) settings_search: settings_search::State,
    pub(crate) remote_search: crate::search_suggestions::State,
    pub(crate) credentials: credentials_ui::State,
    pub(crate) appearance: appearance_ui::State,
    pub(crate) desktop_notifications: crate::website_notifications::State,
    pub(crate) importing: crate::imports::State,
    pub(crate) container_routes: std::collections::BTreeMap<u64, String>,
    /// Each proxied container's proxy password, as first read from the
    /// desktop keyring (or saved) this session; the route it signs in on
    /// stays as it was until the browser restarts.
    pub(crate) proxy_passwords:
        std::cell::RefCell<std::collections::BTreeMap<u64, crate::credentials::Secret>>,
    pub(crate) input: crate::browser_input::State,
    pub(crate) pdf_cache: std::sync::Arc<crate::pdf::Cache>,
    pub(crate) pdf_prefetch: Option<(u64, crate::browser_pdf::Request)>,
    pub(crate) pdf_external_error: Option<(u64, String)>,
    pub(crate) pdf_requests: std::collections::BTreeMap<u64, crate::browser_pdf::Request>,
    pub(crate) favicons: crate::favicons::Cache,
    pub(crate) copy_generation: u64,
    /// A temporary window for one sign-in, started by another program.
    pub(crate) temporary_sign_in: bool,
    pub(crate) private_scope: std::rc::Rc<()>,
    pub(crate) maintenance: Vec<containers::Cleanup>,
    pub(crate) container_edit: Option<u64>,
    pub(crate) container_editor_open: bool,
    pub(crate) container_policy: crate::container_privacy::Overrides,
    /// A proxy password typed into the container editor and not yet saved.
    pub(crate) container_proxy_password: crate::credentials::Secret,
    pub(crate) container_agent_custom: bool,
    pub(crate) container_name: String,
    pub(crate) container_color: usize,
    pub(crate) container_icon: usize,
    pub(crate) container_menu_model: enzui_core::menu_model::MenuModel,
    pub(crate) container_menu_state: enzui_core::menu_model::MenuState,
    pub(crate) suggestion_highlight: Option<usize>,
    pub(crate) address_suggestions_open: bool,
    pub(crate) start_suggestions_open: bool,
    pub(crate) address_suggestion_highlight: Option<usize>,
    pub(crate) local_grants: Vec<(Option<u64>, String)>,
    /// The folders each tab has shown files from since it last left local
    /// files, newest last, so Back can return to them.
    pub(crate) local_folders: std::collections::HashMap<u64, Vec<String>>,
    /// Sign-in answers on this computer that opened without asking: the tab
    /// each opened in, and its grant, which ends once that page has loaded.
    pub(crate) loopback_answers: Vec<(u64, Option<u64>, String)>,
    /// The addresses of tabs restored from the last session that have not
    /// loaded since: loading one again repeats an earlier visit.
    pub(crate) restored_addresses: std::collections::HashMap<u64, String>,
    /// The failure the selected tab's local destination checks last saw.
    pub(crate) failure_checked: u64,
    /// Local destinations the other windows allow, kept by the window list.
    pub(crate) local_elsewhere: Vec<local::Claim>,
    /// The interstitial's "Don't ask again" box, until it is acted on.
    pub(crate) local_dont_ask: bool,
    pub(crate) container_notice: String,
    pub(crate) new_tab_container: Option<u64>,
    pub(crate) history_store: crate::history::Store,
    pub(crate) history_filter: String,
    pub(crate) history_range: crate::history::Range,
    pub(crate) history_page: usize,
    pub(crate) history_total: usize,
    pub(crate) history_matches: Vec<crate::history::Visit>,
    pub(crate) history_cleanup: Option<(String, i64, usize)>,
    pub(crate) export: export::ExportState,
    pub(crate) devtools: devtools::DevTools,
    pub(crate) cookies: cookies::CookieState,
    pub(crate) engine_name: String,
    pub(crate) engine_template: String,
    pub(crate) engine_edit: bool,
    pub(crate) engine_error: String,
    pub(crate) questions: permissions::Questions,
    /// Requests the person blocked in this session; the same request is
    /// refused without asking until the browser restarts or the site's
    /// permissions change.
    pub(crate) site_list: permissions::SiteList,
    pub(crate) permission_denied: Vec<crate::browser::permissions::Denial>,
    pub(crate) private: bool,
    pub(crate) private_profiles:
        std::collections::BTreeMap<Option<u64>, enzui_webkit::web::WebProfile>,
    pub(crate) chooser:
        enzui_widgets::file_chooser::ChooserSession<(u64, enzui_webkit::page::PageRequestId)>,
    pub(crate) context: enzui_widgets::context_menu_host::ContextMenu<usize, Command>,
    pub(crate) menu_model: enzui_core::menu_model::MenuModel,
    pub(crate) menu_state: enzui_core::menu_model::MenuState,
    pub(crate) zoom_menu_model: enzui_core::menu_model::MenuModel,
    pub(crate) zoom_menu_state: enzui_core::menu_model::MenuState,
    pub(crate) zoom_menu_key: (i32, bool),
    pub(crate) pointer: iced::Point,
    pub(crate) viewport: iced::Size,
    pub(crate) saved: Saved,
    pub(crate) sleeping: Vec<Option<SleepingTab>>,
    pub(crate) panel: Panel,
    pub(crate) library: Option<InternalPage>,
    pub(crate) query: String,
    pub(crate) bookmark_query: String,
    pub(crate) bookmark_section: Option<Vec<String>>,
    pub(crate) folder_editor: Option<(bool, String, Option<&'static str>)>,
    pub(crate) bookmarks_limit: usize,
    pub(crate) tabs_open: bool,
    /// The immersive bars: whether each is out and where the pointer is.
    pub(crate) immersive: immersive::ImmersiveState,
    /// Tabs just opened, by key, with when: their row makes an entrance.
    pub(crate) tab_entrances: std::collections::HashMap<u64, std::time::Instant>,
    pub(crate) closed: Vec<TabInfo>,
    pub(crate) zoom: i32,
    /// Operation results and failures, shown bottom-right.
    pub(crate) toasts: toasts::Toasts,
    pub(crate) options: Option<enzui_webkit::page::OptionMenuRequest>,
    pub(crate) dialog: Option<enzui_webkit::page::ScriptDialogRequest>,
    pub(crate) prompt: String,
    pub(crate) sign_in: Option<prompts::SignIn>,
    /// The choice of the list on show that the keyboard is on.
    pub(crate) option_highlight: Option<usize>,
    pub(crate) fullscreen: fullscreen::Fullscreen,
    pub(crate) print_pending: bool,
    pub(crate) bookmark_edit: Option<bookmarks::BookmarkEdit>,
    /// The folder of the bookmarks bar whose list is open.
    pub(crate) bar_open: Option<String>,
    /// The download whose place is being asked for.
    pub(crate) download_ask: Option<u64>,
    pending_popups: popups::PendingPopups,
    /// The tabs made around windows pages opened, each with the tab that
    /// opened it.
    pub(crate) popup_openers: std::collections::BTreeMap<u64, u64>,
    /// The colour field being answered, and the colour chosen so far.
    pub(crate) color: Option<color::Choosing>,
    /// The date or time field whose picker is open.
    pub(crate) date: Option<dates::DateChoosing>,
    /// Where the wave on a sounding tab is in its movement.
    pub(crate) sound_beat: usize,
    /// The tabs whose pages are sounding, and those the person silenced.
    pub(crate) audible: std::collections::BTreeSet<u64>,
    pub(crate) muted: std::collections::BTreeSet<u64>,
    pub(crate) sharing: sharing::Sharing,
    /// The tab whose page raised the dialog, list or sign-in on show.
    pub(crate) prompt_tab: Option<u64>,
    /// The script dialog that has been drawn, and when.
    pub(crate) dialog_shown: Option<(enzui_webkit::page::PageRequestId, std::time::Instant)>,
    pub(crate) leaving: leaving::Leaving,
    pub(crate) pdf: Option<crate::pdf::Page>,
    pub(crate) downloads: crate::downloads::Store,
    pub(crate) download_hosts: Vec<RefCell<WebViewService>>,
    pub(crate) find: String,
    pub(crate) find_case: bool,
    /// Whether the selected tab has a search that is not finished yet.
    find_active: bool,
    pub(crate) find_total: Option<u32>,
    pub(crate) find_index: Option<u32>,
    pub(crate) find_status: String,
    pub(crate) chrome_revision: u64,
    /// A tab is on its way out to a new window; the session is saved once
    /// both windows are right.
    pub(crate) tab_leaving: bool,
    /// The new tab shown in place of tabs that an interrupted start left unloaded.
    left_unloaded: Option<u64>,
}
#[cfg(test)]
pub(crate) fn state_path() -> std::path::PathBuf {
    std::env::var_os("ENZIM_BROWSER_TEST_PROFILE")
        .map_or_else(
            || std::env::temp_dir().join(format!("enzim-browser-unit-{}", std::process::id())),
            std::path::PathBuf::from,
        )
        .join("session.json")
}
#[cfg(not(test))]
pub(crate) fn state_path() -> std::path::PathBuf {
    crate::browser_profile::paths().config.join("session.json")
}
impl Saved {
    /// The settings of a profile that was never used.
    pub(crate) fn new_profile() -> Self {
        let mut saved = Self::default();
        saved.first_run(false);
        saved
    }
    /// Hands visits kept in the session to the database and reads the latest
    /// from there. Without a database they stay in the session.
    fn open_history(&mut self, store: &mut crate::history::Store) -> Result<(), String> {
        self.history.append(&mut self.unmigrated_history);
        store
            .migrate(&self.history)
            .inspect_err(|_| self.unmigrated_history.clone_from(&self.history))?;
        let _ = store.expire(chrono::Utc::now().timestamp_millis());
        self.history = store.query("", 0).unwrap_or_default();
        Ok(())
    }
    /// Tells a new profile, which gets Welcome and starts without the
    /// Assistant, from one whose settings were saved before Welcome existed.
    pub(crate) fn first_run(&mut self, exists: bool) {
        if self.welcome_version.is_none() {
            self.welcome_version = Some(u32::from(exists));
            self.assistant.enabled &= exists;
        }
    }
}
fn addresses(tabs: &[TabInfo]) -> std::collections::HashMap<u64, String> {
    tabs.iter()
        .filter(|tab| !tab.url.is_empty())
        .map(|tab| (tab.key, tab.url.clone()))
        .collect()
}
impl Browser {
    /// Shows the tabs of another window of the saved session.
    pub(crate) fn restore_window(&mut self, window: SavedWindow) {
        self.saved.tabs = window.tabs;
        if self.saved.tabs.is_empty() {
            self.saved.tabs.push(TabInfo::blank());
        }
        self.saved.groups = window.groups;
        self.saved.tab_order = window.tab_order;
        self.saved.delegated_tabs = window.delegated_tabs;
        self.saved.active = window.active.min(self.saved.tabs.len() - 1);
        self.library = self.saved.migrate_library_tabs();
        self.sleeping = self.saved.tabs.iter().map(|_| None).collect();
        self.restored_addresses = addresses(&self.saved.tabs);
    }
    /// Shows a new tab in place of the selected one. The others load when
    /// they are selected.
    pub(crate) fn leave_tabs_unloaded(&mut self) {
        self.library = None;
        if self
            .saved
            .tabs
            .last()
            .is_none_or(|tab| !tab.url.is_empty() || tab.group.is_some())
        {
            self.saved.tabs.push(TabInfo::blank());
            self.sleeping.push(None);
        }
        self.saved.active = self.saved.tabs.len() - 1;
        self.left_unloaded = Some(self.saved.tabs[self.saved.active].key);
    }
    /// Whether the new tab page still has to say why the tabs are not loaded.
    pub(crate) fn tabs_left_unloaded(&self) -> bool {
        self.left_unloaded == Some(self.saved.tabs[self.saved.active].key)
            && self.sleeping.iter().all(Option::is_none)
    }
    pub(crate) fn load() -> Self {
        Self::load_with_privacy(
            crate::sign_in_window::address().is_some()
                || std::env::args().any(|arg| arg == "--private-window"),
        )
    }
    pub(crate) fn load_with_privacy(private: bool) -> Self {
        let loaded = if cfg!(test) {
            crate::session_save::Loaded {
                existed: state_path().exists(),
                ..Default::default()
            }
        } else if private {
            crate::browser_profile::session().peek(&state_path())
        } else {
            crate::browser_profile::session().load(
                &state_path(),
                &[crate::downloads::incoming(), crate::local_copies::root()],
                crate::browser_profile::owned(),
            )
        };
        let mut saved = loaded.saved.unwrap_or_default();
        saved.first_run(loaded.existed);
        #[cfg(not(test))]
        crate::downloads::set_folder(saved.download_folder.as_ref().map(std::path::PathBuf::from));
        let first_window = !loaded.unknown && crate::downloads::note_unsaved(&saved.downloads);
        if !private && !cfg!(test) {
            web_apps_ui::note_first_tabs(&saved);
        }
        NEXT_TAB_KEY.fetch_max(
            std::iter::once(&saved.tabs)
                .chain(saved.windows.iter().map(|window| &window.tabs))
                .flatten()
                .map(|tab| tab.key)
                .max()
                .unwrap_or(0)
                + 1,
            std::sync::atomic::Ordering::Relaxed,
        );
        saved.windows.clear();
        crate::startup::apply(&mut saved, private);
        saved.assistant.migrate();
        crate::webview_native::set_memory_mode(saved.memory_mode);
        if private {
            saved.site_permissions.clear();
            saved.extensions = Default::default();
            saved.store_clock = Default::default();
            saved.local_sites.clear();
            saved.tabs.clear();
            saved.history.clear();
            saved.groups.clear();
            saved.tab_order.clear();
            saved.downloads.clear();
            saved.active = 0;
        }
        if saved.tabs.is_empty() {
            saved.tabs.push(TabInfo::blank());
        }
        saved.active = saved.active.min(saved.tabs.len() - 1);
        let library = saved.migrate_library_tabs();
        let sleeping = (0..saved.tabs.len()).map(|_| None).collect();
        let history_path = state_path().with_file_name("history.sqlite");
        let mut history_store = crate::history::Store::open(if private || cfg!(test) {
            None
        } else {
            Some(&history_path)
        });
        let migration = saved.open_history(&mut history_store);
        let mut toasts = toasts::Toasts::default();
        if let Some(notice) = loaded.notice {
            toasts.error("session-unreadable", notice);
        }
        if let Err(e) = migration {
            toasts.error("history", format!("History could not be opened: {e}"));
        }
        let mut downloads = crate::downloads::Store::from_archive(&saved.downloads);
        if first_window {
            downloads.save_unsaved(&crate::downloads::incoming());
        }
        let restored_addresses = addresses(&saved.tabs);
        Self {
            web_app: None,
            borrows_session: false,
            session_window: next_tab_key(),
            launcher_available: false,
            web_app_install: None,
            web_app_removal: None,
            extension_popup: Default::default(),
            video_tools: Default::default(),
            extension_menu: Default::default(),
            extension_review: None,
            store_request: None,
            settings_search: Default::default(),
            remote_search: Default::default(),
            credentials: Default::default(),
            appearance: Default::default(),
            desktop_notifications: Default::default(),
            importing: Default::default(),
            container_routes: saved
                .containers
                .iter()
                .map(|entry| (entry.id, crate::container_privacy::route(&entry.privacy)))
                .collect(),
            proxy_passwords: Default::default(),
            input: Default::default(),
            pdf_requests: Default::default(),
            pdf_cache: Default::default(),
            pdf_prefetch: None,
            pdf_external_error: None,
            history_store,
            favicons: crate::favicons::Cache::new(private),
            copy_generation: 0,
            private_scope: std::rc::Rc::new(()),
            temporary_sign_in: crate::sign_in_window::address().is_some(),
            maintenance: Vec::new(),
            container_edit: None,
            container_editor_open: false,
            container_policy: Default::default(),
            container_proxy_password: Default::default(),
            container_agent_custom: false,
            container_name: String::new(),
            container_color: 0,
            container_icon: 0,
            container_menu_model: containers::container_menu_model(&saved.containers, None, true),
            container_menu_state: enzui_core::menu_model::MenuState::closed(),
            suggestion_highlight: None,
            address_suggestions_open: false,
            start_suggestions_open: false,
            address_suggestion_highlight: None,
            local_grants: Vec::new(),
            local_folders: std::collections::HashMap::new(),
            loopback_answers: Vec::new(),
            restored_addresses,
            failure_checked: 0,
            local_elsewhere: Vec::new(),
            local_dont_ask: false,
            container_notice: String::new(),
            new_tab_container: None,
            history_filter: String::new(),
            history_range: crate::history::Range::All,
            history_page: 0,
            history_total: 0,
            history_matches: Vec::new(),
            history_cleanup: None,
            export: Default::default(),
            devtools: Default::default(),
            cookies: Default::default(),
            engine_name: String::new(),
            engine_template: String::new(),
            engine_edit: false,
            engine_error: String::new(),
            questions: Default::default(),
            site_list: Default::default(),
            permission_denied: Vec::new(),
            private,
            private_profiles: Default::default(),
            chooser: enzui_widgets::file_chooser::ChooserSession::new().with_fallback(),
            context: Default::default(),
            menu_model: menu_model(&saved.containers, false),
            menu_state: enzui_core::menu_model::MenuState::closed(),
            zoom_menu_model: zoom::preset_model(100, false),
            zoom_menu_state: enzui_core::menu_model::MenuState::closed(),
            zoom_menu_key: (100, false),
            pointer: iced::Point::ORIGIN,
            viewport: iced::Size::new(1400.0, 900.0),
            saved,
            sleeping,
            panel: Panel::None,
            library,
            query: String::new(),
            bookmark_query: String::new(),
            bookmark_section: None,
            folder_editor: None,
            bookmarks_limit: 200,
            tabs_open: false,
            immersive: immersive::ImmersiveState::default(),
            tab_entrances: std::collections::HashMap::new(),
            closed: vec![],
            zoom: 100,
            toasts,
            downloads,
            download_hosts: Vec::new(),
            pdf: None,
            options: None,
            dialog: None,
            prompt: String::new(),
            sign_in: None,
            option_highlight: None,
            prompt_tab: None,
            leaving: leaving::Leaving::default(),
            dialog_shown: None,
            fullscreen: fullscreen::Fullscreen::default(),
            print_pending: false,
            bookmark_edit: None,
            bar_open: None,
            download_ask: None,
            pending_popups: Default::default(),
            popup_openers: std::collections::BTreeMap::new(),
            color: None,
            date: None,
            sound_beat: 0,
            audible: std::collections::BTreeSet::new(),
            sharing: sharing::Sharing::default(),
            muted: std::collections::BTreeSet::new(),
            find: String::new(),
            find_case: false,
            find_active: false,
            find_total: None,
            find_index: None,
            find_status: String::new(),
            chrome_revision: 0,
            tab_leaving: false,
            left_unloaded: None,
        }
    }
    /// The local files that this window, or the tabs of any other normal one,
    /// may need again.
    pub(crate) fn local_copy_urls(&self) -> Vec<String> {
        if self.private {
            return Vec::new();
        }
        self.saved
            .tabs
            .iter()
            .chain(self.closed.iter())
            .flat_map(TabInfo::local_copy_urls)
            .cloned()
            .chain(web_apps_ui::kept_local_copy_urls())
            .collect()
    }

    /// Keeps a closed tab for reopening, the latest hundred of them.
    fn remember_closed(&mut self, tab: TabInfo) {
        const KEPT: usize = 100;
        self.closed.push(tab);
        if self.closed.len() > KEPT {
            self.closed.remove(0);
        }
    }

    pub(crate) fn note_local_documents(&mut self) {
        for tab in &mut self.saved.tabs {
            tab.note_local_document();
        }
    }

    pub(crate) fn save(&mut self) {
        if let Some(snapshot) = self.note_session() {
            self.publish_session(snapshot);
        }
    }

    /// Notes what this window adds to the session, for the next snapshot.
    pub(crate) fn note_session(&mut self) -> Option<Saved> {
        if cfg!(test) || self.tab_leaving {
            return None;
        }
        self.normalize_tab_order();
        self.saved.downloads = self.downloads.archive();
        if self.private {
            return None;
        }
        self.save_web_app_permissions();
        let snapshot = self.session_snapshot();
        if self.borrows_session {
            web_apps_ui::note_borrowed(self.session_window, self.downloads.own_archive());
        } else {
            web_apps_ui::note_tabs(self.session_window, &snapshot, self.downloads.own_archive());
            crate::web_apps::share_containers(
                &snapshot
                    .tabs
                    .iter()
                    .filter_map(|tab| tab.container)
                    .collect(),
                None,
            );
        }
        Some(snapshot)
    }

    /// Writes the session with all its windows as last noted.
    pub(crate) fn publish_session(&mut self, mut snapshot: Saved) {
        web_apps_ui::restore_tabs(&mut snapshot);
        if let Err(error) = crate::browser_profile::session().save(&state_path(), snapshot) {
            self.session_save_error(&error.to_string());
        }
    }

    fn session_snapshot(&self) -> Saved {
        // History is stored in SQLite, not in the session file.
        let source = self.shared_saved();
        let mut saved = Saved {
            tabs: source.tabs.clone(),
            active: source.active,
            windows: Vec::new(),
            layout: source.layout,
            right: source.right,
            bookmarks: source.bookmarks.clone(),
            bookmark_folders: source.bookmark_folders.clone(),
            folders: source.folders.clone(),
            history: Vec::new(),
            unmigrated_history: source.unmigrated_history.clone(),
            groups: source.groups.clone(),
            tab_order: source.tab_order.clone(),
            downloads: source.downloads.clone(),
            containers: source.containers.clone(),
            search: source.search.clone(),
            local_sites: source.local_sites.clone(),
            local_without_asking: source.local_without_asking,
            delegated_tabs: source.delegated_tabs.clone(),
            site_permissions: source.site_permissions.clone(),
            middle_autoscroll: source.middle_autoscroll,
            external_pdfs: source.external_pdfs,
            startup: source.startup,
            startup_page: source.startup_page.clone(),
            notifications: source.notifications,
            welcome_version: source.welcome_version,
            privacy: source.privacy.clone(),
            extensions: source.extensions.clone(),
            store_clock: source.store_clock.clone(),
            site_zoom: source.site_zoom.clone(),
            download_folder: source.download_folder.clone(),
            ask_download_place: source.ask_download_place,
            bookmarks_bar: source.bookmarks_bar,
            immersive: source.immersive,
            immersive_style: source.immersive_style,
            spell_check: source.spell_check,
            spell_languages: source.spell_languages.clone(),
            assistant: source.assistant.clone(),
            memory_mode: source.memory_mode,
        };
        // Files fetched as downloads, not shown in a tab
        let fetched: Vec<&str> = self
            .downloads
            .entries
            .iter()
            .filter(|entry| !entry.shown && !entry.viewed)
            .map(|entry| entry.url.as_str())
            .collect();
        for tab in &mut saved.tabs {
            tab.favicon = None;
            // A tab that only ever held a download is saved as a new tab: restoring it would
            // fetch the file again.
            if tab.page_copy.take().is_some() || download_only_tab(tab, &fetched) {
                tab.url.clear();
                tab.title = "New tab".into();
            }
        }
        for bookmark in &mut saved.bookmarks {
            bookmark.favicon = None;
            bookmark.page_copy = None;
        }
        saved
    }

    pub(crate) fn session_save_error(&mut self, error: &str) {
        self.toasts
            .error("session", format!("Could not save session: {error}"));
    }

    #[cfg(test)]
    fn save_to(&mut self, path: &std::path::Path) {
        if !self.private {
            crate::session_save::publish(path, &self.session_snapshot())
                .expect("persist test session");
        }
    }
}
impl App {
    pub(crate) fn clear_site_icons(&mut self) {
        self.browser.favicons.clear();
        for tab in &mut self.browser.saved.tabs {
            tab.favicon = None;
        }
        for tab in &mut self.browser.closed {
            tab.favicon = None;
        }
        self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
    }

    pub(crate) fn browser_command(&mut self, cmd: Command) -> Task<Message> {
        use Command::*;
        if self.browser.temporary_sign_in {
            if matches!(cmd, CloseActive) {
                return Task::done(c(Exit));
            }
            if !crate::sign_in_window::allows(&cmd) {
                return Task::none();
            }
        }
        if let Some(task) = self.web_app_gate(&cmd) {
            return task;
        }
        if self.browser.library.is_some()
            && matches!(
                &cmd,
                Print
                    | Export(
                        ExportCommand::Open | ExportCommand::Begin | ExportCommand::Screenshot
                    )
                    | Dev(_)
                    | Zoom(_)
                    | ZoomTo(_)
                    | MenuZoom(_)
                    | Bookmark
                    | CopySelection
                    | Panel(crate::browser::Panel::Find)
                    | Find(_)
                    | FindCase
                    | FindNext(_)
            )
        {
            return Task::none();
        }
        if matches!(&cmd, Escape) {
            let close = enzui_widgets::menu_button::MenuButtonEvent::Close(
                enzui_core::menu_model::CloseCause::Escape,
            );
            if self.browser.menu_state.is_open() {
                return self.browser_command(Menu(close));
            }
            if self.browser.zoom_menu_state.is_open() {
                return self.browser_command(ZoomMenu(close));
            }
            if self.browser.credentials.inline_open() {
                return self.browser_command(Credential(CredentialCommand::DismissInline));
            }
            if self.browser.panel == crate::browser::Panel::None && self.clear_settings_search() {
                return Task::none();
            }
        }
        // On the Settings page, Ctrl+F searches the settings.
        if matches!(&cmd, Panel(crate::browser::Panel::Find)) && self.settings_page_is_open() {
            return self.focus_settings_search();
        }
        let order_changed = matches!(
            &cmd,
            Pin(_) | Group(_) | NewGroup | Ungroup(_) | AssignGroup(_, _) | RemoveGroup(_)
        );
        // Immersive view's pointer tracking, its sidebar's edge and hover,
        // is not something the person did to a menu.
        let background_update = matches!(
            &cmd,
            MaintenancePoll
                | Extension(
                    extensions_ui::ExtensionCommand::Refreshed(_)
                        | extensions_ui::ExtensionCommand::Video(_)
                        | extensions_ui::ExtensionCommand::CheckStore
                        | extensions_ui::ExtensionCommand::Checked(..)
                )
                | SearchSuggestionsReady(..)
                | Settings(settings_search::SettingsCommand::Fade(_))
                | Notifications(crate::website_notifications::Command::Wake)
        ) || matches!(&cmd, Credential(command) if command.is_background_update())
            || matches!(&cmd, Immersive(command) if command.is_pointer_tracking());
        if !background_update
            && !matches!(
                cmd,
                Menu(_)
                    | MenuZoom(_)
                    | MenuZoomHover
                    | Dismiss
                    | Pointer(_)
                    | Viewport(_)
                    | Context(_)
                    | Appearance(AppearanceCommand::AddressHover(_))
            )
        {
            self.browser
                .menu_state
                .close(enzui_core::menu_model::CloseCause::Escape);
        }
        if !background_update
            && !matches!(
                cmd,
                ZoomMenu(_)
                    | Pointer(_)
                    | Viewport(_)
                    | Appearance(AppearanceCommand::AddressHover(_))
            )
        {
            self.browser
                .zoom_menu_state
                .close(enzui_core::menu_model::CloseCause::Escape);
        }
        let mut task = Task::none();
        match cmd {
            ZoomMenu(event) => return self.zoom_menu_event(event),
            ZoomTo(percent) => return self.apply_page_zoom(percent),
            MenuZoomHover => {
                self.clear_browser_menu_hover();
                return Task::none();
            }
            MenuZoom(percent) => {
                self.clear_browser_menu_hover();
                return self.apply_page_zoom(percent);
            }
            Input(command) => return self.input_command(command),
            Pdf(command) => return self.pdf_command(command),
            Download(command) => return self.download_command(command),
            Export(command) => return self.export_command(command),
            Dev(command) => return self.dev_command(command),
            Network(command) => return self.network_command(command),
            Inspect(command) => return self.inspector_command(command),
            OpenLocal => return self.open_local_site(),
            LocalDontAsk(value) => self.browser.local_dont_ask = value,
            LocalWithoutAsking(value) => self.set_local_without_asking(value),
            AddressSubmit => {
                let address = self
                    .selected_address_suggestion()
                    .unwrap_or_else(|| self.browser.saved.search.resolve(&self.address));
                self.grant_chosen_local(&address);
                return self.update(Message::BrowserGo);
            }
            Credential(command) => return self.credential_command(command),
            Prompt(command) => return self.prompt_command(command),
            Action(command) => return self.action_command(command),
            Preference(command) => return self.preference_command(command),
            Extension(command) => return self.extension_command(command),
            Settings(command) => return self.settings_command(command),
            Color(command) => return self.color_command(command),
            Date(command) => return self.date_command(command),
            Spelling(command) => return self.spelling_command(command),
            PrintJob(command) => return self.print_command(command),
            Bookmarks(command) => return self.bookmark_command(command),
            Fullscreen => return self.fullscreen_toggle(),
            TrustCertificate => {
                let host = match &self.webview.borrow().native_worker_error {
                    Some(crate::webview_native::NativeWorkerError::Certificate { host }) => {
                        Some(host.clone())
                    }
                    _ => None,
                };
                if let Some(host) = host {
                    self.submit_browser_action(BrowserAction::TrustCertificate(host));
                    // The address alone would load without the form's data.
                    if self.webview.borrow().form_failed() {
                        return self.return_to_page();
                    }
                    return Task::done(Message::BrowserGo);
                }
            }
            ReturnToPage => return self.return_to_page(),
            Appearance(command) => return self.appearance_command(command),
            Permission(command) => return self.permission_command(command),
            Notifications(command) => return self.notification_command(command),
            Welcome(command) => return self.welcome_command(command),
            Shields(command) => return self.shield_command(command),
            Cookies(command) => return self.cookie_command(command),
            Privacy(command) => return self.privacy_command(command),
            Container(command) => return self.container_command(command),
            Import(command) => return self.import_command(command),
            WebApp(command) => return self.web_app_command(command),
            ChooseProfile => {
                if let Err(error) = crate::browser_profile::open_chooser() {
                    self.browser.toasts.error("profiles", error);
                }
            }
            MaintenancePoll => return Task::none(),
            SoundBeat => {
                self.sound_beat();
                return Task::none();
            }
            Toast(event) => {
                self.browser.toasts.update(event);
                return Task::none();
            }
            Window(command) => {
                use enzui_widgets::title_bar_gesture::WindowCommand as W;
                if self.immersive() && matches!(command, W::Drag | W::Resize(_)) {
                    self.browser.immersive.hold_for_move();
                }
                task = if let Some(id) = self.window_id {
                    command.into_task(id)
                } else {
                    iced::window::latest().and_then(move |id| command.into_task(id))
                };
            }
            ChooserWake => {
                return self
                    .browser
                    .chooser
                    .pump(|tag, outcome| c(Command::FilesChosen(tag, outcome)));
            }
            ChooserEvent(event) => {
                return self
                    .browser
                    .chooser
                    .handle(event, |tag, outcome| c(Command::FilesChosen(tag, outcome)));
            }
            FilesChosen((export::SAVE_TAG, id), outcome) => {
                return self.export_file_chosen(id.get(), outcome);
            }
            FilesChosen((slot, id), outcome) => {
                let paths = if let enzui_core::portal::PortalOutcome::Completed(result) = outcome {
                    result.local_paths()
                } else {
                    vec![]
                };
                if slot == u64::MAX - 4 || slot == u64::MAX - 5 {
                    return self.credential_command(CredentialCommand::FileChosen(
                        id.get(),
                        paths,
                        slot == u64::MAX - 5,
                    ));
                }
                if slot == u64::MAX - 3 {
                    return self.import_source_chosen(paths, crate::imports::from_folder);
                }
                if slot == import_page::FILE_TAG {
                    return self
                        .import_source_chosen(paths, |path| Ok(crate::imports::from_file(path)));
                }
                if slot == crate::assistant::PICTURES_TAG {
                    return self.assistant_update(crate::assistant::Msg::PicturesChosen(paths));
                }
                if slot == bookmarks::EXPORT_TAG {
                    return self.bookmarks_export_chosen(paths);
                }
                if matches!(slot, extensions_ui::PHOTO_TAG | extensions_ui::CROP_TAG) {
                    return self.extension_photo_chosen(
                        id.get(),
                        paths,
                        slot == extensions_ui::CROP_TAG,
                    );
                }
                if slot == extensions_ui::RECIPE_TAG {
                    return self.recipe_file_chosen(id.get(), paths);
                }
                if slot == extensions_ui::EXTENSION_TAG {
                    return self.extension_file_chosen(paths);
                }
                if slot == preferences::FOLDER_TAG {
                    self.download_folder_chosen(paths);
                    return task;
                }
                if slot == save_place::PLACE_TAG {
                    return self.download_place_chosen(id.get(), paths);
                }
                if slot == u64::MAX {
                    if let Some(path) = paths.first() {
                        return self.browser_command(PdfOpen(path.clone()));
                    }
                    return task;
                }
                let action = BrowserAction::Files(id, paths);
                if self.browser.saved.tabs[self.browser.saved.active].key == slot {
                    self.submit_browser_action(action);
                } else {
                    if let Some(index) = self.browser.saved.tabs.iter().position(|t| t.key == slot)
                        && let Some(tab) = &self.browser.sleeping[index]
                    {
                        let host = tab.host.borrow();
                        if let (Some(view), Some(native)) = (host.live_view, &host.native) {
                            let _ = native.browse(&host.router, view, action);
                        }
                    }
                }
            }
            Viewport(size) => {
                if self.browser.viewport != size {
                    self.browser.tabs_open = false;
                }
                self.browser.viewport = size;
                // A glass frame's blur follows the window's shape.
                return Task::batch([task, self.appearance_backdrop()]);
            }
            Pointer(point) => {
                self.browser.pointer = point;
                self.sharing_pointer(point);
                self.assistant_pointer(point);
                if self.browser.devtools.resizing {
                    self.browser.devtools.height = Some(
                        (self.browser.viewport.height - point.y - 10.)
                            .clamp(190., (self.browser.viewport.height - 140.).max(190.)),
                    );
                    self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
                }
                return task;
            }
            Stop => {
                self.pending_navigation = None;
                self.pending_native_open = false;
                if let Some(location) = self.webview.borrow().location.clone() {
                    self.address.clone_from(&location);
                    self.browser.saved.tabs[self.browser.saved.active].url = location;
                    self.address_dirty = false;
                }
                self.browser
                    .replace_tab_key(self.browser.saved.active, next_tab_key());
                self.webview.borrow_mut().loading = false;
                self.submit_browser_action(BrowserAction::Stop);
            }
            Reload => self.submit_browser_action(BrowserAction::Reload),
            CopyText(text) => task = iced::clipboard::write(text).map(|_| c(Command::Dismiss)),
            CopySelection => return self.update(Message::WebViewNativeCopy),
            Paste => {
                task = self.request_web_paste(false);
            }
            Edit(command) => self.submit_browser_action(BrowserAction::Script(format!(
                "document.execCommand('{command}')"
            ))),
            Menu(event) => {
                if matches!(event, enzui_widgets::menu_button::MenuButtonEvent::Open(_)) {
                    self.refresh_library_menu();
                    self.browser.panel = crate::browser::Panel::None;
                }
                if let Some(operation) = enzui_widgets::menu_button::focus_restore_operation(
                    &event,
                    Some(&iced::advanced::widget::Id::new("browser-menu")),
                ) {
                    task = iced::advanced::widget::operate(operation);
                }
                if let Some(id) = enzui_widgets::menu_button::apply_event(
                    &mut self.browser.menu_model,
                    &mut self.browser.menu_state,
                    &event,
                ) {
                    let command = if id.as_str() == "containers-manage" {
                        Some(Command::Container(ContainerCommand::Open))
                    } else if let Some(value) = id.as_str().strip_prefix("container-new:") {
                        value
                            .parse()
                            .ok()
                            .map(|id| Command::Container(ContainerCommand::NewTab(Some(id))))
                    } else {
                        menu_commands()
                            .into_iter()
                            .find(|(key, ..)| *key == id.as_str())
                            .map(|(_, _, _, _, command)| command)
                    };
                    if let Some(command) = command {
                        return Task::batch([task, self.browser_command(command)]);
                    }
                }
                return task;
            }
            Context(event) => {
                let (choice, focus) = self.browser.context.update(&event);
                if let Some((_, command)) = choice {
                    return Task::batch([focus, self.browser_command(command)]);
                }
                return focus;
            }
            TabContext(index, point) => {
                let items = tab_context_items(&self.browser, index, self.look().palette.is_dark());
                self.open_context(index, point, items);
            }
            AssignGroup(index, group) => {
                self.browser.saved.tabs[index].group = Some(group);
                self.browser.saved.tabs[index].pinned = false;
            }
            GroupContext(group, point) => {
                if group < self.browser.saved.groups.len() {
                    use enzui_widgets::context_menu_host::ContextMenuItem as I;
                    self.open_context(
                        self.browser.saved.active,
                        point,
                        vec![
                            I::command(
                                Panel(crate::browser::Panel::Group(group)),
                                "Tab group settings",
                            ),
                            I::command(RemoveGroup(group), "Ungroup"),
                            I::command(CloseGroup(group), "Close group"),
                            I::separator(),
                            I::command(New, "New tab"),
                            I::command(NewGroup, "New group"),
                        ],
                    );
                }
            }
            ChromeContext(point) => {
                // A website answers a right-click in it itself: with the
                // page's menu here, or with a menu of the site's own. The
                // browser's menu is for the bars and its own pages.
                if self.over_website(point) {
                    return Task::none();
                }
                let items = chrome_context_items(
                    &self.browser.saved.containers,
                    self.look().palette.is_dark(),
                );
                self.open_context(self.browser.saved.active, point, items);
            }
            AnswerOption(index) => {
                if let Some(options) = self.browser.options.take() {
                    self.submit_browser_action(BrowserAction::Option(options.id, Some(index)));
                }
                self.browser.prompt_tab = None;
                self.browser.panel = crate::browser::Panel::None;
            }
            PromptText(text) => self.browser.prompt = text,
            AnswerDialog(accept) => {
                if let Some(dialog) = self.browser.dialog.take() {
                    if dialog.kind == enzui_webkit::page::ScriptDialogKind::BeforeUnload {
                        task = self.leave_answered(self.browser.prompt_tab, accept);
                    }
                    let answer = if !accept {
                        enzui_webkit::page::ScriptDialogAnswer::Dismiss
                    } else if matches!(
                        dialog.kind,
                        enzui_webkit::page::ScriptDialogKind::Prompt { .. }
                    ) {
                        enzui_webkit::page::ScriptDialogAnswer::Text(self.browser.prompt.clone())
                    } else {
                        enzui_webkit::page::ScriptDialogAnswer::Accept
                    };
                    self.submit_browser_action(BrowserAction::Dialog(dialog.id, answer));
                }
                self.browser.prompt_tab = None;
                self.browser.panel = crate::browser::Panel::None;
            }
            CloseActive => return self.browser_command(AskClose(self.browser.saved.active)),
            StopDownloads => return self.stop_downloads(),
            AskClose(index) => return self.ask_close_tab(index),
            CloseUnanswered => return self.close_unanswered(),
            Cycle(back) => {
                let n = self.browser.saved.tabs.len();
                let i = (self.browser.saved.active + if back { n - 1 } else { 1 }) % n;
                self.select_tab(i);
            }
            ToggleTabs => self.browser.tabs_open = !self.browser.tabs_open,
            Immersive(command) => return self.immersive_command(command),
            DropTabs(request) => self.apply_tab_drop(request),
            DropVisibleTabs(request, keys) => self.visible_tab_drop(request, &keys),
            TopTabsMenu => {
                use enzui_widgets::context_menu_host::ContextMenuItem as I;
                let items = self
                    .browser
                    .saved
                    .tabs
                    .iter()
                    .enumerate()
                    .map(|(i, tab)| {
                        let label = tab.group.map_or_else(
                            || tab.title.clone(),
                            |g| format!("{} · {}", self.browser.saved.groups[g].name, tab.title),
                        );
                        I::command(Select(i), label).icon("globe")
                    })
                    .collect();
                self.open_context(
                    self.browser.saved.active,
                    iced::Point::new(self.browser.viewport.width - 76., 86.),
                    items,
                );
            }
            BookmarkSearch(query) => {
                self.browser.bookmark_query = query;
                self.browser.bookmarks_limit = 200;
            }
            BookmarkMore => {
                self.browser.bookmarks_limit = self.browser.bookmarks_limit.saturating_add(200);
            }
            RemoveBookmark(url) => {
                self.browser.saved.bookmarks.retain(|t| t.url != url);
                self.browser.saved.file_bookmark(url, Vec::new());
            }
            Navigate(url) => {
                self.browser.address_suggestions_open = false;
                self.browser.address_suggestion_highlight = None;
                self.grant_chosen_local(&self.browser.saved.search.resolve(&url));
                self.address = url;
                return self.update(Message::BrowserGo);
            }
            StartGo => {
                if let Some(url) = self.selected_new_tab_target() {
                    self.browser.suggestion_highlight = None;
                    return self.browser_command(Navigate(url));
                }
            }
            Startup(index) => {
                self.browser.saved.startup = match index {
                    1 => crate::startup::Mode::Empty,
                    2 => crate::startup::Mode::Page,
                    _ => crate::startup::Mode::Restore,
                }
            }
            StartupPage(value) => self.browser.saved.startup_page = value,
            QuestionFocus(back) => {
                use enzui_widgets::modal_host::{ModalHostEvent, scoped_focus_operation};
                if self.browser.panel == crate::browser::Panel::PermissionQuestion
                    && let Some(op) = scoped_focus_operation(
                        if back {
                            ModalHostEvent::FocusPrevious
                        } else {
                            ModalHostEvent::FocusNext
                        },
                        iced::advanced::widget::Id::new(permissions::QUESTION),
                    )
                {
                    task = iced::advanced::widget::operate(op);
                }
            }
            Modal(event) => {
                if let Some(op) = enzui_widgets::modal_host::scoped_focus_operation(
                    event,
                    iced::advanced::widget::Id::new("browser-modal"),
                ) {
                    task = iced::advanced::widget::operate(op);
                } else {
                    return self.browser_command(Dismiss);
                }
            }
            New => {
                self.browser.address_suggestions_open = false;
                self.browser.address_suggestion_highlight = None;
                self.browser.new_tab_container =
                    self.browser.saved.tabs[self.browser.saved.active].container;
                self.browser.tabs_open = false;
                self.browser.panel = crate::browser::Panel::New;
                self.browser.query.clear();
                self.browser.suggestion_highlight = None;
                self.browser.container_menu_state = enzui_core::menu_model::MenuState::closed();
                self.browser.container_menu_model = containers::container_menu_model(
                    &self.browser.saved.containers,
                    self.browser.new_tab_container,
                    self.look().palette.is_dark(),
                );
                task = focus("new-address");
            }
            Escape => {
                if let Some(task) = self.escape_extension_sheet() {
                    return task;
                }
                if self.browser.date.take().is_some() {
                    self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
                    return Task::none();
                }
                self.address_preparation_until = None;
                if self.browser.address_suggestions_open {
                    return self.browser_command(AddressSuggestionsDismiss);
                }
                if self.browser.start_suggestions_open
                    && self.browser.panel == crate::browser::Panel::None
                {
                    self.browser.start_suggestions_open = false;
                    self.browser.suggestion_highlight = None;
                    return focus("start-search");
                }
                if self.browser.library.is_some()
                    && self.browser.panel == crate::browser::Panel::None
                {
                    if self.browser.library == Some(InternalPage::Containers)
                        && self.browser.container_editor_open
                        && self.browser.container_edit.is_none()
                    {
                        return self.container_command(ContainerCommand::Back);
                    }
                    self.close_library();
                    self.resume_selected_document();
                    return Task::none();
                }
                if self.browser.input.anchor.take().is_some() {
                    self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
                    return Task::none();
                }
                if self.browser.devtools.inspector.picking {
                    self.cancel_inspector_picker();
                    return Task::none();
                }
                if self.browser.panel == crate::browser::Panel::None
                    && let Some(task) = self.fullscreen_escape()
                {
                    return task;
                }
                if self.browser.panel == crate::browser::Panel::None
                    && self.webview.borrow().loading
                {
                    return self.browser_command(Stop);
                }
                return self.browser_command(Dismiss);
            }
            AddressSuggestionsDismiss => {
                self.browser.address_suggestions_open = false;
                self.browser.address_suggestion_highlight = None;
            }
            Dismiss => {
                self.browser.web_app_install = None;
                self.browser.web_app_removal = None;
                self.browser.extension_popup.reset();
                self.browser.date = None;
                self.address_preparation_until = None;
                if self.assistant.draft.take().is_some() || self.assistant.prompt.take().is_some() {
                    return Task::none();
                }
                if self.browser.engine_edit {
                    self.browser.engine_edit = false;
                    self.browser.engine_error.clear();
                    return Task::none();
                }
                if self.browser.panel == crate::browser::Panel::Passwords {
                    self.browser.credentials.dismiss();
                }
                if self.browser.panel == crate::browser::Panel::Passkey {
                    self.passkey_cancel();
                }
                if self.browser.panel == crate::browser::Panel::Cookies {
                    self.browser.cookies.dialog = false;
                }
                if self.browser.panel == crate::browser::Panel::CookieClear
                    && self.browser.cookies.dialog
                {
                    self.browser.panel = crate::browser::Panel::Cookies;
                    return Task::none();
                }
                if self.browser.panel == crate::browser::Panel::New {
                    self.browser.query.clear();
                    self.browser.start_suggestions_open = false;
                    self.browser.suggestion_highlight = None;
                }
                self.browser.address_suggestions_open = false;
                if self.browser.panel == crate::browser::Panel::PermissionQuestion {
                    self.put_off_question();
                }
                self.browser.tabs_open = false;
                if self.dialog_unseen() {
                    return Task::none();
                }
                if self.browser.panel == crate::browser::Panel::Script {
                    return self.browser_command(AnswerDialog(false));
                }
                if self.browser.panel == crate::browser::Panel::SignIn {
                    return self.prompt_command(PromptCommand::SignIn(false));
                }
                if self.browser.panel == crate::browser::Panel::Options
                    && let Some(options) = self.browser.options.take()
                {
                    self.browser.prompt_tab = None;
                    self.submit_browser_action(BrowserAction::Option(options.id, None));
                }
                self.browser.panel = crate::browser::Panel::None;
            }
            Query(q) => {
                self.browser.start_suggestions_open =
                    self.browser.panel != crate::browser::Panel::New;
                self.browser.query = q;
                self.browser.suggestion_highlight = None;
            }
            AddressSuggestionMove(back) => {
                let n = self.suggestions_for(&self.address).len();
                self.browser.address_suggestion_highlight =
                    pages::next_suggestion(self.browser.address_suggestion_highlight, n, back);
                if let Some(i) = self.browser.address_suggestion_highlight {
                    task = iced::widget::operation::snap_to(
                        iced::widget::Id::new("address-suggestions"),
                        iced::widget::scrollable::RelativeOffset {
                            x: 0.,
                            y: i as f32 / n.saturating_sub(1).max(1) as f32,
                        },
                        iced::widget::operation::Animation::Instant,
                    );
                }
            }
            SuggestionMove(back) => {
                self.browser.start_suggestions_open =
                    self.browser.panel != crate::browser::Panel::New;
                let n = self.new_tab_suggestions().len();
                self.browser.suggestion_highlight =
                    pages::next_suggestion(self.browser.suggestion_highlight, n, back);
                if let Some(i) = self.browser.suggestion_highlight {
                    task = iced::widget::operation::snap_to(
                        iced::widget::Id::new(
                            if self.browser.panel == crate::browser::Panel::New {
                                "new-tab-suggestions"
                            } else {
                                "start-page-suggestions"
                            },
                        ),
                        iced::widget::scrollable::RelativeOffset {
                            x: 0.,
                            y: i as f32 / n.saturating_sub(1).max(1) as f32,
                        },
                        iced::widget::operation::Animation::Instant,
                    );
                }
            }
            Submit => {
                if let Some(url) = self.selected_new_tab_target() {
                    if let Some(origin) = local::network_origin(&url) {
                        self.grant_local(self.browser.new_tab_container, origin);
                    }
                    self.new_tab_in_container(url, self.browser.new_tab_container);
                    self.browser.panel = crate::browser::Panel::None;
                }
            }
            ExternalVisit(url) => {
                let url = self.browser.saved.search.resolve(&url);
                if self.welcome.is_some() {
                    self.open_launch_urls(vec![url]);
                    return Task::none();
                }
                self.delegated_new_tab(url, None);
            }
            FilesDropped(drop) => {
                let private = self.browser.private;
                let active_urls = self.browser.local_copy_urls();
                let root = crate::local_copies::root();
                let guard = (!private).then(|| {
                    std::sync::Arc::new(crate::local_copies::protect_batch(&root, drop.paths()))
                });
                return Task::perform(
                    async move {
                        let prepared = tokio::task::spawn_blocking(move || {
                            let mut result = prepare_dropped_files(
                                drop.paths(),
                                drop.is_temporary(),
                                private,
                                &root,
                                &active_urls,
                                crate::local_copies::MAX_TOTAL_BYTES,
                            );
                            if !result.uris.is_empty() {
                                drop.finish();
                            }
                            result._guard = guard;
                            result
                        })
                        .await;
                        prepared.unwrap_or(DroppedFilesBatch {
                            uris: Vec::new(),
                            total: 0,
                            no_copy_warning: false,
                            no_space_refused: 0,
                            too_large_refused: 0,
                            _guard: None,
                        })
                    },
                    |prepared| Message::Chrome(Command::DroppedFilesPrepared(prepared)),
                );
            }
            DroppedFilesPrepared(prepared) => {
                self.apply_dropped_files(prepared);
            }
            ExternalVisitIn(url, container) => {
                let url = self.browser.saved.search.resolve(&url);
                self.delegated_new_tab(url, container);
            }
            Visit(url) => {
                if self.browser.panel == crate::browser::Panel::New {
                    self.new_tab_in_container(url, self.browser.new_tab_container);
                } else {
                    self.new_tab(url);
                }
                self.browser.panel = crate::browser::Panel::None;
            }
            Select(i) => self.select_tab(i),
            Close(i) => {
                if i < self.browser.saved.tabs.len() {
                    if self.browser.saved.tabs[i].pinned {
                        return task;
                    }
                    self.browser
                        .desktop_notifications
                        .tab_closed(self.browser.saved.tabs[i].key);
                    self.browser
                        .sharing
                        .tab_closed(self.browser.saved.tabs[i].key);
                    if self
                        .browser
                        .pdf_prefetch
                        .as_ref()
                        .is_some_and(|(key, _)| *key == self.browser.saved.tabs[i].key)
                    {
                        self.browser.pdf_prefetch = None;
                    }
                    self.browser
                        .pdf_requests
                        .remove(&self.browser.saved.tabs[i].key);
                    self.browser.input.anchor = None;
                    self.browser.forget_sound(self.browser.saved.tabs[i].key);
                    if self.browser.saved.tabs.len() == 1 {
                        if self.browser.saved.tabs[i].page_copy.take().is_none() {
                            self.browser
                                .remember_closed(self.browser.saved.tabs[i].clone());
                        }
                        self.address.clear();
                        self.browser.query.clear();
                        self.pending_navigation = None;
                        self.pending_native_open = false;
                        self.browser.replace_tab_key(i, next_tab_key());
                        self.pending_pdf = None;
                        self.browser.saved.tabs[i].url.clear();
                        self.browser.saved.tabs[i].title = "New tab".into();
                        self.browser.pdf = None;
                        self.browser.saved.tabs[i].favicon = None;
                        self.browser.saved.tabs[i].group = None;
                        let old = std::mem::replace(
                            &mut self.webview,
                            RefCell::new(WebViewService::new()),
                        );
                        self.retain_download_host(old);
                    } else {
                        if i == self.browser.saved.active {
                            self.select_tab(if i == 0 { 1 } else { i - 1 });
                        }
                        let tab = self.browser.saved.tabs.remove(i);
                        crate::page_ids::forget(tab.key);
                        if self.browser.web_app.is_none() && tab.page_copy.is_none() {
                            self.browser.remember_closed(tab);
                        }
                        if let Some(old) = self.browser.sleeping.remove(i) {
                            self.retain_download_host(old.host);
                        }
                        if self.browser.saved.active > i {
                            self.browser.saved.active -= 1;
                        }
                    }
                    self.sync_local_origins();
                }
                self.browser.panel = crate::browser::Panel::None;
            }
            Pin(i) => {
                if let Some(t) = self.browser.saved.tabs.get_mut(i) {
                    t.pinned = !t.pinned;
                    if t.pinned {
                        t.group = None;
                    }
                }
                self.browser.panel = crate::browser::Panel::None;
            }
            Layout(l) => self.browser.saved.layout = l,
            Right(r) => self.browser.saved.right = r,
            Panel(crate::browser::Panel::Passwords) => {
                return self.credential_command(CredentialCommand::OpenSite);
            }
            Panel(p) => {
                if p == crate::browser::Panel::Extensions
                    && (self.browser.private || self.popup_window)
                {
                    return Task::none();
                }
                if p == crate::browser::Panel::Extensions
                    || self.browser.panel == crate::browser::Panel::Extensions
                {
                    self.browser.extension_popup.reset();
                }
                if self.browser.panel == crate::browser::Panel::Passwords {
                    self.browser.credentials.dismiss();
                }
                if self.browser.panel == crate::browser::Panel::Passkey {
                    self.passkey_cancel();
                }
                self.browser.address_suggestions_open = false;
                self.browser.address_suggestion_highlight = None;
                self.browser.tabs_open = false;
                if let Some(page) = match p {
                    crate::browser::Panel::Settings => Some(InternalPage::Settings),
                    crate::browser::Panel::Bookmarks => Some(InternalPage::Bookmarks),
                    crate::browser::Panel::History => Some(InternalPage::History),
                    _ => None,
                } {
                    if page == InternalPage::History {
                        self.refresh_history();
                    }
                    self.open_internal_page(page);
                    return task;
                }
                self.browser.panel = if self.browser.panel == p && p != crate::browser::Panel::Find
                {
                    crate::browser::Panel::None
                } else {
                    p
                };
                if self.browser.panel == crate::browser::Panel::Theme {
                    self.appearance_open();
                }
                if self.browser.panel != crate::browser::Panel::None {
                    self.suspend_webpage_keyboard();
                    task = iced::advanced::widget::operate(
                        iced::advanced::widget::operation::focusable::unfocus(),
                    );
                }
                if self.browser.panel == crate::browser::Panel::Extensions {
                    task = focus("extension-search");
                }
                if self.browser.panel == crate::browser::Panel::Find {
                    task = focus_and_select("page-find");
                }
                if self.browser.panel == crate::browser::Panel::Theme {
                    task = Task::batch([task, self.appearance_corners()]);
                }
            }
            Bookmark => {
                let tab = self.browser.saved.tabs[self.browser.saved.active].clone();
                if !tab.url.is_empty() {
                    return self.bookmark_command(BookmarkCommand::Edit(tab.url));
                }
            }
            NewWindow | NewPrivateWindow => {
                self.new_window = Some((matches!(cmd, NewPrivateWindow), None, None));
                self.browser.panel = crate::browser::Panel::None;
            }
            Minimize => {
                task = if let Some(id) = self.window_id {
                    iced::window::minimize(id, true)
                } else {
                    iced::window::latest().and_then(|id| iced::window::minimize(id, true))
                }
            }
            Maximize => {
                task = if let Some(id) = self.window_id {
                    iced::window::toggle_maximize(id)
                } else {
                    iced::window::latest().and_then(iced::window::toggle_maximize)
                }
            }
            Exit | CloseWindow => {
                self.browser.save();
                task = iced::exit();
            }
            Find(q) => {
                self.browser.find = q;
                self.start_find();
            }
            StopSharing(tab) => self.stop_sharing(tab),
            SharingHovered(hovered) => self.sharing_hovered(hovered),
            FindCase => {
                self.browser.find_case = !self.browser.find_case;
                self.start_find();
            }
            FindNext(back) => {
                if !self.browser.find_active && !self.browser.find.is_empty() {
                    self.browser.panel = crate::browser::Panel::Find;
                    self.start_find();
                    task = focus("page-find");
                } else {
                    if let (Some(total), Some(index)) =
                        (self.browser.find_total, self.browser.find_index)
                        && total > 1
                    {
                        let next = if back {
                            if index <= 1 { total } else { index - 1 }
                        } else if index >= total {
                            1
                        } else {
                            index + 1
                        };
                        self.browser.find_index = Some(next);
                        self.browser.find_status = format_find_status(Some(total), Some(next));
                    }
                    self.submit_browser_action(BrowserAction::FindNext(back));
                }
            }
            Zoom(delta) => {
                self.browser.input.anchor = None;
                if self.browser.pdf.is_some() {
                    return self.pdf_command(crate::browser_pdf::PdfCommand::Zoom(delta));
                }
                let percent = if delta == 0 {
                    100
                } else {
                    (self.browser.zoom + delta).clamp(25, 300)
                };
                return self.apply_page_zoom(percent);
            }
            GroupDrop(request, target) => {
                self.group_tab_drop(request, target);
            }
            NewGroup => {
                let g = self.browser.saved.groups.len();
                self.browser.saved.groups.push(crate::browser::Group {
                    name: "New group".into(),
                    color: g % 8,
                });
                self.browser.normalize_tab_order();
                self.browser.panel = crate::browser::Panel::Group(g);
                task = focus_and_select("group-name");
            }
            Group(i) => {
                let mut order = self.browser.strip_order();
                let tab = &self.browser.saved.tabs[i];
                let anchor = TabStripEntry::Tab(tab.key);
                let at = order
                    .iter()
                    .position(|e| *e == anchor)
                    .or_else(|| {
                        tab.group.and_then(|g| {
                            order
                                .iter()
                                .position(|e| *e == TabStripEntry::Group(g))
                                .map(|i| i + 1)
                        })
                    })
                    .unwrap_or(order.len());
                order.retain(|e| *e != anchor);
                self.browser.saved.groups.push(crate::browser::Group {
                    name: "New group".into(),
                    color: 0,
                });
                let g = self.browser.saved.groups.len() - 1;
                self.browser.saved.tabs[i].group = Some(g);
                self.browser.saved.tabs[i].pinned = false;
                order.insert(at.min(order.len()), TabStripEntry::Group(g));
                self.browser.saved.tab_order = order;
                self.browser.panel = crate::browser::Panel::Group(g);
                task = focus_and_select("group-name");
            }
            GroupName(name) => {
                if let crate::browser::Panel::Group(g) = self.browser.panel {
                    self.browser.saved.groups[g].name = name;
                }
            }
            GroupColor(color) => {
                if let crate::browser::Panel::Group(g) = self.browser.panel {
                    self.browser.saved.groups[g].color = color % 8;
                }
            }
            RemoveGroup(g) => {
                self.browser.remove_group(g);
                self.browser.panel = crate::browser::Panel::None;
            }
            CloseGroup(g) => {
                if g < self.browser.saved.groups.len() {
                    self.browser.panel = crate::browser::Panel::None;
                    let doomed: Vec<bool> = self
                        .browser
                        .saved
                        .tabs
                        .iter()
                        .map(|tab| !tab.pinned && tab.group == Some(g))
                        .collect();
                    let task = self.close_tabs(move |i| doomed.get(i).copied().unwrap_or(false));
                    self.browser.remove_group(g);
                    self.browser.commit_tab_order();
                    if !cfg!(test) {
                        self.browser.save();
                    }
                    return task;
                }
            }
            Ungroup(i) => {
                let mut order = self.browser.strip_order();
                if let Some(group) = self.browser.saved.tabs[i].group {
                    let at = order
                        .iter()
                        .position(|e| *e == TabStripEntry::Group(group))
                        .map_or(order.len(), |i| i + 1);
                    order.insert(at, TabStripEntry::Tab(self.browser.saved.tabs[i].key));
                }
                self.browser.saved.tab_order = order;
                self.browser.saved.tabs[i].group = None;
                self.browser.panel = crate::browser::Panel::None;
            }
            Reopen => {
                if let Some(tab) = self.browser.closed.pop() {
                    self.new_tab_in_container(tab.url, tab.container);
                }
            }
            Duplicate(i) => {
                let tab = &self.browser.saved.tabs[i];
                let container = tab.container;
                let url = tab.url.clone();
                let copy = tab.page_copy.clone();
                if let Some(copy) = copy {
                    self.new_tab_in_container(url, copy.container);
                    self.browser.saved.tabs[self.browser.saved.active].page_copy = Some(copy);
                } else {
                    self.new_tab_in_container(url, container);
                }
                self.browser.panel = crate::browser::Panel::None;
            }
            CopyUrl => {
                if let Some(page) = self.browser.library {
                    return iced::clipboard::write(page.url().to_owned())
                        .map(|_| c(Command::MaintenancePoll));
                }
                task = iced::clipboard::write(
                    self.effective_privacy(self.browser.saved.active)
                        .clean_url(&self.browser.saved.tabs[self.browser.saved.active].url),
                )
                .map(|_| c(Command::Dismiss));
            }
            Print => return self.print_command(PrintCommand::Open),
            OpenPdf => {
                self.browser.panel = crate::browser::Panel::None;
                let _ = self.browser.chooser.start(
                    (u64::MAX, enzui_webkit::page::PageRequestId::new(0)),
                    enzui_core::portal::backend::PortalOperation::OpenFile,
                    enzui_core::portal::chooser::ChooserOptions::new()
                        .title("Open PDF")
                        .filter(
                            enzui_core::portal::chooser::FileFilter::new("PDF documents")
                                .glob("*.pdf")
                                .glob("*.PDF"),
                        )
                        .current_folder(if std::env::var_os("ENZIM_QA").is_some() {
                            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                                .join("tests/fixtures")
                        } else {
                            std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                                .join("Downloads")
                        }),
                );
            }
            PdfOpen(path) => {
                self.close_library();
                if !self.browser.saved.tabs[self.browser.saved.active]
                    .url
                    .is_empty()
                    || self.browser.pdf.is_some()
                {
                    self.new_tab(String::new());
                }
                return self.open_pdf(path, None);
            }
            PdfReady(key, result) => match result {
                Ok(page) => {
                    if self.browser.saved.tabs[self.browser.saved.active].key == key {
                        self.browser.saved.tabs[self.browser.saved.active].title = page
                            .path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        self.browser.pdf = Some(page);
                    } else if let Some(i) =
                        self.browser.saved.tabs.iter().position(|t| t.key == key)
                        && let Some(tab) = self.browser.sleeping[i].as_mut()
                    {
                        tab.pdf = Some(page);
                    }
                }
                Err(error) => self.browser.toasts.error("pdf", format!("PDF: {error}")),
            },
            PdfClose => {
                self.browser.pdf_prefetch = None;
                self.browser.pdf_external_error = None;
                self.browser
                    .pdf_requests
                    .remove(&self.browser.saved.tabs[self.browser.saved.active].key);
                self.browser.input.anchor = None;
                self.browser.pdf = None;
                if let Some(page) =
                    InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                {
                    self.browser.saved.tabs[self.browser.saved.active].title = page.title().into();
                }
            }
            HistoryFilter(query) => {
                self.browser.history_filter = query;
                self.browser.history_page = 0;
                self.refresh_history();
            }
            HistoryRange(range) => {
                self.browser.history_range = range;
                self.browser.history_page = 0;
                self.refresh_history();
            }
            HistoryPage(step) => {
                self.browser.history_page = self
                    .browser
                    .history_page
                    .saturating_add_signed(step as isize)
                    .min(self.browser.history_total.saturating_sub(1) / 100);
                self.refresh_history();
            }
            HistoryDelete(id) => {
                if let Err(e) = self.browser.history_store.delete(id) {
                    self.browser.toasts.error("history", e);
                }
                self.refresh_history();
            }
            HistoryClearRequest => {
                self.browser.history_cleanup = Some((
                    self.browser.history_filter.clone(),
                    self.browser
                        .history_range
                        .start(chrono::Utc::now().timestamp_millis()),
                    self.browser.history_total,
                ));
                self.browser.panel = crate::browser::Panel::HistoryClear;
            }
            HistoryClearConfirm => {
                if let Some((filter, start, _)) = self.browser.history_cleanup.take() {
                    match self.browser.history_store.clear(&filter, start) {
                        // Icons are kept by site, not visit, so a cleared visit's site icon goes too.
                        Ok(n) => {
                            self.clear_site_icons();
                            self.browser.toasts.done(format!("Removed {n} visits"));
                        }
                        Err(e) => self.browser.toasts.error("history", e),
                    }
                }
                self.browser.panel = crate::browser::Panel::None;
                self.refresh_history();
            }
            SearchSuggestionsEnabled(value) => self.browser.saved.search.suggestions = value,
            SearchSuggestionsReady(generation, results) => {
                let selecting = self.browser.address_suggestion_highlight.is_some()
                    || self.browser.suggestion_highlight.is_some();
                self.browser
                    .remote_search
                    .accept(generation, results, selecting);
                return Task::none();
            }
            SelectEngine(index) => {
                if let Some(engine) = self.browser.saved.search.engines().get(index) {
                    self.browser.saved.search.selected.clone_from(&engine.id);
                }
            }
            ExternalPdfs(value) => self.browser.saved.external_pdfs = value,
            MemoryMode(mode) => {
                self.browser.saved.memory_mode = mode;
                crate::webview_native::set_memory_mode(mode);
            }
            EngineName(name) => self.browser.engine_name = name,
            EngineTemplate(template) => self.browser.engine_template = template,
            ToggleEngineEditor => {
                self.browser.engine_edit = !self.browser.engine_edit;
                self.browser.engine_error.clear();
                if self.browser.engine_edit {
                    task = focus("engine-name");
                }
            }
            AddEngine => match self
                .browser
                .saved
                .search
                .add_custom(&self.browser.engine_name, &self.browser.engine_template)
            {
                Ok(()) => {
                    self.browser.engine_name.clear();
                    self.browser.engine_template.clear();
                    self.browser.toasts.done("Search engine added");
                    self.browser.engine_edit = false;
                    self.browser.engine_error.clear();
                }
                Err(e) => self.browser.engine_error = e,
            },
            RemoveEngine(id) => {
                self.browser.saved.search.custom.retain(|e| e.id != id);
                if self.browser.saved.search.selected == id {
                    self.browser.saved.search.selected = "duckduckgo".into();
                }
            }
        }
        if order_changed {
            self.browser.commit_tab_order();
        }
        if !cfg!(test) {
            self.browser.save();
        }
        task
    }
    fn open_context(
        &mut self,
        index: usize,
        point: iced::Point,
        items: Vec<enzui_widgets::context_menu_host::ContextMenuItem<Command>>,
    ) {
        self.browser.context.open(
            index,
            enzui_core::context_menu::InvocationKind::Pointer(enzui_core::context_menu::Point {
                x: point.x,
                y: point.y,
            }),
            items.into_iter().map(decorate_context).collect(),
        );
    }
    pub(crate) fn open_external_urls(&mut self, urls: Vec<String>) -> Task<Message> {
        if self.welcome.is_some() {
            self.open_launch_urls(urls);
            return Task::none();
        }
        let Some((last, background)) = urls.split_last() else {
            return Task::none();
        };
        // A desktop URI list must not open and immediately retire native pages.
        // Background operands load when selected, just like restored session tabs.
        for url in background {
            let url = self.browser.saved.search.resolve(url);
            self.browser.saved.tabs.push(TabInfo {
                local_documents: Vec::new(),
                key: next_tab_key(),
                favicon: None,
                page_copy: None,
                title: site_name(&url),
                url,
                pinned: false,
                group: None,
                container: None,
            });
            self.browser.sleeping.push(None);
        }
        self.browser_command(Command::ExternalVisit(last.clone()))
    }

    fn new_tab(&mut self, url: String) {
        let container = self.browser.saved.tabs[self.browser.saved.active].container;
        self.new_tab_in_container(url, container);
    }
    fn new_tab_in_container(&mut self, url: String, container: Option<u64>) {
        if self.opens_outside(&url) {
            return;
        }
        if !self.browser.private {
            // Of several files opened at once, only the last loads now.
            crate::app::keep_lent_document(&url, self.browser.local_copy_urls());
        }
        let i = self.browser.saved.tabs.len();
        let key = next_tab_key();
        self.browser.mark_tab_entrance(key);
        self.browser.saved.tabs.push(TabInfo {
            local_documents: Vec::new(),
            key,
            favicon: None,
            page_copy: None,
            title: InternalPage::from_url(&url)
                .map_or_else(|| site_name(&url), |p| p.title().to_owned()),
            url: url.clone(),
            pinned: false,
            group: None,
            container,
        });
        let prepared = if !url.is_empty() && InternalPage::from_url(&url).is_none() {
            self.take_prepared_tab(container)
        } else {
            self.discard_tab_reservation();
            None
        };
        let navigate_prepared = prepared
            .as_ref()
            .is_some_and(|host| host.borrow().native.is_some());
        self.browser
            .sleeping
            .push(prepared.map(|host| SleepingTab { host, pdf: None }));
        self.select_tab(i);
        if navigate_prepared {
            self.submit_browser_action(BrowserAction::Navigate(url));
        }
    }

    fn start_find(&mut self) {
        self.browser.find_active = !self.browser.find.is_empty();
        self.browser.find_total = None;
        self.browser.find_index = None;
        self.browser.find_status.clear();
        self.submit_browser_action(BrowserAction::Find(
            self.browser.find.clone(),
            self.browser.find_case,
        ));
    }

    fn finish_find(&mut self) {
        if !std::mem::take(&mut self.browser.find_active) {
            return;
        }
        self.browser.find_total = None;
        self.browser.find_index = None;
        self.browser.find_status.clear();
        self.submit_browser_action(BrowserAction::FindFinish);
    }

    /// Ends the search once Find is no longer on show, however it was
    /// closed. Runs after every message.
    pub(crate) fn settle_find(&mut self) {
        if self.browser.panel != Panel::Find || self.browser.library.is_some() {
            self.finish_find();
        }
    }

    /// Opens each prepared dropped file in a tab of its own; the first takes
    /// the selected tab when that is still empty. The page on show is told
    /// nothing about them.
    fn apply_dropped_files(&mut self, prepared: DroppedFilesBatch) -> bool {
        if prepared.uris.len() + prepared.no_space_refused + prepared.too_large_refused
            < prepared.total
        {
            self.browser.toasts.error(
                "dropped-files",
                crate::i18n::tr(if prepared.total == 1 {
                    "browser-dropped-file-unsupported"
                } else {
                    "browser-dropped-files-unsupported"
                }),
            );
        }
        if prepared.no_space_refused > 0 {
            self.browser.toasts.error(
                "dropped-files-no-space",
                crate::i18n::tr("browser-dropped-file-no-space"),
            );
        }
        if prepared.too_large_refused > 0 {
            self.browser.toasts.error(
                "dropped-files-too-large",
                crate::i18n::tr("browser-dropped-file-too-large"),
            );
        }
        if prepared.no_copy_warning {
            self.browser.toasts.info(
                enzui_widgets::toast::ToastTone::Warning,
                crate::i18n::tr("browser-dropped-file-no-copy"),
            );
        }
        if prepared.uris.is_empty() {
            return false;
        }
        if self.browser.panel == Panel::New {
            self.browser.panel = Panel::None;
        }
        for uri in prepared.uris {
            let empty = self.browser.library.is_none()
                && self.browser.saved.tabs[self.browser.saved.active]
                    .url
                    .is_empty();
            if empty {
                self.address_dirty = false;
                self.submit_browser_action(BrowserAction::Navigate(uri));
            } else {
                self.new_tab(uri);
            }
        }
        self.browser.save();
        true
    }

    fn select_tab(&mut self, i: usize) {
        self.browser.extension_menu.begin();
        if self.browser.saved.active != i {
            self.browser.video_tools.invalidate();
        }
        if self.browser.credentials.passkey_pending() {
            self.passkey_cancel();
        }
        self.address_preparation_until = None;
        self.browser.address_suggestions_open = false;
        self.browser.address_suggestion_highlight = None;
        self.browser.input.anchor = None;
        self.browser.input.hovered_link = None;
        self.cancel_inspector_picker();
        if i >= self.browser.saved.tabs.len() {
            return;
        }
        let was_library = self.browser.library.is_some();
        self.close_library();
        if i == self.browser.saved.active {
            if was_library {
                self.resume_selected_document();
            }
            return;
        }
        self.reset_devtools_tab();
        self.pending_navigation = None;
        self.pending_native_open = false;
        let old = self.browser.saved.active;
        self.finish_find();
        self.submit_browser_action(BrowserAction::DeveloperTools(false));
        self.webview.borrow_mut().hide_view();
        for request in self.browser.questions.drain() {
            self.submit_browser_action(BrowserAction::PermissionAnswer(request.id, false));
        }
        let next = self.browser.sleeping[i].take();
        let (host, pdf) = next.map_or_else(
            || (RefCell::new(WebViewService::new()), None),
            |t| (t.host, t.pdf),
        );
        let previous = std::mem::replace(&mut self.webview, host);
        self.browser.sleeping[old] = Some(SleepingTab {
            pdf: self.browser.pdf.take(),
            host: previous,
        });
        self.browser.pdf = pdf;
        self.browser.zoom = self.webview.borrow().zoom_percent;
        self.sync_zoom_model();
        self.browser
            .zoom_menu_state
            .close(enzui_core::menu_model::CloseCause::Escape);
        self.browser.saved.active = i;
        self.browser.tabs_open = false;
        self.browser.query.clear();
        self.browser.suggestion_highlight = None;
        self.browser.start_suggestions_open = false;
        self.webview.borrow_mut().show_view();
        self.address = self.browser.saved.tabs[i].url.clone();
        self.address_dirty = false;
        self.last_location = None;
        self.submit_browser_action(BrowserAction::DeveloperTools(self.browser.devtools.open));
        // A tab made around a window a page opened is not sent anywhere: the
        // window loads what it was opened for.
        if self.webview.borrow().native.is_none()
            && self.webview.borrow().adopt.is_none()
            && !self.address.is_empty()
            && InternalPage::from_url(&self.address).is_none()
            && self.browser.pdf.is_none()
        {
            self.submit_browser_action(BrowserAction::Navigate(self.address.clone()));
        }
    }
    pub(crate) fn sync_browser(&mut self) {
        self.sync_browser_state();
        self.sync_browser_metadata();
    }
    pub(crate) fn sync_browser_state(&mut self) {
        {
            let host = self.webview.borrow();
            if let (Some(page), Some(view)) = (&host.native, host.live_view) {
                let _ = page.browse(
                    &host.router,
                    view,
                    crate::webview_native::BrowserAction::MemoryProtected(
                        self.browser.saved.tabs[self.browser.saved.active].pinned,
                    ),
                );
            }
        }
        self.poll_maintenance();
        self.sync_downloads();
    }
    pub(crate) fn browser_events_pending(&self) -> bool {
        std::iter::once(&self.webview)
            .chain(self.browser.sleeping.iter().flatten().map(|tab| &tab.host))
            .any(|host| !host.borrow().page_events.is_empty())
    }
    pub(crate) fn sync_browser_metadata(&mut self) {
        let mut background_visits = Vec::new();
        let mut history_titles_changed = false;
        let mut notification_relays = Vec::new();
        let mut sounds = Vec::new();
        let mut captures = Vec::new();
        let mut background_closing = Vec::new();
        let mut ordinary_links = Vec::new();
        for (i, tab) in self.browser.sleeping.iter_mut().enumerate() {
            let Some(tab) = tab else { continue };
            let mut host = tab.host.borrow_mut();
            if let (Some(page), Some(view)) = (&host.native, host.live_view) {
                let _ = page.browse(
                    &host.router,
                    view,
                    crate::webview_native::BrowserAction::MemoryProtected(
                        self.browser.saved.tabs[i].pinned,
                    ),
                );
            }
            if let Some(pdf) = &tab.pdf {
                self.browser.saved.tabs[i].title = pdf
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
            } else if let Some(title) = &host.dom_report
                && title != "enzim Browser"
                && !(title.is_empty() && host.page_stopped())
            {
                self.browser.saved.tabs[i].title.clone_from(title);
            }
            if let Some(url) = &host.location
                && !url.is_empty()
                && !url.starts_with("data:")
            {
                self.browser.saved.tabs[i].url = self
                    .local_files
                    .display_uri(url)
                    .unwrap_or_else(|| url.clone());
            }
            if tab.pdf.is_none()
                && InternalPage::from_url(&self.browser.saved.tabs[i].url).is_none()
                && host.dom_report.as_deref().is_none_or(str::is_empty)
                && !host.page_stopped()
            {
                self.browser.saved.tabs[i].title = site_name(&self.browser.saved.tabs[i].url);
            }
            let current = &self.browser.saved.tabs[i];
            match self.browser.history_store.refresh_title(
                &mut host.history_visit,
                &current.url,
                &current.title,
            ) {
                Ok(changed) => history_titles_changed |= changed,
                Err(error) => self.browser.toasts.error("history", error),
            }
            let mut pending = Vec::new();
            for event in std::mem::take(&mut host.page_events) {
                use enzui_webkit::page::PageEvent;
                match event {
                    PageEvent::Load(enzui_webkit::page::LoadStage::Finished)
                        if !self.browser.private =>
                    {
                        let tab = &self.browser.saved.tabs[i];
                        if url::Url::parse(&tab.url)
                            .is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
                        {
                            background_visits.push((
                                tab.key,
                                crate::history::Visit {
                                    id: 0,
                                    url: tab.url.clone(),
                                    title: tab.title.clone(),
                                    visited_at: chrono::Utc::now().timestamp_millis(),
                                    container: tab.container,
                                },
                            ));
                        }
                    }
                    PageEvent::Notification(request) => {
                        if let Some(view) = host.live_view {
                            let target = crate::website_notifications::Target {
                                tab: self.browser.saved.tabs[i].key,
                                view,
                                profile: host.profile.clone(),
                                native_id: request.id,
                            };
                            let sender = crate::website_notifications::Sender::of(
                                self.browser.web_app.as_deref(),
                                &host,
                                &request,
                            );
                            let (relays, error) = self.browser.desktop_notifications.show(
                                target,
                                request,
                                self.browser.saved.notifications,
                                self.browser.private,
                                sender,
                            );
                            notification_relays.extend(relays);
                            if let Some(error) = error {
                                self.browser.toasts.error("notifications", error);
                            }
                        }
                    }
                    PageEvent::NotificationClosed { id } => {
                        if let Some(view) = host.live_view {
                            self.browser.desktop_notifications.native_closed(view, id);
                        }
                    }
                    PageEvent::PermissionRequested(_)
                    | PageEvent::PermissionCancelled { .. }
                    | PageEvent::ScriptDialog(_)
                    | PageEvent::Authentication(_)
                    | PageEvent::FileChooser(_)
                    | PageEvent::ColorChooser(_)
                    | PageEvent::OptionMenu(_)
                    | PageEvent::OptionMenuClosed { .. } => pending.push(event),
                    PageEvent::PlayingAudio(sounding) => {
                        sounds.push((self.browser.saved.tabs[i].key, sounding));
                    }
                    PageEvent::CapturingDisplay(capturing) => {
                        captures.push((self.browser.saved.tabs[i].key, capturing));
                    }
                    PageEvent::ScriptMessage { handler, json } if handler == "enzimBadge" => {
                        if let Some(window) = &mut self.browser.web_app {
                            window.badge_message(&host, &json);
                        }
                    }
                    PageEvent::PopupRequested {
                        url,
                        user_initiated: true,
                        ..
                    } if self.browser.web_app.is_some() => {
                        ordinary_links.push(url.as_str().to_owned());
                    }
                    PageEvent::PopupOpened { id, url, .. } => self.browser.pending_popups.push((
                        self.browser.saved.tabs[i].key,
                        id.get(),
                        url.as_str().to_owned(),
                    )),
                    PageEvent::CloseRequested => {
                        background_closing.push(self.browser.saved.tabs[i].key);
                    }
                    _ => {}
                }
            }
            host.page_events = pending;
        }
        for (key, sounding) in sounds.drain(..) {
            self.tab_sounds(key, sounding);
        }
        for url in ordinary_links {
            self.opens_outside(&url);
        }
        for key in background_closing {
            let task = self.popup_close_requested(key);
            self.pending_tasks.push(task);
        }
        if self.show_leave_question() {
            return;
        }
        // A window opened from a tab behind comes to the front like any
        // other; the tab on show is then another, and is read next time.
        if self.open_pending_popups() {
            return;
        }
        if !background_visits.is_empty() || history_titles_changed {
            for (key, visit) in background_visits {
                match self.browser.history_store.record(&visit) {
                    Ok(recorded) => {
                        if let Some(host) = self.navigation_host(key) {
                            host.borrow_mut().history_visit = Some(recorded);
                        }
                    }
                    Err(error) => self.browser.toasts.error("history", error),
                }
            }
            self.refresh_history();
        }
        self.relay_notifications(std::mem::take(&mut notification_relays));
        history_titles_changed = false;
        if InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url).is_some()
        {
            return;
        }
        let mut qa_answers = Vec::new();
        let mut service = self.webview.borrow_mut();
        let current = &mut self.browser.saved.tabs[self.browser.saved.active];
        let file_failed = service
            .navigation_error()
            .is_some_and(|error| error.starts_with(crate::desktop_files::OPEN_FAILED));
        // Keep the submitted local destination until it commits or ends.
        // Otherwise editing the bar drops its grant and the automatic
        // loopback retry replaces the edit.
        let pending_local =
            service.loading && service.host_navigation && local::names_local_network(&current.url);
        if !file_failed
            && !pending_local
            && let Some(url) = service.location.as_ref()
            && !url.is_empty()
            && !url.starts_with("data:")
        {
            if url::Url::parse(&current.url).ok().map(|u| u.origin())
                != url::Url::parse(url).ok().map(|u| u.origin())
            {
                current.favicon = None;
                current.title = site_name(url);
            }
            current.url = self
                .local_files
                .display_uri(url)
                .unwrap_or_else(|| url.clone());
        }
        if let Some(pdf) = &self.browser.pdf {
            current.title = pdf
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        } else if file_failed {
            current.title = site_name(&current.url);
            current.favicon = None;
        } else if let Some(title) = service.refusal_title(&self.address) {
            current.title = title;
        } else if let Some(title) = service.dom_report.as_ref()
            && !title.is_empty()
        {
            current.title.clone_from(title);
        } else if !service.page_stopped() {
            current.title = site_name(&current.url);
        }
        let mut save = false;
        let mut refresh_find = false;
        let mut resources = Vec::new();
        let mut console_messages = Vec::new();
        let mut credential_messages = Vec::new();
        let mut passkey_messages = Vec::new();
        let mut passkey_left = false;
        let mut popup = None;
        let mut background_requests = Vec::new();
        let mut closing_popups = Vec::new();
        let mut colors = Vec::new();
        let mut date_messages = Vec::new();
        let mut prompt_field = None;
        let mut fullscreen_changes = Vec::new();
        let mut external_link = None;
        let mut store_link = None;
        let mut web_app_offers = Vec::new();
        let events = std::mem::take(&mut service.page_events);
        for ev in events {
            use enzui_webkit::page::PageEvent;
            // A page that starts loading something else has left the
            // document whose passkey request is waiting.
            passkey_left |= matches!(ev, PageEvent::Load(enzui_webkit::page::LoadStage::Started));
            if (self.browser.library.is_some()
                && matches!(
                    ev,
                    PageEvent::PermissionRequested(_)
                        | PageEvent::PermissionCancelled { .. }
                        | PageEvent::ScriptDialog(_)
                        | PageEvent::Authentication(_)
                        | PageEvent::FileChooser(_)
                        | PageEvent::OptionMenu(_)
                        | PageEvent::OptionMenuClosed { .. }
                ))
                || prompts::waits(
                    self.browser.prompt_tab.is_some(),
                    self.browser.options.is_some(),
                    &ev,
                )
            {
                service.page_events.push(ev);
                continue;
            }
            if let Some(id) = prompts::first_field(&ev) {
                prompt_field = Some(id);
            }
            match ev {
                PageEvent::PopupRequested {
                    url,
                    user_initiated: true,
                    background: false,
                } => popup = Some(url.as_str().to_owned()),
                PageEvent::PopupRequested {
                    url,
                    user_initiated: true,
                    background: true,
                } => background_requests.push(url.as_str().to_owned()),
                PageEvent::PopupOpened { id, url, .. } => {
                    self.browser.pending_popups.push((
                        current.key,
                        id.get(),
                        url.as_str().to_owned(),
                    ));
                }
                PageEvent::CloseRequested => closing_popups.push(current.key),
                PageEvent::ColorChooser(request) => colors.push((current.key, request)),
                PageEvent::FileChooser(request) if self.browser.temporary_sign_in => {
                    self.pending_tasks.push(Task::done(c(Command::FilesChosen(
                        (current.key, request.id),
                        enzui_core::portal::PortalOutcome::Denied,
                    ))));
                }
                PageEvent::FileChooser(request) if service.live_view.is_some() => {
                    let operation = if request.multiple {
                        enzui_core::portal::backend::PortalOperation::OpenMultiple
                    } else {
                        enzui_core::portal::backend::PortalOperation::OpenFile
                    };
                    if let Err(error) = self.browser.chooser.start(
                        (current.key, request.id),
                        operation,
                        enzui_core::portal::chooser::ChooserOptions::new()
                            .title("Choose files to upload"),
                    ) {
                        self.browser
                            .toasts
                            .error("file-chooser", format!("File chooser: {error:?}"));
                    }
                }
                PageEvent::ScriptMessage { handler, json } if handler == "enzimIcon" => {
                    if let Some(icon) = self.browser.favicons.receive(&current.url, &json) {
                        current.favicon = Some(icon);
                    }
                }
                PageEvent::ScriptMessage { handler, json }
                    if handler == crate::web_apps::manifest::HANDLER =>
                {
                    web_app_offers.push(json);
                }
                PageEvent::ScriptMessage { handler, json } if handler == "enzimBadge" => {
                    if let Some(window) = &mut self.browser.web_app {
                        window.badge_message(&service, &json);
                    }
                }
                PageEvent::OptionMenu(options) => {
                    self.browser.option_highlight = prompts::list_start(&options);
                    self.browser.options = Some(options);
                    self.browser.panel = Panel::Options;
                    self.browser.prompt_tab = Some(current.key);
                }
                PageEvent::OptionMenuClosed { .. } => {
                    if self.browser.options.take().is_some() {
                        self.browser.prompt_tab = None;
                    }
                    if self.browser.panel == Panel::Options {
                        self.browser.panel = Panel::None;
                    }
                }
                PageEvent::Fullscreen(entered) => fullscreen_changes.push(entered),
                PageEvent::PlayingAudio(sounding) => sounds.push((current.key, sounding)),
                PageEvent::CapturingDisplay(capturing) => captures.push((current.key, capturing)),
                PageEvent::ScriptMessage { handler, json } if handler == "enzimDateField" => {
                    date_messages.push((current.key, json));
                }
                PageEvent::ScriptMessage { handler, json } if handler == "enzimExternalLink" => {
                    external_link = actions::external_link(&json);
                    if !self.browser.private
                        && !self.popup_window
                        && current.container.is_none()
                        && self.browser.library.is_none()
                        && !service.loading
                        && !service.mixed_content
                        && service.native_error.is_none()
                        && service.profile == enzui_webkit::web::WebProfile::shared()
                        && crate::webview_native::certificate_verified(service.tls.as_deref())
                        && service.location.as_deref() == Some(current.url.as_str())
                        && current.url.starts_with("https://")
                        && let Ok(link) = serde_json::from_str::<String>(&json)
                    {
                        store_link = crate::extensions::store::Request::parse(&link);
                    }
                }
                PageEvent::Authentication(challenge) => {
                    self.browser.sign_in = Some(prompts::SignIn::new(challenge));
                    self.browser.panel = Panel::SignIn;
                    self.browser.prompt_tab = Some(current.key);
                }
                PageEvent::ScriptDialog(dialog) => {
                    self.browser.prompt =
                        if let enzui_webkit::page::ScriptDialogKind::Prompt { default_text } =
                            &dialog.kind
                        {
                            default_text.clone()
                        } else {
                            String::new()
                        };
                    self.browser.dialog = Some(dialog);
                    self.browser.dialog_shown = None;
                    self.browser.panel = Panel::Script;
                    self.browser.prompt_tab = Some(current.key);
                }
                PageEvent::ScriptMessage { handler, json } if handler == "enzimNativeResources" => {
                    resources.push(json);
                }
                PageEvent::SecretScriptMessage { handler, json }
                    if handler == crate::credential_bridge::HANDLER =>
                {
                    credential_messages.push(json);
                }
                PageEvent::FrameSecretMessage {
                    handler,
                    frame,
                    origin,
                    top_origin,
                    main_frame,
                    json,
                } if handler == crate::credentials::passkey::HANDLER => {
                    passkey_messages.push((frame, origin, top_origin, main_frame, json));
                }
                PageEvent::ScriptMessage { handler, json } if handler == "enzimConsole" => {
                    console_messages.push(json);
                }
                PageEvent::ScriptMessage { handler, json } if handler == "enzimInspect" => {
                    if self.browser.devtools.open
                        && self.browser.devtools.inspector.picking
                        && let Ok(value) = serde_json::from_str(&json)
                    {
                        self.browser.devtools.inspector.picking = false;
                        self.browser.devtools.inspector.element = Some(value);
                    }
                }
                PageEvent::Notification(request) => {
                    if let Some(view) = service.live_view {
                        let target = crate::website_notifications::Target {
                            tab: current.key,
                            view,
                            profile: service.profile.clone(),
                            native_id: request.id,
                        };
                        let sender = crate::website_notifications::Sender::of(
                            self.browser.web_app.as_deref(),
                            &service,
                            &request,
                        );
                        let (relays, error) = self.browser.desktop_notifications.show(
                            target,
                            request,
                            self.browser.saved.notifications,
                            self.browser.private,
                            sender,
                        );
                        notification_relays.extend(relays);
                        if let Some(error) = error {
                            self.browser.toasts.error("notifications", error);
                        }
                    }
                }
                PageEvent::NotificationClosed { id } => {
                    if let Some(view) = service.live_view {
                        self.browser.desktop_notifications.native_closed(view, id);
                    }
                }
                PageEvent::PermissionRequested(request) => {
                    // Call checks answer prompts the way a person would, without
                    // driving the panel; only a QA run may.
                    let qa_answer = std::env::var_os("ENZIM_QA")
                        .and_then(|_| std::env::var("ENZIM_QA_PERMISSION_ANSWER").ok())
                        .and_then(|answer| match answer.as_str() {
                            "allow" => Some(true),
                            "block" => Some(false),
                            _ => None,
                        });
                    if let Some(allow) = qa_answer {
                        qa_answers.push(BrowserAction::PermissionAnswer(request.id, allow));
                    } else {
                        let denial = permissions::Denial::new(current.container, &request);
                        if self.browser.permission_denied.contains(&denial)
                            || self.browser.questions.quiet(&denial)
                        {
                            qa_answers.push(BrowserAction::PermissionAnswer(request.id, false));
                        } else if permissions::left_to_dialog(&request, service.focus.is_focused())
                            && permissions::vouched_for()
                        {
                            self.pending_tasks
                                .push(self.browser.questions.check_dialog(request));
                        } else {
                            self.browser.questions.push(request);
                        }
                    }
                }
                PageEvent::PermissionCancelled { id } => self.browser.questions.cancel(id),
                PageEvent::FindMatches(n) if self.browser.find_active => {
                    self.browser.find_total = n;
                    self.browser.find_index = n.and_then(|total| {
                        (total > 0).then(|| self.browser.find_index.unwrap_or(1).clamp(1, total))
                    });
                    self.browser.find_status = format_find_status(n, self.browser.find_index);
                }
                PageEvent::HoveredLink(link) => {
                    let target = link.as_ref().map(|url| url.as_str().to_owned());
                    if target != self.browser.input.hovered_link {
                        self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
                    }
                    self.browser.input.hovered_link = target;
                }
                PageEvent::FindFailed if self.browser.find_active => {
                    self.browser.find_total = Some(0);
                    self.browser.find_index = None;
                    self.browser.find_status = "No matches".into();
                }
                PageEvent::Load(enzui_webkit::page::LoadStage::Started)
                    if self.browser.panel == Panel::Extensions =>
                {
                    self.browser.extension_popup.reset();
                    self.browser.panel = Panel::None;
                }
                PageEvent::Load(enzui_webkit::page::LoadStage::Started)
                    if self.browser.panel == Panel::Find =>
                {
                    self.browser.find_status = "Searching…".into();
                }
                PageEvent::Load(enzui_webkit::page::LoadStage::Finished) => {
                    refresh_find =
                        self.browser.panel == Panel::Find && !self.browser.find.is_empty();
                    save = true;
                    if !self.browser.private
                        && url::Url::parse(&current.url)
                            .is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
                    {
                        let visit = crate::history::Visit {
                            url: current.url.clone(),
                            title: current.title.clone(),
                            visited_at: chrono::Utc::now().timestamp_millis(),
                            container: current.container,
                            id: 0,
                        };
                        match self.browser.history_store.record(&visit) {
                            Ok(recorded) => service.history_visit = Some(recorded),
                            Err(error) => self.browser.toasts.error("history", error),
                        }
                        self.browser.saved.history =
                            self.browser.history_store.query("", 0).unwrap_or_default();
                    }
                }
                PageEvent::ContextMenu(target) => {
                    // Native context clicks can bypass the popup's click-away handler.
                    if self.browser.panel == Panel::Extensions {
                        self.browser.extension_popup.reset();
                        self.browser.panel = Panel::None;
                        self.browser.chrome_revision = self.browser.chrome_revision.wrapping_add(1);
                    }
                    let mut items = page_menu::page_menu(&target, self.browser.private);
                    if self.browser.temporary_sign_in {
                        page_menu::keep_sign_in_entries(&mut items);
                    }
                    if self.browser.web_app.is_some() {
                        web_apps_ui::keep_app_entries(&mut items);
                        page_menu::drop_doubled_dividers(&mut items);
                    }
                    self.browser.extension_menu.begin();
                    if !self.browser.private
                        && !self.popup_window
                        && !target.editable
                        && current.container.is_none()
                        && self.browser.library.is_none()
                        && self.browser.pdf.is_none()
                        && current.url.len() <= 8192
                        && !service.loading
                        && !service.mixed_content
                        && service.native_error.is_none()
                        && service.is_visible()
                        && service.profile == enzui_webkit::web::WebProfile::shared()
                        && service.location.as_deref() == Some(&current.url)
                        && crate::webview_native::certificate_verified(service.tls.as_deref())
                        && self
                            .browser
                            .web_app
                            .as_ref()
                            .is_none_or(|app| app.owns_document(&service))
                        && self.browser.saved.extensions.plan().context_tools
                    {
                        use enzui_widgets::context_menu_host::ContextMenuItem;
                        let registry = &self.browser.saved.extensions;
                        let hits = registry.context_hits(&current.url, &target);
                        for (i, (owner, hit)) in hits.take(6).enumerate() {
                            if i == 0 {
                                items.push(ContextMenuItem::separator());
                            }
                            let serial = self.browser.extension_menu.add(owner, &hit);
                            items.push(ContextMenuItem::command(
                                Command::Extension(
                                    extensions_ui::ExtensionCommand::ReviewResource {
                                        revision: registry.revision().into(),
                                        document: (service.extension_epoch, service.live_view),
                                        tab: current.key,
                                        address: current.url.clone(),
                                        owner: owner.clone(),
                                        tool: hit.tool,
                                        resource: hit.resource,
                                        serial,
                                    },
                                ),
                                hit.label,
                            ));
                        }
                    }
                    if target.editable
                        && !self.popup_window
                        && !self.browser.private
                        && current.container.is_none()
                        && let Some(origin) = extensions_ui::picker_origin(
                            &self.browser.saved.extensions,
                            &service,
                            &current.url,
                        )
                        && let Some(stamp) = self
                            .browser
                            .credentials
                            .extension_login_stamp(current.key, &origin)
                    {
                        use enzui_widgets::context_menu_host::ContextMenuItem;
                        items.push(ContextMenuItem::separator());
                        items.push(ContextMenuItem::command(
                            Command::Extension(extensions_ui::ExtensionCommand::PickLogin(
                                current.key,
                                origin,
                                stamp,
                            )),
                            "Choose saved login…",
                        ));
                    }
                    self.browser.context.open(
                        self.browser.saved.active,
                        enzui_core::context_menu::InvocationKind::Pointer(
                            enzui_core::context_menu::Point {
                                x: self.browser.pointer.x,
                                y: self.browser.pointer.y,
                            },
                        ),
                        items.into_iter().map(decorate_context).collect(),
                    );
                }
                _ => {}
            }
        }
        match self.browser.history_store.refresh_title(
            &mut service.history_visit,
            &current.url,
            &current.title,
        ) {
            Ok(changed) => history_titles_changed |= changed,
            Err(error) => self.browser.toasts.error("history", error),
        }
        drop(service);
        self.relay_notifications(notification_relays);
        for answer in qa_answers {
            self.submit_browser_action(answer);
        }
        for message in credential_messages {
            self.credential_bridge_message(message);
        }
        if passkey_left && self.browser.credentials.passkey_pending() {
            self.passkey_cancel();
        }
        for (frame, origin, top_origin, main_frame, json) in passkey_messages {
            let task = self.passkey_message(
                frame,
                origin.as_str(),
                top_origin.as_str(),
                main_frame,
                &json,
            );
            self.pending_tasks.push(task);
        }
        if history_titles_changed {
            self.refresh_history();
        }
        if refresh_find {
            self.start_find();
        }
        for json in resources {
            self.native_resource_events(&json);
        }
        for json in console_messages {
            self.console_message(&json);
        }
        if let Some(url) = popup {
            self.new_tab(url);
        }
        // A link the page saw opened with the middle button (one the
        // browser had not seen hovered) opens behind, like any other.
        for url in background_requests {
            let task = self.action_command(ActionCommand::VisitBackground(url));
            self.pending_tasks.push(task);
        }
        for (tab, request) in colors {
            self.color_requested(tab, request);
        }
        for (tab, json) in date_messages {
            self.date_field_message(tab, &json);
        }
        for key in closing_popups {
            let task = self.popup_close_requested(key);
            self.pending_tasks.push(task);
        }
        self.open_pending_popups();
        for entered in fullscreen_changes {
            self.page_fullscreen(entered);
        }
        for (key, sounding) in sounds {
            self.tab_sounds(key, sounding);
        }
        for (key, capturing) in captures {
            self.tab_captures(key, capturing);
        }
        for json in web_app_offers {
            self.install_offer(&json);
        }
        self.follow_site_zoom();
        if let Some(request) = store_link {
            self.pending_tasks.push(Task::done(c(Command::Extension(
                extensions_ui::ExtensionCommand::Store(request),
            ))));
        }
        if let Some(link) = external_link {
            let task = self.action_command(ActionCommand::External(link));
            self.pending_tasks.push(task);
        }
        if let Some(id) = prompt_field {
            self.pending_tasks.push(focus_and_select(id));
        }
        self.sync_video_tools();
        if save && !cfg!(test) {
            self.browser.save();
        }
    }
}
// What the field already holds is replaced by what is typed.
fn focus_and_select(id: &'static str) -> Task<Message> {
    Task::batch([
        focus(id),
        iced::advanced::widget::operate(enzui_widgets::text_field::select_all(
            iced::advanced::widget::Id::new(id),
        )),
    ])
}
pub(crate) fn focus(id: &'static str) -> Task<Message> {
    iced::advanced::widget::operate(iced::advanced::widget::operation::focusable::focus(
        iced::advanced::widget::Id::new(id),
    ))
}
/// A tab still on a download's address with the title it was opened with (no page came): it
/// stands for the download, not for a page
pub(crate) fn download_only_tab(tab: &TabInfo, fetched: &[&str]) -> bool {
    !tab.url.is_empty()
        && fetched.contains(&tab.url.as_str())
        && (tab.title.is_empty() || tab.title == tab.url || tab.title == site_name(&tab.url))
}

pub(crate) fn site_name(url: &str) -> String {
    if let Some(path) = crate::desktop_files::file_path(url) {
        return path.file_name().map_or_else(
            || "Local document".into(),
            |name| name.to_string_lossy().into_owned(),
        );
    }
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_else(|| "New tab".into())
}
pub(crate) fn c(cmd: Command) -> Message {
    Message::Chrome(cmd)
}
fn icon<'a>(name: &str, label: &str, msg: Message) -> Element<'a, Message> {
    enzui_widgets::toolbar_icon::enz_toolbar_icon(name, msg)
        .aria_label(label)
        .tooltip(hint(name, label))
        .into_element()
}
/// Hover text for an icon button, left out where the icon is familiar.
pub(crate) fn hint<'a>(icon: &str, label: &'a str) -> &'a str {
    match icon {
        "x" | "plus" | "minus" | "check" | "copy" | "pencil" | "square-pen" | "trash-2"
        | "play" | "pause" | "refresh-cw" | "rotate-cw" | "arrow-left" | "arrow-right"
        | "chevron-up" | "chevron-down" | "chevrons-right" => "",
        _ => label,
    }
}
fn field<'a>(
    placeholder: &'a str,
    value: &'a str,
    cb: impl Fn(String) -> Message + 'a,
    id: &'static str,
) -> Element<'a, Message> {
    enzui_widgets::text_field::enz_text_field("", placeholder, value, cb)
        .id(iced::advanced::widget::Id::new(id))
        .into_element()
}
pub(crate) fn palette(theme: &iced::Theme) -> enzui_theme::Palette {
    enzui_theme::EnzTheme::palette_from_iced(theme)
        .unwrap_or_else(|| enzui_theme::EnzTheme::dark().palette)
}
pub(crate) fn ink_icon<'a>(
    name: &str,
    label: &str,
    message: Message,
    control: f32,
    glyph: f32,
) -> Element<'a, Message> {
    enzui_widgets::toolbar_icon::enz_toolbar_icon(name, message)
        .aria_label(label)
        .tooltip(hint(name, label))
        .variant(enzui_widgets::toolbar_icon::ToolbarIconVariant::InkOnly)
        .size(control, glyph)
        .into_element()
}
fn dot<'a>(color: iced::Color, size: f32) -> Element<'a, Message> {
    iced::widget::container(iced::widget::Space::new())
        .width(size)
        .height(size)
        .style(move |_| iced::widget::container::Style {
            background: Some(color.into()),
            border: iced::Border {
                radius: (size / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}
/// The size of an icon beside text, which grows with the text size.
pub(crate) fn icon_px(size: f32) -> f32 {
    enzui_theme::text_scale::effective().apply_px(size)
}
pub(crate) fn glyph<'a>(name: &str, size: f32) -> Element<'a, Message> {
    enzui_widgets::icon::enz_icon(name)
        .size(icon_px(size))
        .into_element()
}
fn action<'a>(label: impl Into<String>, name: &str, command: Command) -> Element<'a, Message> {
    enzui_widgets::button::enz_button(label.into(), c(command))
        .icon(name)
        .kind(enzui_widgets::button::ButtonKind::Quiet)
        .size(enzui_widgets::button::ButtonSize::Md)
        .into_element()
}
fn primary<'a>(label: &str, name: &str, command: Command) -> Element<'a, Message> {
    enzui_widgets::button::enz_button(label.to_owned(), c(command))
        .icon(name)
        .kind(enzui_widgets::button::ButtonKind::Accent)
        .size(enzui_widgets::button::ButtonSize::Md)
        .into_element()
}
/// A dialog's content: as tall as it is, scrolling where the window is lower.
pub(crate) fn dialog_body<'a>(
    content: impl Into<Element<'a, Message>>,
    padding: f32,
) -> Element<'a, Message> {
    scrollable(
        iced::widget::container(content)
            .width(Length::Fill)
            .padding(padding),
    )
    .width(Length::Fill)
    .height(Length::Shrink)
    .into()
}
fn section<'a>(title: &str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    enzui_widgets::preferences_group::enz_preferences_group(content)
        .title(title)
        .bordered(true)
        .into_element()
}
fn pref<'a>(
    name: impl Into<std::borrow::Cow<'a, str>>,
    symbol: &'a str,
    detail: impl Into<std::borrow::Cow<'a, str>>,
) -> Element<'a, Message> {
    enzui_widgets::preferences_row::enz_preferences_row(name)
        .icon(symbol)
        .subtitle(detail)
        .into_element()
}
fn heading<'a>(
    name: &str,
    title: impl Into<String>,
    subtitle: impl Into<String>,
) -> Element<'a, Message> {
    use iced::widget::{column, row, text};
    let subtitle = subtitle.into();
    let mut body = column![
        row![glyph(name, 17.), text(title.into()).size(ui_px(16.0))]
            .spacing(8)
            .align_y(iced::Alignment::Center)
    ]
    .spacing(6);
    if !subtitle.is_empty() {
        body =
            body.push(
                text(subtitle)
                    .size(ui_px(12.0))
                    .style(|theme| iced::widget::text::Style {
                        color: Some(palette(theme).text_muted),
                    }),
            );
    }
    body.width(Length::Fill).into()
}
fn popup_section<'a>(
    title: &str,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    iced::widget::column![
        iced::widget::text(title.to_owned()).size(ui_px(12.0)),
        iced::widget::rule::horizontal(1),
        content.into()
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}
fn popup_row_tokens() -> enzui_widgets::preferences_row::PreferencesRowTokens {
    enzui_widgets::preferences_row::PreferencesRowTokens {
        row_height: 36.,
        row_height_with_subtitle: 48.,
        padding_x: 2.,
        gap: 8.,
        wrap_vertical_padding: 6.,
        icon_size: icon_px(16.0),
        icon_slot: icon_px(18.0),
        title_size: ui_px(13.0),
        subtitle_size: ui_px(11.0),
        switch_width: 32.,
        switch_height: 18.,
        switch_thumb: 14.,
        ..Default::default()
    }
}
fn popup_info<'a>(
    title: impl Into<std::borrow::Cow<'a, str>>,
    symbol: &'a str,
    detail: impl Into<std::borrow::Cow<'a, str>>,
) -> Element<'a, Message> {
    enzui_widgets::preferences_row::enz_preferences_row(title)
        .icon(symbol)
        .subtitle(detail)
        .tokens(popup_row_tokens())
        .into_element()
}
fn menu_commands() -> Vec<(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Command,
)> {
    use Command::*;
    vec![
        ("new", "New tab", "plus", "Ctrl+T", New),
        ("window", "New window", "app-window", "Ctrl+N", NewWindow),
        (
            "private-window",
            "New private window",
            "venetian-mask",
            "Ctrl+Shift+N",
            NewPrivateWindow,
        ),
        (
            "other-profile",
            "Open other profile",
            "users-round",
            "",
            ChooseProfile,
        ),
        (
            "reopen",
            "Reopen closed tab",
            "rotate-ccw",
            "Ctrl+Shift+T",
            Reopen,
        ),
        (
            "bookmarks",
            "Bookmarks",
            "bookmark",
            "",
            Panel(crate::browser::Panel::Bookmarks),
        ),
        (
            "history",
            "History",
            "history",
            "",
            Panel(crate::browser::Panel::History),
        ),
        (
            "downloads",
            "Downloads",
            "download",
            "",
            Panel(crate::browser::Panel::Downloads),
        ),
        (
            "immersive",
            "Immersive view",
            "maximize",
            "Ctrl+Shift+E",
            Immersive(immersive::ImmersiveCommand::Toggle),
        ),
        (
            "find",
            "Find in page",
            "search",
            "Ctrl+F",
            Panel(crate::browser::Panel::Find),
        ),
        (
            "save",
            "Save page as…",
            "file-down",
            "Ctrl+S",
            Export(ExportCommand::Open),
        ),
        (
            "web-app",
            "Install as an app…",
            "monitor-down",
            "",
            WebApp(WebAppCommand::Install),
        ),
        (
            "import",
            "Import browser data…",
            "download",
            "",
            Import(ImportCommand::Open),
        ),
        (
            "passwords",
            "Passwords",
            "key-round",
            "",
            Credential(CredentialCommand::Open),
        ),
        ("print", "Print…", "printer", "Ctrl+P", Print),
        (
            "screenshot",
            "Full-page screenshot…",
            "camera",
            "",
            Export(ExportCommand::Screenshot),
        ),
        (
            "devtools",
            "Developer tools",
            "code",
            "Ctrl+Shift+I",
            Dev(DevCommand::Toggle),
        ),
        (
            "containers",
            "Containers",
            "container",
            "",
            Container(ContainerCommand::Open),
        ),
        (
            "appearance",
            "Appearance",
            "palette",
            "",
            Panel(crate::browser::Panel::Theme),
        ),
        (
            "settings",
            "Settings",
            "settings",
            "",
            Panel(crate::browser::Panel::Settings),
        ),
    ]
}
fn tab_context_items(
    browser: &Browser,
    index: usize,
    dark: bool,
) -> Vec<enzui_widgets::context_menu_host::ContextMenuItem<Command>> {
    use enzui_widgets::context_menu_host::ContextMenuItem as I;
    let tab = &browser.saved.tabs[index];
    if browser.web_app.is_some() {
        let mut items = vec![
            I::command(Command::Visit(tab.url.clone()), "Open in Browser")
                .enabled(crate::web_apps::host(&tab.url).is_some()),
        ];
        if index != 0 {
            items.push(I::command(Command::AskClose(index), "Close tab"));
        }
        return items;
    }
    let mut items = vec![
        I::command(
            Command::Pin(index),
            if tab.pinned { "Unpin tab" } else { "Pin tab" },
        ),
        I::command(Command::Duplicate(index), "Duplicate tab"),
        I::command(
            Command::Action(ActionCommand::ReloadTab(index)),
            "Reload tab",
        ),
        I::command(
            Command::Action(ActionCommand::Mute(index)),
            if browser.muted.contains(&tab.key) {
                "Unmute tab"
            } else {
                "Mute tab"
            },
        ),
        I::command(Command::CopyText(tab.url.clone()), "Copy address"),
        I::command(
            Command::Action(ActionCommand::MoveToWindow(index)),
            "Move to new window",
        )
        .enabled(browser.saved.tabs.len() > 1 && !tab.pinned),
        I::separator(),
        I::command(Command::Group(index), "New group").icon("folder-plus"),
    ];
    if let Some(group) = tab.group {
        items.push(I::command(Command::Ungroup(index), "Remove from group"));
        items.push(I::command(
            Command::Panel(Panel::Group(group)),
            "Tab group settings",
        ));
    }
    for (g, group) in browser
        .saved
        .groups
        .iter()
        .enumerate()
        .filter(|(g, _)| Some(*g) != tab.group)
    {
        items.push(I::command(
            Command::AssignGroup(index, g),
            format!("Move to {}", group.name),
        ));
    }
    let mut containers = vec![
        I::command(
            Command::Container(ContainerCommand::Reopen(tab.key, None)),
            "Default",
        )
        .icon("container"),
    ];
    containers.extend(browser.saved.containers.iter().map(|entry| {
        I::command(
            Command::Container(ContainerCommand::Reopen(tab.key, Some(entry.id))),
            entry.name.clone(),
        )
        .icon(entry.icon_name())
        .icon_tint(group_ink(entry.color, dark))
    }));
    items.extend([
        I::separator(),
        I::submenu("Open in container", containers).icon("container"),
        I::separator(),
        I::command(Command::AskClose(index), "Close tab").enabled(!tab.pinned),
        I::command(
            Command::Action(ActionCommand::CloseOthers(index)),
            "Close other tabs",
        )
        .enabled(browser.saved.tabs.len() > 1),
        I::command(
            Command::Action(ActionCommand::CloseAfter(index)),
            "Close tabs after this",
        )
        .enabled(index + 1 < browser.saved.tabs.len()),
    ]);
    items
}
fn chrome_context_items(
    containers: &[crate::profiles::Container],
    dark: bool,
) -> Vec<enzui_widgets::context_menu_host::ContextMenuItem<Command>> {
    use enzui_widgets::context_menu_host::ContextMenuItem as I;
    let mut choices = containers
        .iter()
        .map(|entry| {
            I::command(
                Command::Container(ContainerCommand::NewTab(Some(entry.id))),
                entry.name.clone(),
            )
            .icon(entry.icon_name())
            .icon_tint(group_ink(entry.color, dark))
        })
        .collect::<Vec<_>>();
    choices.push(I::separator());
    choices.push(
        I::command(
            Command::Container(ContainerCommand::Open),
            "Manage containers",
        )
        .icon("settings"),
    );
    vec![
        I::command(Command::New, "New tab"),
        I::command(Command::NewGroup, "New group").icon("folder-plus"),
        I::command(Command::NewWindow, "New window"),
        I::command(Command::NewPrivateWindow, "New private window"),
        I::separator(),
        I::submenu("Containers", choices).icon("container"),
        I::submenu(
            "Tabs location",
            vec![
                I::command(Command::Layout(Layout::Top), "Top").icon("panel-top"),
                I::command(Command::Layout(Layout::Sidebar), "Sidebar").icon("panel-left"),
                I::command(Command::Layout(Layout::Icons), "Icons").icon("panel-left-close"),
            ],
        )
        .icon("panels-top-left"),
        I::separator(),
        I::command(Command::Panel(Panel::Settings), "Settings"),
    ]
}
fn menu_model(
    containers: &[crate::profiles::Container],
    launcher_available: bool,
) -> enzui_core::menu_model::MenuModel {
    use enzui_core::menu_model::{MenuEntryModel, MenuModel};
    let mut entries = vec![];
    for (id, label, symbol, shortcut, _) in menu_commands() {
        if id == "web-app" && !launcher_available {
            continue;
        }
        if matches!(id, "bookmarks" | "find" | "settings") {
            entries.push(MenuEntryModel::separator(format!("separator-{id}")));
        }
        let mut entry = if id == "containers" {
            MenuEntryModel::submenu(id, label).icon(symbol)
        } else {
            MenuEntryModel::command(id, label).icon(symbol)
        };
        if !shortcut.is_empty() {
            entry = entry.shortcut(shortcut);
        }
        entries.push(entry);
    }
    let mut children = containers
        .iter()
        .map(|entry| {
            MenuEntryModel::command(format!("container-new:{}", entry.id), entry.name.clone())
                .icon(entry.icon_name())
        })
        .collect::<Vec<_>>();
    children.push(MenuEntryModel::separator("containers-manage-divider"));
    children
        .push(MenuEntryModel::command("containers-manage", "Manage containers").icon("settings"));
    MenuModel::new(entries).with_submenu("containers", MenuModel::new(children))
}
fn command_icon(command: &Command) -> &'static str {
    use Command::*;
    match command {
        New => "plus",
        NewWindow => "app-window",
        WebApp(_) => "monitor-down",
        NewPrivateWindow => "venetian-mask",
        Container(_) => "container",
        Reopen => "rotate-ccw",
        Action(ActionCommand::ReloadTab(_)) => "rotate-cw",
        Action(ActionCommand::Mute(_)) => "volume-x",
        Action(ActionCommand::MoveToWindow(_) | ActionCommand::OpenWindow(_, false)) => {
            "app-window"
        }
        Action(ActionCommand::OpenWindow(_, true)) => "venetian-mask",
        Action(ActionCommand::CloseOthers(_) | ActionCommand::CloseAfter(_)) => "x",
        Action(ActionCommand::Save(_)) | Export(_) => "download",
        Action(ActionCommand::SearchSelection) => "search",
        Action(ActionCommand::Cut) => "scissors",
        Action(ActionCommand::Translate) => "languages",
        Action(ActionCommand::ViewSource) => "code",
        Action(ActionCommand::Reader) => "book-open",
        Extension(extensions_ui::ExtensionCommand::ReviewResource { tool, .. }) => tool.icon(),
        Extension(extensions_ui::ExtensionCommand::PickLogin(..)) => "key-round",
        Close(_) | AskClose(_) | CloseActive => "x",
        Pin(_) => "pin",
        Duplicate(_) => "copy",
        Group(_) | AssignGroup(_, _) | NewGroup => "folder-plus",
        Ungroup(_) => "folder-minus",
        RemoveGroup(_) => "ungroup",
        CloseGroup(_) => "folder-x",
        Reload => "rotate-cw",
        Visit(_) => "external-link",
        Spelling(spelling::SpellingCommand::Fix(fix)) => match fix {
            enzui_webkit::page::SpellingFix::Guess(_) => "spell-check",
            enzui_webkit::page::SpellingFix::Learn => "book-plus",
            enzui_webkit::page::SpellingFix::Ignore => "eye-off",
        },
        CopyText(_) | CopyUrl | CopySelection => "copy",
        Paste => "clipboard-paste",
        Edit("undo") => "undo",
        Edit("redo") => "redo",
        Edit(_) => "scan-text",
        Bookmark => "bookmark",
        Layout(crate::browser::Layout::Top) => "panel-top",
        Layout(crate::browser::Layout::Sidebar) => "panel-left",
        Layout(crate::browser::Layout::Icons) => "panel-left-close",
        Panel(crate::browser::Panel::Find) => "search",
        Inspect(_) => "mouse-pointer-click",
        Panel(crate::browser::Panel::Settings | crate::browser::Panel::Group(_)) => "settings",
        Panel(crate::browser::Panel::Bookmarks) => "bookmark",
        Panel(crate::browser::Panel::History) => "history",
        Panel(crate::browser::Panel::Downloads) => "download",
        Print => "printer",
        OpenPdf => "file-text",
        _ => "circle",
    }
}
fn group_ink(index: usize, dark: bool) -> iced::Color {
    let colors = if dark {
        [
            [152, 174, 255],
            [126, 204, 162],
            [232, 171, 111],
            [217, 143, 198],
            [114, 193, 246],
            [91, 206, 193],
            [245, 143, 105],
            [172, 181, 198],
        ]
    } else {
        [
            [92, 75, 155],
            [39, 112, 72],
            [142, 85, 24],
            [145, 54, 118],
            [25, 104, 164],
            [20, 115, 104],
            [171, 72, 30],
            [85, 96, 117],
        ]
    };
    let [r, g, b] = colors[index % 8];
    iced::Color::from_rgb8(r, g, b)
}
fn decorate_context(
    mut item: enzui_widgets::context_menu_host::ContextMenuItem<Command>,
) -> enzui_widgets::context_menu_host::ContextMenuItem<Command> {
    if let enzui_widgets::context_menu_host::ContextMenuItem::Command { command, icon, .. } =
        &mut item
        && icon.is_none()
    {
        *icon = Some(command_icon(command).into());
    }
    item
}

impl App {
    fn browser_menu(&self) -> Element<'_, Message> {
        use enzui_widgets::menu_button::{MenuButtonEvent as E, dismiss_on_outside_press};
        let open = self.browser.menu_state.is_open();
        let popup = open.then(|| {
            enzui_widgets::swallow_press::SwallowPress::new(
                self.browser_menu_level(&self.browser.menu_model, true),
            )
            .into()
        });
        let trigger = enzui_widgets::toolbar_icon::enz_toolbar_icon(
            "ellipsis-vertical",
            c(Command::Menu(if open {
                E::Close(enzui_core::menu_model::CloseCause::TriggerToggle)
            } else {
                E::Open(enzui_core::menu_model::OpenCause::Pointer)
            })),
        )
        .id(iced::widget::Id::new("browser-menu"))
        .aria_label("Browser menu")
        .tooltip("")
        .expanded(open)
        .into_element();
        let anchored: Element<'_, Message> =
            enzui_widgets::anchored_overlay::anchored_overlay(trigger, popup)
                .placement(
                    enzui_widgets::menu_button::menu_placement(
                        enzui_core::placement::Side::Bottom,
                        enzui_core::placement::ambient_direction(),
                    )
                    .alignment(enzui_core::placement::Alignment::End),
                )
                .into();
        dismiss_on_outside_press(
            anchored,
            &self.browser.menu_model,
            &self.browser.menu_state,
            open,
            |event| c(Command::Menu(event)),
        )
    }
    fn browser_menu_level<'a>(
        &'a self,
        model: &'a enzui_core::menu_model::MenuModel,
        root: bool,
    ) -> Element<'a, Message> {
        use enzui_widgets::{
            menu::{EnzMenuItem, enz_menu},
            menu_button::MenuButtonEvent as E,
        };
        let mut menu = enz_menu()
            .label(if root { "Browser menu" } else { "Containers" })
            .id_prefix(if root {
                "browser-menu-row"
            } else {
                "browser-container-menu-row"
            })
            .width(ui_px(if root { 336.0 } else { 260.0 }))
            .active_maybe(model.active().cloned())
            .on_hover(|id| c(Command::Menu(E::Highlight(id))));
        for entry in model.entries() {
            if root && entry.id().as_str() == "separator-settings" {
                menu = menu.push(self.browser_zoom_row());
            }
            let event = if entry.kind() == enzui_core::menu_model::EntryKind::Submenu {
                E::SubmenuOpened(entry.id().clone())
            } else {
                E::Activated {
                    id: entry.id().clone(),
                    check: entry.check_state(),
                }
            };
            if root && entry.kind() == enzui_core::menu_model::EntryKind::Submenu {
                let trigger = enzui_widgets::menu_row::enz_menu_row(
                    entry.label().to_owned(),
                    c(Command::Menu(event)),
                )
                .icon("container")
                .submenu_indicator(true)
                .highlighted(model.active() == Some(entry.id()))
                .id(iced::widget::Id::new("browser-containers-submenu"))
                .into_element();
                let trigger = iced::widget::mouse_area(trigger)
                    .on_enter(c(Command::Menu(E::Highlight(entry.id().clone()))));
                let child = self
                    .browser
                    .menu_state
                    .open_submenu()
                    .filter(|open| *open == entry.id())
                    .and_then(|_| model.submenu(entry.id()))
                    .map(|child| {
                        enzui_widgets::swallow_press::SwallowPress::new(
                            self.browser_menu_level(child, false),
                        )
                        .into()
                    });
                let cascade: Element<'_, Message> =
                    enzui_widgets::anchored_overlay::anchored_overlay(trigger, child)
                        .placement(
                            enzui_core::placement::Placement::new(
                                enzui_core::placement::Side::Right,
                            )
                            .alignment(enzui_core::placement::Alignment::Start)
                            .direction(enzui_core::placement::ambient_direction()),
                        )
                        .into();
                menu = menu.push(cascade);
            } else {
                let mut item =
                    EnzMenuItem::from_entry(entry.clone(), Some(c(Command::Menu(event))));
                if let Some(container) = entry
                    .id()
                    .as_str()
                    .strip_prefix("container-new:")
                    .and_then(|id| id.parse::<u64>().ok())
                    .and_then(|id| self.browser.saved.containers.iter().find(|c| c.id == id))
                {
                    item =
                        item.icon_tint(group_ink(container.color, self.look().palette.is_dark()));
                }
                menu = menu.push_item(item);
            }
        }
        menu.into_element()
    }
    fn panel_body(&self, panel: Panel) -> Element<'_, Message> {
        use iced::widget::{Space, column, container, row, text};
        let mut body = column![]
            .spacing(if panel == Panel::Settings { 16 } else { 10 })
            .width(Length::Fill);
        match panel {
            Panel::Security => {
                let service = self.webview.borrow();
                let failure = service.navigation_error();
                let unverified = service.tls.is_some()
                    && !crate::webview_native::certificate_verified(service.tls.as_deref());
                let mixed = service.mixed_content;
                let secure = !service.loading
                    && service.tls.is_some()
                    && !unverified
                    && !mixed
                    && failure.is_none();
                body = body.push(heading(
                    if failure.is_some() {
                        "shield-alert"
                    } else if secure {
                        "shield-check"
                    } else if unverified {
                        "shield-alert"
                    } else {
                        "info"
                    },
                    if failure.is_some() {
                        "Connection unavailable"
                    } else if secure {
                        "Connection secured"
                    } else if unverified {
                        "Site not verified"
                    } else if mixed && service.tls.is_some() {
                        "Partly secure"
                    } else {
                        "Site information"
                    },
                    if failure.is_some() {
                        String::new()
                    } else {
                        site_name(&self.browser.saved.tabs[self.browser.saved.active].url)
                    },
                ));
                if self.popup_window && failure.is_none() {
                    body = body.push(
                        text(self.popup_site_address())
                            .size(ui_px(13.0))
                            .wrapping(iced::widget::text::Wrapping::Glyph),
                    );
                }
                if let Some(error) = failure {
                    body = body.push(text(error.to_owned()).size(ui_px(13.0)));
                } else if service.loading {
                    body = body.push(popup_info(
                        "Connecting",
                        "loader",
                        "Certificate details appear after this connection is established.",
                    ));
                } else if let Some(tls) = &service.tls {
                    body = body.push(
                        text(if unverified {
                            "The connection is encrypted, but nothing proves who is at the other end. Do not enter passwords or payment details here."
                        } else if mixed {
                            "The page itself came over an encrypted connection, but parts of it (images, scripts) did not and could have been read or changed on the way."
                        } else {
                            "Your connection to this site is encrypted."
                        })
                        .size(ui_px(13.0)),
                    );
                    let mut cert = column![].spacing(2);
                    for line in tls.lines() {
                        let (title, symbol, value) = if let Some(v) = line.strip_prefix("Subject: ")
                        {
                            ("Issued to", "badge-check", v)
                        } else if let Some(v) = line.strip_prefix("Issuer: ") {
                            ("Issued by", "building-2", v)
                        } else if unverified {
                            ("Validation", "shield-alert", line)
                        } else {
                            ("Validation", "shield-check", line)
                        };
                        cert = cert.push(popup_info(title, symbol, value.to_owned()));
                    }
                    body = body.push(popup_section("Certificate", cert));
                } else {
                    body = body.push(popup_info(
                        "No secure connection",
                        "shield-off",
                        "Certificate information is available after an HTTPS page connects.",
                    ));
                }
            }
            Panel::Passwords => {
                return container(
                    scrollable(self.credential_popup())
                        .width(Length::Fill)
                        .height(Length::Shrink),
                )
                .width(Length::Fill)
                .padding(12)
                .height(Length::Shrink.max(self.popup_max_height()))
                .into();
            }
            Panel::Permissions => {
                body = body.push(self.site_permissions_panel());
            }
            Panel::Settings => {
                if !self.browser.private
                    && (self.browser.store_request.is_some()
                        || self
                            .browser
                            .extension_review
                            .as_ref()
                            .is_some_and(|r| r.package.is_some()))
                {
                    return self.extension_settings();
                }
                use settings_search::Section as S;
                let hits = self.settings_hits();
                let searching = !self.browser.settings_search.query.trim().is_empty();
                let show = |section| self.settings_section_visible(&hits, section);
                body = body.push(self.settings_search_field());
                if searching {
                    body = body.push(self.settings_results(&hits));
                }
                if self.browser.private && !searching {
                    body = body.push(pref(
                        "Private window",
                        "venetian-mask",
                        "Settings and bookmark changes in this window are temporary.",
                    ));
                }
                let layout = self.browser.saved.layout;
                use enzui_widgets::inline_view_switcher::{
                    InlineSwitcherPage as Page, enz_inline_view_switcher,
                };
                use enzui_widgets::view_switcher::{SwitcherPolicy, SwitcherTokens};
                let segmented = SwitcherPolicy {
                    label_weight: enzui_widgets::tab_pill::TabLabelWeight::AlwaysRegular,
                    compact_fallback: false,
                    width_floors: false,
                    tokens: SwitcherTokens {
                        strip_height: 32.0,
                        tab_height: 26.0,
                        strip_radius: 10.0,
                        tab_radius: 7.0,
                        padding: 3.0,
                        tab_padding_x: 10.0,
                        label_size: 12.0,
                        tab_min_width: 0.0,
                        auto_floor: 0.0,
                        ..SwitcherTokens::PILL_STRIP
                    },
                    ..SwitcherPolicy::PILL_STRIP
                };
                let placement = enz_inline_view_switcher(
                    vec![
                        Page::new("top", "Top").with_icon("panel-top"),
                        Page::new("sidebar", "Sidebar").with_icon("panel-left"),
                        Page::new("icons", "Icons").with_icon("panel-left-close"),
                    ],
                    match layout {
                        Layout::Top => 0,
                        Layout::Sidebar => 1,
                        Layout::Icons => 2,
                    },
                    |i| {
                        c(Command::Layout(match i {
                            0 => Layout::Top,
                            1 => Layout::Sidebar,
                            _ => Layout::Icons,
                        }))
                    },
                )
                .policy(segmented)
                .stretch(true)
                .tab_id_prefix("settings-layout")
                .into_element();
                let side = enz_inline_view_switcher(
                    vec![
                        Page::new("left", "Left").with_icon("panel-left"),
                        Page::new("right", "Right").with_icon("panel-right"),
                    ],
                    usize::from(self.browser.saved.right),
                    |i| c(Command::Right(i == 1)),
                )
                .policy(segmented)
                .stretch(true)
                .tab_id_prefix("settings-side")
                .into_element();
                if show(S::Appearance) {
                    body = body.push(
                        self.settings_anchor(
                            S::Appearance,
                            section(
                                "Appearance",
                                column![
                                    self.settings_row(
                                        S::Appearance,
                                        "Tab layout",
                                        enzui_widgets::preferences_row::enz_preferences_row(
                                            "Tab layout"
                                        )
                                        .icon("panels-top-left")
                                        .control(placement)
                                        .accessory_width(ui_px(300.0))
                                        .label_min_width(ui_px(100.0))
                                        .into_element()
                                    ),
                                    self.settings_row(
                                        S::Appearance,
                                        "Sidebar position",
                                        enzui_widgets::preferences_row::enz_preferences_row(
                                            "Sidebar position"
                                        )
                                        .icon("panel-left-right-dashed")
                                        .control(side)
                                        .accessory_width(ui_px(190.0))
                                        .into_element()
                                    ),
                                    settings_divider(),
                                    self.settings_row(
                                        S::Appearance,
                                        "Colors, frame and sizes",
                                        enzui_widgets::preferences_row::enz_preferences_row(
                                            "Colors, frame and sizes"
                                        )
                                        .icon("palette")
                                        .subtitle(
                                            "Follow your system theme until you change them here."
                                        )
                                        .action("Customize…", c(Command::Panel(Panel::Theme)))
                                        .into_element()
                                    )
                                ]
                                .spacing(4),
                            ),
                        ),
                    );
                }
                if show(S::Protection) {
                    body = body.push(
                        self.settings_anchor(S::Protection, self.shields_settings("settings")),
                    );
                }
                if show(S::Privacy) {
                    body = body.push(self.settings_anchor(S::Privacy, self.privacy_settings()));
                }
                if show(S::Notifications) {
                    body = body
                        .push(self.settings_anchor(S::Notifications, self.notification_settings()));
                }
                if show(S::Passwords) {
                    body =
                        body.push(self.settings_anchor(S::Passwords, self.credential_settings()));
                }
                if !self.browser.private && show(S::Extensions) {
                    body =
                        body.push(self.settings_anchor(S::Extensions, self.extension_settings()));
                }
                if !self.browser.private && show(S::WebApps) {
                    body = body.push(self.settings_anchor(S::WebApps, self.web_app_settings()));
                }
                if show(S::Assistant) {
                    body = body.push(
                        self.settings_anchor(S::Assistant, self.assistant_settings_section()),
                    );
                }
                if show(S::Profiles) {
                    body = body.push(self.settings_anchor(S::Profiles, section(
                    "Browser profiles",
                    self.settings_row(S::Profiles, "Browser profiles", enzui_widgets::preferences_row::enz_preferences_row(
                        crate::browser_profile::name(),
                    )
                    .icon("users-round")
                    .subtitle("Separate spaces for your tabs, passwords, history and site data.")
                    .action("Choose profile…", c(Command::ChooseProfile))
                    .into_element()),
                )));
                }
                if show(S::Import) {
                    body = body.push(
                        self.settings_anchor(
                            S::Import,
                            section(
                                "Bring your data",
                                self.settings_row(
                                    S::Import,
                                    "Import browser data",
                                    enzui_widgets::preferences_row::enz_preferences_row(
                                        "Import browser data",
                                    )
                                    .icon("download")
                                    .subtitle(
                                        "Firefox, Chrome, Zen, Brave and other compatible profiles",
                                    )
                                    .action("Import…", c(Command::Import(ImportCommand::Open)))
                                    .into_element(),
                                ),
                            ),
                        ),
                    );
                }
                if show(S::SiteData) {
                    body = body.push(
                        self.settings_anchor(
                            S::SiteData,
                            section(
                                "Website data",
                                self.settings_row(
                                    S::SiteData,
                                    "Cookies and site data",
                                    enzui_widgets::preferences_row::enz_preferences_row(
                                        "Cookies and site data",
                                    )
                                    .icon("cookie")
                                    .action("Manage", c(Command::Cookies(CookieCommand::Open)))
                                    .into_element(),
                                ),
                            ),
                        ),
                    );
                }
                if show(S::Browsing) {
                    body = body.push(self.settings_anchor(S::Browsing, section(
                    "Browsing",
                    column![
                        self.search_settings(),
                        settings_divider(),
                        self.settings_row(S::Browsing, "Middle-button autoscroll", enzui_widgets::preferences_row::enz_preferences_row("Middle-button autoscroll")
                            .icon("move-vertical")
                            .subtitle("Click the middle mouse button, then move up or down to scroll. Press Escape or click to stop.")
                            .switch(self.browser.saved.middle_autoscroll,|value|c(Command::Input(crate::browser_input::InputCommand::Enabled(value))))
                            .into_element()),
                        settings_divider(),
                        self.startup_settings(),
                        settings_divider(),
                        self.settings_row(S::Browsing, "Save downloads to", self.download_settings()),
                        settings_divider(),
                        self.settings_row(S::Browsing, "Ask where to save each download", self.download_place_settings()),
                        settings_divider(),
                        self.spelling_settings(),
                        settings_divider(),
                        self.settings_row(S::Browsing, "Bookmarks bar", enzui_widgets::preferences_row::enz_preferences_row("Bookmarks bar")
                            .icon("bookmark")
                            .subtitle("A row under the toolbar with the bookmarks kept in no folder, and the folders. Ctrl+Shift+B shows and hides it.")
                            .switch(self.browser.saved.bookmarks_bar, |_| c(Command::Bookmarks(BookmarkCommand::Bar)))
                            .into_element())
                    ]
                    .spacing(4),
                )));
                }
                if show(S::Memory) {
                    body = body.push(self.settings_anchor(
                        S::Memory,
                        section(
                            "Memory",
                            self.settings_row(S::Memory, "Background tabs", self.memory_settings()),
                        ),
                    ));
                }
                if show(S::Documents) {
                    body = body.push(self.settings_anchor(S::Documents, section(
                    "Documents & privacy",
                    column![
                        self.settings_row(S::Documents, "Preview PDFs automatically", enzui_widgets::preferences_row::enz_preferences_row(
                            "Preview PDFs automatically"
                        )
                        .icon("file-text")
                        .subtitle("When off, PDFs from websites are downloaded. Choose Open in system app to hand off a PDF.")
                        .switch(!self.browser.saved.external_pdfs, |value| c(
                            Command::ExternalPdfs(!value)
                        ))
                        .into_element()),
                        settings_divider(),
                        self.settings_row(S::Documents, "Browsing history", enzui_widgets::preferences_row::enz_preferences_row("Browsing history")
                            .icon("history")
                            .action("Manage", c(Command::Panel(Panel::History)))
                            .into_element()),
                        settings_divider(),
                        self.settings_row(S::Documents, "Open local network addresses without asking", enzui_widgets::preferences_row::enz_preferences_row("Open local network addresses without asking")
                            .icon("house-wifi")
                            .subtitle("Addresses like 192.168.1.10 or nas.local open directly when you go to them or follow a link on your network. Websites and other apps still ask.")
                            .switch(self.browser.saved.local_without_asking, |value| c(Command::LocalWithoutAsking(value)))
                            .into_element()),
                        settings_divider(),
                        self.settings_row(S::Documents, "Site permissions", enzui_widgets::preferences_row::enz_preferences_row("Site permissions")
                            .icon("shield")
                            .subtitle("See and change what each website may use.")
                            .action("Manage", c(Command::Permission(PermissionCommand::Manage)))
                            .into_element())
                    ]
                    .spacing(4),
                )));
                }
                if show(S::About) {
                    body = body.push(
                        self.settings_anchor(
                            S::About,
                            section(
                                "About",
                                crate::about::INFO
                                    .page(|link| c(Command::Navigate(link.url().to_owned()))),
                            ),
                        ),
                    );
                }
            }
            Panel::Extensions => {
                // The generic popover maps both Escape and outside presses to
                // Dismiss. Capture the key inside the overlay first so Back
                // unwinds exactly one review, while clicking outside closes.
                return enzui_widgets::anchored_overlay::dismiss_on_escape(
                    self.extensions_panel(),
                    true,
                    || c(Command::Escape),
                );
            }
            Panel::Downloads => {
                return self.downloads_panel();
            }
            Panel::WebAppContainer | Panel::WebAppExtensions => {
                body = body.push(self.web_app_panel(panel));
            }
            Panel::Shields => {
                body = body.push(self.shields_panel());
            }
            Panel::Export => return self.export_panel(),
            Panel::Find => {
                body = body
                    .push(heading(
                        "search",
                        "Find in page",
                        format!("{}% zoom", self.browser.zoom),
                    ))
                    .push(
                        enzui_widgets::search_field::enz_search_field(&self.browser.find, |s| {
                            c(Command::Find(s))
                        })
                        .id(iced::advanced::widget::Id::new("page-find"))
                        .placeholder("Search this page")
                        .responsive(false)
                        .into_element(),
                    );
                body = body.push(
                    row![
                        text(self.browser.find_status.clone()).size(ui_px(12.0)),
                        Space::new().width(Length::Fill),
                        icon("chevron-up", "Previous match", c(Command::FindNext(true))),
                        icon("chevron-down", "Next match", c(Command::FindNext(false)))
                    ]
                    .align_y(iced::Alignment::Center)
                    .spacing(8),
                );
            }
            Panel::Group(g) => {
                let group = &self.browser.saved.groups[g];
                body = body
                    .push(heading("folder", "Tab group", "Organize related pages"))
                    .push(field(
                        "Group name",
                        &group.name,
                        |s| c(Command::GroupName(s)),
                        "group-name",
                    ));
                let colors = [
                    ("Lavender", iced::Color::from_rgb8(152, 174, 255)),
                    ("Sage", iced::Color::from_rgb8(126, 204, 162)),
                    ("Amber", iced::Color::from_rgb8(232, 171, 111)),
                    ("Rose", iced::Color::from_rgb8(217, 143, 198)),
                ];
                let mut swatches = row![].spacing(8);
                for (i, (name, _)) in colors.into_iter().enumerate() {
                    let color = group_ink(i, self.look().palette.is_dark());
                    swatches = swatches.push(
                        enzui_widgets::focus_button::focus_button(
                            row![
                                enzui_widgets::icon::enz_icon(if group.color % 4 == i {
                                    "circle-check"
                                } else {
                                    "circle"
                                })
                                .size(icon_px(18.0))
                                .tint(color)
                                .into_element(),
                                text(name).size(ui_px(12.0))
                            ]
                            .spacing(6),
                            c(Command::GroupColor(i)),
                        )
                        .padding([8, 10]),
                    );
                }
                body = body.push(text("Color").size(ui_px(12.0))).push(swatches);
            }
            Panel::Options => {
                if let Some(options) = &self.browser.options {
                    for (i, item) in options.items.iter().enumerate() {
                        if item.enabled && !item.group_label {
                            body = body.push(action(
                                item.label.clone(),
                                "chevron-right",
                                Command::AnswerOption(i),
                            ));
                        } else {
                            body = body.push(text(item.label.clone()).size(ui_px(12.0)));
                        }
                    }
                }
            }
            Panel::Script => {
                if let Some(view) = self.script_dialog_view() {
                    body = body.push(view);
                }
            }
            Panel::StopDownloads => body = body.push(self.stop_downloads_view()),
            Panel::SignIn => {
                if let Some(view) = self.sign_in_view() {
                    body = body.push(view);
                }
            }
            Panel::BookmarkEdit => {
                if let Some(view) = self.bookmark_edit_view() {
                    body = body.push(view);
                }
            }
            Panel::Color => {
                if let Some(view) = self.color_view() {
                    body = body.push(view);
                }
            }
            _ => {}
        }
        if panel == Panel::Settings {
            return body.into();
        }
        container(scrollable(body).width(Length::Fill).height(Length::Shrink))
            .width(Length::Fill)
            .padding(12)
            .height(Length::Shrink.max(self.popup_max_height()))
            .into()
    }
    fn popup_max_height(&self) -> f32 {
        (self.browser.viewport.height - 100.).clamp(100., 520.)
    }
    fn pop(&self, label: &str, panel: Panel) -> Element<'_, Message> {
        if self.browser.library.is_some() && !matches!(panel, Panel::Downloads | Panel::Extensions)
        {
            return enzui_widgets::toolbar_icon::enz_toolbar_icon(
                match panel {
                    Panel::Passwords => "key-round",
                    Panel::Shields => "shield-check",
                    Panel::Permissions => "sliders-horizontal",
                    _ => "info",
                },
                c(Command::Panel(panel)),
            )
            .aria_label(label)
            .enabled(false)
            .into_element();
        }
        let open = self.browser.panel == panel;
        enzui_widgets::popover::enz_popover(
            if panel == Panel::Extensions {
                enzui_widgets::toolbar_icon::enz_toolbar_icon("puzzle", c(Command::Panel(panel)))
                    .id(iced::widget::Id::new("extensions-toolbar"))
                    .aria_label("Extensions")
                    .tooltip(if open {
                        ""
                    } else {
                        "Extensions (Ctrl+Shift+X)"
                    })
                    .active(open)
                    .expanded(open)
                    .into_element()
            } else if panel == Panel::Downloads {
                enzui_widgets::toolbar_icon::enz_toolbar_icon("download", c(Command::Panel(panel)))
                    .id(iced::widget::Id::new("downloads-toolbar"))
                    .aria_label("Downloads")
                    .tooltip(if open { "" } else { "Downloads (Ctrl+J)" })
                    .active(open)
                    .expanded(open)
                    .into_element()
            } else {
                let button_label = match panel {
                    Panel::Security => "Site information",
                    Panel::Passwords => "Passwords",
                    Panel::Shields => "Privacy",
                    Panel::Permissions => "Site permissions",
                    _ => "Browser menu",
                };
                enzui_widgets::toolbar_icon::enz_toolbar_icon(
                    match panel {
                        Panel::Security => {
                            let service = self.webview.borrow();
                            if service.loading || service.native_error.is_some() {
                                "info"
                            } else {
                                match service.tls.as_deref() {
                                    Some(tls)
                                        if !crate::webview_native::certificate_verified(Some(
                                            tls,
                                        )) =>
                                    {
                                        "shield-alert"
                                    }
                                    Some(_) if service.mixed_content => "shield-alert",
                                    Some(_) => "lock-keyhole",
                                    None => "info",
                                }
                            }
                        }
                        Panel::Passwords => "key-round",
                        Panel::Shields => "shield-check",
                        Panel::Permissions => "sliders-horizontal",
                        _ => "ellipsis-vertical",
                    },
                    c(Command::Panel(panel)),
                )
                .aria_label(button_label)
                .tooltip(if open { "" } else { button_label })
                .active(open)
                .into_element()
            },
            open.then(|| self.panel_body(panel)),
            || c(Command::Dismiss),
        )
        .width(
            (self.browser.viewport.width
                - if panel == Panel::Downloads {
                    96.0
                } else {
                    24.0
                })
            .min(ui_px(if panel == Panel::Extensions {
                336.0
            } else if matches!(
                panel,
                Panel::Security
                    | Panel::Downloads
                    | Panel::Passwords
                    | Panel::Shields
                    | Panel::Permissions
            ) {
                420.0
            } else {
                380.0
            })),
        )
        .padding(0.0)
        .alignment(if panel == Panel::Security {
            enzui_core::placement::Alignment::Start
        } else {
            enzui_core::placement::Alignment::End
        })
        .label(label)
        .scope(iced::advanced::widget::Id::from(format!(
            "browser-popover-{panel:?}"
        )))
        .into_element()
    }
    pub(crate) fn chrome_view(&self) -> Element<'_, Message> {
        use iced::widget::{column, container, row};
        // In immersive view the sidebar carries the toolbar: the address
        // field keeps only the bookmark star, and the site's tools get a
        // row of their own.
        let immersive = self.immersive();
        let control = enzui_widgets::window_controls::default_control_size();
        // The buttons of the top bar with their gaps and its padding.
        let installable = self.installable();
        let buttons = if installable { 12.0 } else { 11.0 } * control + 64.0;
        // Large text leaves no room for all of them in a narrow window: the
        // tools get a row of their own there too, and the window controls
        // stay in reach.
        let tools_apart = immersive || self.browser.viewport.width < buttons;
        let bookmark = self
            .browser
            .saved
            .bookmarks
            .iter()
            .any(|t| t.url == self.address);
        // The framework's field comes in three heights. At a height of its
        // own the address bar's body is drawn here, around the tallest field
        // that fits in it, whose own body and edges are then left unpainted.
        let bar = self.address_bar();
        let bar_height = bar.height();
        let own_body = bar_height != crate::appearance::address_field_height();
        // The field, and what its text starts further in than a large
        // field's: the body keeps the large field's inset at every height.
        let (field_size, inset) = {
            use enzui_widgets::text_field::TextFieldSize::{Lg, Md, Sm};
            let ui = enzui_theme::text_scale::ui_px;
            // How tall the framework makes a smaller field around a large
            // field's text: its own padding above and below the taller line.
            let holding =
                |height: f32, text: f32| (ui(height) + 1.3 * (ui(15.0) - ui(text))).ceil();
            if !own_body || bar_height >= ui(40.0) {
                (Lg, 0.0)
            } else if bar_height >= holding(32.0, 13.0) {
                (Md, 4.0)
            } else {
                (Sm, 6.0)
            }
        };
        let site_tools = || -> Vec<Element<'_, Message>> {
            let install = installable.then(|| {
                enzui_widgets::toolbar_icon::enz_toolbar_icon(
                    "monitor-down",
                    c(Command::WebApp(WebAppCommand::Install)),
                )
                .aria_label("Install as an app")
                .tooltip("Install as an app")
                .into_element()
            });
            let tools = vec![
                enzui_widgets::toolbar_icon::enz_toolbar_icon("copy", c(Command::CopyUrl))
                    .aria_label("Copy page URL")
                    .tooltip("")
                    .enabled(
                        self.browser.library.is_some()
                            || !self.browser.saved.tabs[self.browser.saved.active]
                                .url
                                .is_empty(),
                    )
                    .into_element(),
                if self.browser.credentials.settings.enabled {
                    self.pop("Passwords", Panel::Passwords)
                } else {
                    iced::widget::Space::new().into()
                },
                self.pop("Privacy", Panel::Shields),
                self.pop("Site permissions", Panel::Permissions),
            ];
            install.into_iter().chain(tools).collect()
        };
        let address = enzui_widgets::text_field::enz_text_field(
            "",
            "Search or enter address",
            &self.address,
            Message::BrowserAddress,
        )
        .aria_label("Search or enter address")
        .id(iced::advanced::widget::Id::new("browser-address"))
        .size(field_size)
        .radius(10.0)
        .quiet(true)
        .subtle_focus(true)
        .select_all_on_focus(true)
        .leading(self.address_identity())
        .trailing({
            let star: Element<'_, Message> = enzui_widgets::toolbar_icon::enz_toolbar_icon(
                if bookmark { "bookmark-check" } else { "star" },
                c(Command::Bookmark),
            )
            .aria_label(if bookmark {
                "Edit bookmark"
            } else {
                "Bookmark page"
            })
            .tooltip(if bookmark {
                "Edit bookmark"
            } else {
                "Bookmark page"
            })
            .enabled(
                self.browser.library.is_none()
                    && !self.browser.saved.tabs[self.browser.saved.active]
                        .url
                        .is_empty(),
            )
            .into_element();
            let trailing = row![self.address_zoom_button(), star]
                .spacing(2)
                .align_y(iced::Alignment::Center);
            if tools_apart {
                trailing
            } else {
                site_tools()
                    .into_iter()
                    .fold(trailing, iced::widget::Row::push)
            }
        })
        .on_submit(c(Command::AddressSubmit));
        // In the narrow sidebar the site-information button's own margin is
        // space enough before it.
        let address = if immersive {
            address.padding_x(4.0)
        } else {
            address
        };
        // On immersive view's glass the field lets some of it through; on
        // the solid style, as outside immersive view, it is opaque.
        let field_alpha = if immersive
            && self.browser.saved.immersive_style != immersive::ImmersiveStyle::Solid
        {
            immersive::FIELD_ALPHA
        } else {
            1.0
        };
        let address: Element<'_, Message> = if own_body {
            let look = &self.look().palette;
            let (fill, edge) = (
                look.field.scale_alpha(field_alpha),
                look.field_border_strong,
            );
            let hovered = self.address_hovered();
            let field = address
                // A large field's text, whichever field holds it.
                .text_size(15.0)
                .palette(enzui_theme::Palette {
                    field: iced::Color::TRANSPARENT,
                    field_border: iced::Color::TRANSPARENT,
                    field_border_strong: iced::Color::TRANSPARENT,
                    ..look.clone()
                })
                .into_element();
            iced::widget::mouse_area(
                container(field)
                    .height(bar_height)
                    .padding([0.0, inset])
                    .align_y(iced::Alignment::Center)
                    .style(move |_| container::Style {
                        background: Some(fill.into()),
                        border: iced::Border {
                            radius: 10.0.into(),
                            width: if hovered { 1.0 } else { 0.0 },
                            color: edge,
                        },
                        ..Default::default()
                    }),
            )
            .on_enter(c(Command::Appearance(AppearanceCommand::AddressHover(
                true,
            ))))
            .on_exit(c(Command::Appearance(AppearanceCommand::AddressHover(
                false,
            ))))
            // The body above and below the field belongs to the bar.
            .on_press(Message::BrowserFocusAddress)
            .interaction(iced::mouse::Interaction::Text)
            .into()
        } else if field_alpha < 1.0 {
            let look = &self.look().palette;
            address
                .palette(enzui_theme::Palette {
                    field: look.field.scale_alpha(field_alpha),
                    ..look.clone()
                })
                .into_element()
        } else {
            address.into_element()
        };
        // Only a bar beside the buttons is narrowed; on a row of its own, in
        // a narrow window, it keeps the row.
        // The address bar gets a row of its own once less than this is left
        // for it beside the buttons.
        let narrow = self.browser.viewport.width < buttons + 268.0;
        let share = if narrow {
            crate::appearance::ADDRESS_WIDTH.1
        } else {
            bar.width()
        };
        let choices = if self.browser.address_suggestions_open {
            self.suggestions_for(&self.address)
        } else {
            Vec::new()
        };
        let open = !choices.is_empty();
        let address = enzui_widgets::keyboard_capture::keyboard_capture_any_focus(
            address,
            move |key, modifiers| {
                open.then(|| pages::suggestion_key(key, modifiers, true))
                    .flatten()
            },
        );
        let address = enzui_widgets::popover::enz_popover(
            address,
            open.then(|| self.address_suggestions(&choices)),
            || c(Command::AddressSuggestionsDismiss),
        )
        .width(if immersive {
            // Hanging from the sidebar's field, the list reaches over the page.
            (self.browser.viewport.width - 24.0).clamp(200.0, 520.0)
        } else {
            let room = (self.browser.viewport.width
                - if self.browser.viewport.width < 720. {
                    20.
                } else {
                    240.
                })
            .max(200.);
            // Under a narrowed bar the list is narrowed with it, as far as
            // its rows stay readable.
            (room * share / crate::appearance::ADDRESS_WIDTH.1).max(room.min(420.))
        })
        .padding(6.)
        .label("Address suggestions")
        .into_element();
        let web = self.browser.library.is_none()
            && InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
                .is_none();
        let navigation = row![
            navigation_button(
                "arrow-left",
                "Back",
                Message::BrowserBack,
                self.browser.library.is_some()
                    || (web
                        && (self.webview.borrow().can_go_back
                            || self.webview.borrow().uncommitted_failure()))
            ),
            navigation_button(
                "arrow-right",
                "Forward",
                Message::BrowserForward,
                web && self.webview.borrow().can_go_forward
            ),
            enzui_widgets::toolbar_icon::enz_toolbar_icon(
                if self.webview.borrow().loading {
                    "x"
                } else {
                    "rotate-cw"
                },
                if self.webview.borrow().loading {
                    c(Command::Stop)
                } else {
                    Message::BrowserReload
                }
            )
            .aria_label(if self.webview.borrow().loading {
                "Stop loading"
            } else {
                "Reload"
            })
            .tooltip("")
            .enabled(web)
            .into_element()
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        let switcher: Element<'_, Message> = if self.effective_tab_layout().is_none() {
            enzui_widgets::popover::enz_popover(
                icon("panel-left", "Show tabs", c(Command::ToggleTabs)),
                self.browser.tabs_open.then(|| {
                    container(self.tab_strip_for(Layout::Sidebar))
                        .height((self.browser.viewport.height - 140.0).clamp(160.0, 520.0))
                        .into()
                }),
                || c(Command::ToggleTabs),
            )
            .width(232.0)
            .padding(4.0)
            .label("Tabs")
            .into_element()
        } else {
            iced::widget::Space::new().width(0).into()
        };
        let downloads: Element<'_, Message> = row![
            self.assistant_button(),
            (!self.browser.private && self.browser.viewport.width >= buttons + 448.0)
                .then(|| self.extension_pins()),
            (!self.browser.private).then(|| self.pop("Extensions", Panel::Extensions)),
            self.pop("Downloads", Panel::Downloads)
        ]
        .spacing(3)
        .align_y(iced::Alignment::Center)
        .into();
        let menu = self.browser_menu();
        let controls = enzui_widgets::window_controls::enz_window_controls(c(Command::Exit))
            .show_minimize(true, c(Command::Minimize))
            .show_maximize(true, c(Command::Maximize), false)
            .into_element();
        let mut immersive_parts = None;
        let toolbar: Element<'_, Message> = if self.browser.web_app.is_some() {
            self.web_app_bar()
        } else if self.popup_window {
            self.popup_bar()
        } else if immersive {
            immersive_parts = Some(immersive::Toolbar {
                navigation: navigation.into(),
                address,
                tools: site_tools(),
                downloads,
                menu,
                controls,
            });
            iced::widget::Space::new().into()
        } else if narrow {
            let (above, tools) = if tools_apart {
                let tools = site_tools()
                    .into_iter()
                    .fold(row![], iced::widget::Row::push)
                    .push(iced::widget::Space::new().width(Length::Fill))
                    .push(downloads)
                    .spacing(2)
                    .align_y(iced::Alignment::Center);
                (None, Some(tools))
            } else {
                (Some(downloads), None)
            };
            column![
                row![
                    switcher,
                    navigation,
                    iced::widget::Space::new().width(Length::Fill),
                    row![above, menu, controls]
                        .spacing(3)
                        .align_y(iced::Alignment::Center)
                ]
                .align_y(iced::Alignment::Center)
                .spacing(4),
                address,
                tools
            ]
            .spacing(6)
            .into()
        } else {
            // A narrowed bar stands in the middle of its room; what is left
            // free beside it is the top bar's, to drag the window by.
            let address: Element<'_, Message> = if share < crate::appearance::ADDRESS_WIDTH.1 {
                let side = Length::FillPortion((crate::appearance::ADDRESS_WIDTH.1 - share) as u16);
                row![
                    iced::widget::Space::new().width(side),
                    container(address).width(Length::FillPortion(2 * share as u16)),
                    iced::widget::Space::new().width(side),
                ]
                .padding([0, 6])
                .into()
            } else {
                container(address)
                    .width(Length::Fill)
                    .padding([0, 6])
                    .into()
            };
            let actions = row![downloads, menu, controls]
                .spacing(3)
                .align_y(iced::Alignment::Center);
            row![switcher, navigation, address, actions]
                .spacing(4)
                .align_y(iced::Alignment::Center)
                .into()
        };
        let p = &self.look().palette;
        let radius = self.window_radius();
        // In immersive view the page sits a frame's width inside the
        // window's corners; its curve follows theirs at that distance, so
        // the frame is as wide around a corner as along a side.
        let page_radius = if immersive {
            (radius - immersive::EDGE).max(0.0)
        } else {
            radius
        };
        // Where the compositor cuts the corners, the frame's paint reaches
        // under all of its curve, and only what follows the curve is rounded.
        let (corner, cut) = (self.corner_radius(), self.frame_cut());
        let metrics = self.chrome_metrics();
        let surface: Element<'_, Message> = if let Some(page) = self.browser.library {
            self.internal_page_view(page)
        } else if self.browser.pdf.is_some()
            || self
                .browser
                .pdf_requests
                .contains_key(&self.browser.saved.tabs[self.browser.saved.active].key)
        {
            self.pdf_view()
        } else if let Some(page) =
            InternalPage::from_url(&self.browser.saved.tabs[self.browser.saved.active].url)
        {
            self.internal_page_view(page)
        } else if let Some(error) = self.webview.borrow().navigation_error().map(str::to_owned) {
            self.navigation_error_view(&error)
        } else {
            let page = self.webview.borrow().live_view.map_or_else(
                || self.webview_surface(),
                |view| {
                    self.surface_input(
                        self.webview_surface(),
                        crate::browser_input::Surface::Web(view),
                    )
                },
            );
            self.load_progress_over(page)
        };
        // In fullscreen a website is shown alone, across the window.
        let bare = self.fullscreen_bare();
        let surface = self.with_sharing_lines(surface, bare);
        let page: Element<'_, Message> = if bare {
            container(surface)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(iced::Color::BLACK.into()),
                    ..Default::default()
                })
                .into()
        } else {
            let surface: Element<'_, Message> = if self.browser.panel == Panel::Find {
                column![container(surface).height(Length::Fill), self.find_bar()].into()
            } else {
                surface
            };
            let surface: Element<'_, Message> = if self.browser.devtools.open {
                column![
                    container(surface).height(Length::Fill),
                    self.devtools_panel()
                ]
                .into()
            } else {
                surface
            };
            let page_background = if self.browser.library.is_none()
                && self.browser.pdf.is_none()
                && crate::privacy::Privacy::origin(
                    &self.browser.saved.tabs[self.browser.saved.active].url,
                )
                .is_some()
                // An error is the browser's own page, in the theme's colours;
                // the colour of the page that failed is not its ground.
                && self.webview.borrow().native_error.is_none()
            {
                self.webview.borrow().page_background
            } else {
                None
            };
            let frame = enzui_widgets::surface::enz_surface(surface)
                .fill_size()
                .radius(page_radius)
                .fill(page_background.unwrap_or(p.surface))
                .border_color(p.border)
                .border_width(1.0)
                .elevation(2)
                .clip(true)
                .into_element();
            // The bar above keeps taking dropped links as text.
            let frame =
                enzui_widgets::file_drop::enz_file_drop_target_with_receipt(frame, |drop| {
                    c(Command::FilesDropped(drop))
                })
                .copy_only(true)
                .enabled(!self.popup_window)
                .into();
            let frame = self.with_assistant(frame);
            if let Some(toolbar) = immersive_parts {
                self.immersive_view(frame, toolbar, radius)
            } else {
                let top_bar: Element<'_, Message> =
                    enzui_widgets::titlebar_drag_region::titlebar_drag_region(
                        // The bar's own height is its controls and their
                        // padding, a fraction of a pixel off a whole number;
                        // only a height a theme chose is laid out as given.
                        if self.popup_window {
                            container(toolbar)
                                .padding([0, 10])
                                .height(if self.browser.web_app.is_some() {
                                    self.web_app_bar_height()
                                } else {
                                    popups::POPUP_BAR_HEIGHT
                                })
                                .align_y(iced::Alignment::Center)
                        } else if metrics.toolbar == crate::appearance::TOOLBAR.2 {
                            container(toolbar).padding([8, 10])
                        } else {
                            container(toolbar)
                                .padding([0, 10])
                                // Never lower than the address bar in it.
                                .height(self.top_bar_height())
                                .align_y(iced::Alignment::Center)
                        },
                    )
                    .on_gesture(|command| c(Command::Window(command)))
                    .into();
                let content: Element<'_, Message> = match self.effective_tab_layout() {
                    Some(Layout::Top) => column![self.tab_strip_for(Layout::Top), frame]
                        .spacing(2)
                        .into(),
                    Some(layout) if self.browser.saved.right => {
                        row![frame, self.tab_strip_for(layout)].spacing(6).into()
                    }
                    Some(layout) => row![self.tab_strip_for(layout), frame].spacing(6).into(),
                    None => frame,
                };
                let page: Element<'_, Message> = container(
                    column![
                        top_bar,
                        (!self.popup_window)
                            .then(|| self.bookmark_bar())
                            .flatten()
                            .unwrap_or_else(|| iced::widget::Space::new().height(0).into()),
                        container(content)
                            .padding(iced::Padding {
                                top: 0.0,
                                right: 10.0,
                                bottom: 10.0,
                                left: 10.0
                            })
                            .height(Length::Fill),
                    ]
                    .height(Length::Fill),
                )
                .style(move |_| container::Style {
                    text_color: Some(p.text),
                    ..Default::default()
                })
                .into();
                page
            }
        };
        let modal = if self.assistant.draft.is_some() {
            self.assistant_service_dialog()
        } else if self.assistant.prompt.is_some() {
            self.assistant_prompt_dialog()
        } else if self.browser.engine_edit {
            Some(self.search_engine_dialog())
        } else {
            match self.browser.panel {
                Panel::PermissionSettings => Some(self.permission_settings_dialog()),
                Panel::Passkey => Some(self.passkey_dialog()),
                // The popup hangs from its button in the sidebar; without a
                // sidebar it is a dialog.
                Panel::Theme
                    if !matches!(
                        self.effective_tab_layout(),
                        Some(Layout::Sidebar | Layout::Icons)
                    ) =>
                {
                    Some(self.appearance_dialog())
                }
                Panel::New => Some(self.new_tab_dialog()),
                Panel::Group(g) => Some(self.group_editor(g)),
                Panel::HistoryClear => Some(self.history_clear_dialog()),
                Panel::CookieClear => Some(self.cookie_clear_dialog()),
                Panel::Cookies => Some(self.cookies_dialog()),
                Panel::ContainerDelete => Some(self.container_editor(true)),
                Panel::WebAppInstall => self.web_app_install_dialog(),
                Panel::WebAppRemove => self.web_app_remove_dialog(),
                // The in-app chooser is layered underneath this modal.
                Panel::Export if self.browser.chooser.is_fallback_open() => None,
                Panel::Script
                | Panel::StopDownloads
                | Panel::SignIn
                | Panel::BookmarkEdit
                | Panel::Color
                | Panel::Export
                | Panel::History => Some(
                    container(self.panel_body(self.browser.panel))
                        .padding(0)
                        .width((self.browser.viewport.width - 24.).clamp(180., 520.))
                        .style(move |_| container::Style {
                            background: Some(p.surface_elevated.into()),
                            border: iced::Border {
                                radius: radius.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .into(),
                ),
                _ => None,
            }
        };
        // The frame is the one layer between the desktop and the chrome: a
        // glass frame lets the compositor's picture of what is behind show
        // through it, so nothing opaque may lie under or over it.
        let page: Element<'_, Message> = if bare {
            page
        } else {
            match self.glass_paint() {
                // The compositor paints the framework's material behind the
                // window: the frame is that glass, tinted with its own colour.
                Some((level, paint)) if self.backdrop().is_material() => {
                    let style = level.material();
                    let mut tokens = self.frame_material(level);
                    // The popup's values, as far as the material has them: the
                    // tint, and the edge's light relative to the level's own.
                    tokens.tint_opacity = paint.tint;
                    tokens.highlight *= paint.edge / level.edge();
                    enzui_widgets::surface::enz_surface(page)
                        .fill_size()
                        .radius(corner)
                        .material(style)
                        .material_tokens(tokens)
                        .material_ink(enzui_theme::MaterialInk::Strong)
                        // The chrome's fields and rows are drawn in the theme's
                        // colours; ink that followed the backdrop would leave
                        // light text on their light fills.
                        .glass_ink(enzui_theme::GlassInk::Theme)
                        .fill(p.background)
                        .backdrop(enzui_widgets::desktop_glass::Backdrop::Window)
                        .clip(true)
                }
                // Elsewhere the compositor shows what is behind, blurred or not,
                // and the frame is painted: its colour as a tint, and the light
                // glass catches on its edge and across it.
                Some((_, paint)) => {
                    let light = iced::widget::canvas::Canvas::new(self.frame_light(paint))
                        .width(Length::Fill)
                        .height(Length::Fill);
                    enzui_widgets::surface::enz_surface(iced::widget::stack![light, page])
                        .fill_size()
                        .radius(cut)
                        .fill(p.background.scale_alpha(paint.tint))
                        .clip(true)
                }
                None => {
                    let page = enzui_widgets::surface::enz_surface(page)
                        .fill_size()
                        .radius(cut)
                        .fill(p.background)
                        .clip(true);
                    if metrics.frame == crate::appearance::Frame::Grain {
                        page.grain(crate::appearance::frame_grain(self.look()))
                    } else {
                        page
                    }
                }
            }
            .into_element()
        };
        let page = self
            .browser
            .context
            .host(
                enzui_widgets::context_target::enz_context_target(page, |p| {
                    c(Command::ChromeContext(p))
                })
                .into_element(),
                |e| c(Command::Context(e)),
            )
            .into_element();
        let page = self.option_list_over(page);
        let page = self.date_picker_over(page);
        let page = self.credential_inline_host(page);
        let page = self
            .browser
            .chooser
            .view(page, |e| c(Command::ChooserEvent(e)));
        let placement = if self.browser.panel == Panel::New && !self.browser.engine_edit {
            enzui_widgets::modal_host::SurfacePlacement::TopInset(self.new_tab_top_inset())
        } else {
            enzui_widgets::modal_host::SurfacePlacement::Centred
        };
        enzui_widgets::modal_host::enz_modal_host(page, modal, |e| c(Command::Modal(e)))
            .placement(placement)
            .scope(iced::advanced::widget::Id::new("browser-modal"))
            .label("Browser dialog")
            .into_element()
    }
}

fn navigation_button<'a>(
    symbol: &str,
    label: &str,
    message: Message,
    enabled: bool,
) -> Element<'a, Message> {
    let control = enzui_widgets::window_controls::default_control_size();
    let glyph = icon_px(16.0);
    enzui_widgets::focus_button::focus_button_maybe(
        enzui_widgets::icon::enz_icon(symbol)
            .size(glyph)
            .tint_resolved(|theme| palette(theme).text)
            .opacity(if enabled { 1. } else { 0.22 })
            .into_element(),
        enabled.then_some(message),
    )
    .width(control)
    .height(control)
    .padding((control - glyph) / 2.0)
    .semantics(
        enzui_core::semantics::Semantics::new(enzui_core::semantics::Role::Button).label(label),
    )
    .style_focus(move |theme, status| {
        let p = palette(theme);
        iced::widget::button::Style {
            text_color: if enabled {
                p.text
            } else {
                p.text.scale_alpha(0.22)
            },
            background: if enabled
                && matches!(
                    status,
                    enzui_widgets::focus_button::FocusStatus::Hovered
                        | enzui_widgets::focus_button::FocusStatus::Pressed
                ) {
                Some(p.surface_hover.into())
            } else {
                None
            },
            border: iced::Border {
                radius: (control / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .into()
}

#[cfg(test)]
pub(crate) mod browser_tests {
    use super::*;
    #[test]
    fn a_tab_keeps_its_dropped_document_after_following_a_link() {
        let mut app = app();
        let document = crate::desktop_files::file_uri(
            &crate::local_copies::root().join("a1").join("report.html"),
        )
        .expect("address");
        app.browser.saved.tabs[0].url.clone_from(&document);
        app.browser.note_local_documents();
        app.browser.saved.tabs[0].url = "https://example.org/".into();
        app.browser.note_local_documents();
        assert!(app.browser.local_copy_urls().contains(&document));
    }

    #[test]
    fn download_only_tabs_are_not_restored_onto_the_file() {
        let tab = |url: &str, title: &str| TabInfo {
            local_documents: Vec::new(),
            key: 1,
            favicon: None,
            page_copy: None,
            url: url.into(),
            title: title.into(),
            pinned: false,
            group: None,
            container: None,
        };
        let file = "https://files.example/big.zip";
        let fetched = [file];
        assert!(download_only_tab(&tab(file, &site_name(file)), &fetched));
        assert!(download_only_tab(&tab(file, ""), &fetched));
        assert!(download_only_tab(&tab(file, file), &fetched));
        // a page with that address (a PDF shown, then saved) keeps it
        assert!(!download_only_tab(&tab(file, "Annual report"), &fetched));
        assert!(!download_only_tab(
            &tab("https://files.example/", "files.example"),
            &fetched
        ));
    }
    pub(crate) fn app() -> App {
        let mut app = App::new(enzui_theme::EnzTheme::dark());
        app.browser.saved = Saved::default();
        app.browser.container_routes = app
            .browser
            .saved
            .containers
            .iter()
            .map(|entry| (entry.id, crate::container_privacy::route(&entry.privacy)))
            .collect();
        app.browser.library = None;
        app.browser.saved.tabs.push(TabInfo {
            local_documents: Vec::new(),
            key: next_tab_key(),
            favicon: None,
            page_copy: None,
            url: String::new(),
            title: "New tab".into(),
            pinned: false,
            group: None,
            container: None,
        });
        app.browser.sleeping = vec![None];
        app
    }
    #[test]
    fn download_keeps_the_committed_address_or_an_edit() {
        use enzui_webkit::page::{PageEvent, PageRequestId};
        let file = "http://127.0.0.1:8080/report.zip";
        let page = "https://docs.example/reports";
        for (committed, edit, expected) in [
            (Some(page), None, page),
            (Some(page), Some("next"), "next"),
            (None, None, ""),
        ] {
            let mut a = app();
            a.browser.private = true;
            a.browser.saved.tabs[0].url = file.into();
            a.address = edit.unwrap_or(file).into();
            a.address_dirty = edit.is_some();
            a.last_location = committed.map(String::from);
            a.webview.borrow_mut().location = a.last_location.clone();
            a.webview.borrow_mut().loading = true;
            a.sync_browser();
            assert_eq!(a.browser.saved.tabs[0].url, file);
            a.webview.borrow_mut().loading = false;
            a.webview
                .borrow_mut()
                .page_events
                .push(PageEvent::DownloadRequested {
                    id: PageRequestId::new(1),
                    url: enzui_webkit::web::policy::PolicyUrl::new(file),
                });
            a.sync_browser();
            assert_eq!(a.address, expected);
            assert_eq!(a.browser.saved.tabs[0].url, committed.unwrap_or_default());
        }
    }
    #[test]
    fn browser_tests_downloads_survive_tab_closure_and_release_their_owner_on_completion() {
        use enzui_webkit::page::{PageEvent, PageRequestId};
        let mut a = app();
        a.browser.private = true;
        a.browser.downloads = crate::downloads::Store::default();
        let owner = a.webview.borrow().live_view.unwrap();
        let id = PageRequestId::new(14);
        a.webview
            .borrow_mut()
            .page_events
            .push(PageEvent::DownloadRequested {
                id,
                url: enzui_webkit::web::policy::PolicyUrl::new("https://example.com/file"),
            });
        let _ = a.update(c(Command::Close(0)));
        assert_eq!(a.browser.download_hosts.len(), 1);
        assert!(a.browser.downloads.owns_active(owner));
        a.browser.download_hosts[0]
            .borrow_mut()
            .page_events
            .extend([
                PageEvent::DownloadProgress {
                    id,
                    received: 123,
                    expected: Some(123),
                },
                PageEvent::DownloadFinished {
                    id,
                    path: "/tmp/retained-download".into(),
                },
            ]);
        a.sync_downloads();
        assert!(a.browser.download_hosts.is_empty());
        assert_eq!(
            a.browser.downloads.entries.last().unwrap().model.phase,
            enzui_core::download::Phase::Complete
        );
        assert_eq!(a.browser.downloads.archive()[0].bytes, 123);
    }
    #[test]
    fn browser_tests_private_session_never_rewrites_regular_state() {
        let mut a = app();
        let root = std::env::temp_dir().join(format!(
            "enzim-private-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_micros()
        ));
        let path = root.join("session.json");
        a.browser.save_to(&path);
        let regular = std::fs::read(&path).expect("regular session positive control");
        a.browser.private = true;
        a.browser.saved.tabs[0].url = "https://private.example/secret".into();
        a.browser.save_to(&path);
        assert_eq!(std::fs::read(&path).expect("regular session"), regular);
        assert!(!String::from_utf8_lossy(&regular).contains("private.example"));
        std::fs::remove_dir_all(root).expect("cleanup");
    }
    #[test]
    fn a_broken_history_database_keeps_the_session_and_its_old_visits() {
        let root = std::env::temp_dir().join(format!("enzim-no-history-{}", std::process::id()));
        let path = root.join("session.json");
        let mut a = app();
        a.browser.saved.tabs[0].url = "https://example.org/".into();
        a.browser.saved.history = vec![crate::history::Visit {
            url: "https://example.com/".into(),
            visited_at: chrono::Utc::now().timestamp_millis(),
            ..Default::default()
        }];
        let mut broken = crate::history::Store::open(Some(std::path::Path::new("/")));
        assert!(a.browser.saved.open_history(&mut broken).is_err());
        a.browser.save_to(&path);
        let session = crate::session_save::Session::default();
        let mut saved = session.load(&path, &[], true).saved.expect("session");
        assert_eq!(saved.tabs[0].url, "https://example.org/");
        let mut database = crate::history::Store::open(None);
        // A start without old visits leaves room for them to be imported later.
        database.migrate(&[]).expect("empty import");
        saved.open_history(&mut database).expect("history");
        assert_eq!(saved.history[0].url, "https://example.com/");
        assert!(saved.unmigrated_history.is_empty());
        std::fs::remove_dir_all(root).expect("cleanup");
    }
    #[test]
    fn browser_tests_private_and_container_profiles_reach_pending_native_open() {
        let mut a = app();
        a.browser_mode = true;
        a.browser.private = true;
        a.submit_browser_action(BrowserAction::Navigate("https://example.com".into()));
        let private = a.webview.borrow().profile.clone();
        assert!(private.kind().is_ephemeral());
        a.new_tab("https://rust-lang.org".into());
        assert!(private.shares_storage(&a.webview.borrow().profile));
        a.browser.private = false;
        a.new_tab(String::new());
        let id = a.browser.saved.containers[0].id;
        a.browser.saved.tabs[a.browser.saved.active].container = Some(id);
        a.submit_browser_action(BrowserAction::Navigate("https://example.com".into()));
        assert_eq!(
            a.webview.borrow().profile.id(),
            enzui_webkit::web::WebProfile::persistent(a.browser.saved.containers[0].storage_name())
                .id()
        );
        assert!(!private.shares_storage(&a.webview.borrow().profile));
    }
    #[test]
    fn browser_tests_legacy_library_tabs_migrate_without_removing_websites() {
        let mut a = app();
        a.new_tab("https://example.org".into());
        a.new_tab("enzim://history".into());
        a.new_tab("enzim://bookmarks".into());
        let selected = a.browser.saved.active;
        assert_eq!(
            a.browser.saved.migrate_library_tabs(),
            Some(InternalPage::Bookmarks)
        );
        assert_eq!(a.browser.saved.tabs.len(), 2);
        assert!(
            a.browser
                .saved
                .tabs
                .iter()
                .any(|tab| tab.url == "https://example.org")
        );
        assert!(a.browser.saved.active < selected);
        a.browser.saved.tabs.retain(|tab| tab.url.is_empty());
        a.browser.saved.tabs[0].url = "enzim://containers".into();
        a.browser.saved.active = 0;
        assert_eq!(
            a.browser.saved.migrate_library_tabs(),
            Some(InternalPage::Containers)
        );
        assert_eq!(a.browser.saved.tabs.len(), 1);
        assert!(a.browser.saved.tabs[0].url.is_empty());
    }
}

#[cfg(test)]
mod profile_isolation_checks {
    use super::*;
    #[test]
    fn default_unit_save_leaves_existing_profile_bytes_untouched() {
        use std::io::Write;
        let path = state_path();
        let parent = path.parent().expect("unit profile parent");
        enzui_security::secure_dir::ensure_private_dir(parent).expect("private unit profile");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .expect("exclusive sentinel");
        file.write_all(b"Existing profile must remain unchanged")
            .expect("sentinel bytes");
        drop(file);
        let mut app = browser_tests::app();
        app.browser.saved.tabs[0].url = "https://example.org/".into();
        app.address = "https://example.org/".into();
        app.browser.private = false;
        app.browser.saved.tabs[0].url = "https://fixture.example/".into();
        app.browser.save();
        assert_eq!(
            std::fs::read(&path).expect("existing profile"),
            b"Existing profile must remain unchanged"
        );
        std::fs::remove_file(&path).expect("owned sentinel cleanup");
        let _ = std::fs::remove_dir(parent);
    }
}

impl crate::App {
    /// How readily hidden tabs give back memory, and what each choice means.
    fn memory_settings(&self) -> Element<'_, Message> {
        use crate::webview_native::MemoryMode;
        use enzui_widgets::inline_view_switcher::{
            InlineSwitcherPage as Page, enz_inline_view_switcher,
        };
        let mode = self.browser.saved.memory_mode;
        let choice = enz_inline_view_switcher(
            MemoryMode::ALL
                .iter()
                .map(|m| Page::new(m.label().to_lowercase(), m.label()))
                .collect(),
            MemoryMode::ALL.iter().position(|m| *m == mode).unwrap_or(0),
            |i| {
                c(Command::MemoryMode(
                    MemoryMode::ALL.get(i).copied().unwrap_or_default(),
                ))
            },
        )
        .tab_id_prefix("settings-memory")
        .into_element();
        enzui_widgets::preferences_row::enz_preferences_row("Background tabs")
            .icon("memory-stick")
            .subtitle(match mode {
                MemoryMode::Aggressive => "Least memory: a tab in the background gives back its caches after 15 seconds, and repaints when you return.",
                MemoryMode::Balanced => "The 5 tabs you used last stay ready for a minute; other background tabs give back their caches after 15 seconds.",
                MemoryMode::Relaxed => "Most responsive: the 10 tabs you used last stay ready for 5 minutes, the others for a minute. When memory runs low, tabs are unloaded after 30 minutes instead of 10.",
            })
            .control(choice)
            .accessory_width(ui_px(320.0))
            .label_min_width(ui_px(130.0))
            .into_element()
    }
}

fn settings_divider<'a>() -> Element<'a, Message> {
    iced::widget::container(iced::widget::rule::horizontal(1))
        .padding([10, 12])
        .into()
}

fn prepare_dropped_files(
    paths: &[std::path::PathBuf],
    temporary: bool,
    private: bool,
    root: &std::path::Path,
    active_urls: &[String],
    max_total_bytes: u64,
) -> DroppedFilesBatch {
    const MOST: usize = 20;
    let _batch_guard = (!private)
        .then(|| crate::local_copies::protect_batch(root, &paths[..paths.len().min(MOST)]));
    let mut uris = Vec::new();
    let mut no_copy_warning = false;
    let mut no_space_refused = 0usize;
    let mut too_large_refused = 0usize;
    for path in paths.iter().take(MOST) {
        if crate::desktop_files::supported_kind(path).is_err() {
            continue;
        }
        let needs_copy = temporary || (!private && crate::local_copies::lent(path));
        if !needs_copy {
            if let Some(uri) = crate::desktop_files::file_uri(path) {
                uris.push(uri);
            }
            continue;
        }
        if private && temporary {
            continue;
        }
        match crate::local_copies::keep_with_budget(root, path, active_urls, max_total_bytes) {
            Ok(kept) => {
                let target = if temporary {
                    kept.as_path()
                } else {
                    path.as_path()
                };
                if let Some(uri) = crate::desktop_files::file_uri(target) {
                    uris.push(uri);
                }
            }
            Err(
                error @ (crate::local_copies::KeepError::NoSpace
                | crate::local_copies::KeepError::TooLarge),
            ) => {
                if temporary {
                    if error == crate::local_copies::KeepError::TooLarge {
                        too_large_refused += 1;
                    } else {
                        no_space_refused += 1;
                    }
                } else {
                    no_copy_warning = true;
                    if let Some(uri) = crate::desktop_files::file_uri(path) {
                        uris.push(uri);
                    }
                }
            }
            Err(crate::local_copies::KeepError::Other(_)) => {
                if !temporary && let Some(uri) = crate::desktop_files::file_uri(path) {
                    uris.push(uri);
                }
            }
        }
    }
    DroppedFilesBatch {
        uris,
        total: paths.len(),
        no_copy_warning,
        no_space_refused,
        too_large_refused,
        _guard: None,
    }
}

#[cfg(test)]
mod dropped_file_tests {
    use super::*;

    #[test]
    fn dropped_files_open_in_their_own_tabs_and_grant_pages_nothing() {
        let folder =
            std::env::temp_dir().join(format!("enzim-dropped-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("fixture");
        let root = folder.join("kept");
        let [note, guide, archive] = ["note.txt", "guide.pdf", "files.zip"].map(|n| folder.join(n));
        std::fs::write(&note, "text").expect("text");
        std::fs::write(&guide, b"%PDF-1.4\n").expect("PDF");
        std::fs::write(&archive, b"PK\x03\x04\0\0\0").expect("archive");
        let uri = |path| crate::desktop_files::file_uri(path).expect("uri");

        let mut app = browser_tests::app();
        app.browser_mode = true;
        let prep1 = prepare_dropped_files(
            std::slice::from_ref(&note),
            false,
            false,
            &root,
            &[],
            crate::local_copies::MAX_TOTAL_BYTES,
        );
        assert!(app.apply_dropped_files(prep1));
        assert_eq!(app.browser.saved.tabs.len(), 1, "an empty tab is used");
        assert_eq!(app.browser.saved.tabs[0].url, uri(&note));

        let prep2 = prepare_dropped_files(
            &[guide.clone(), archive.clone()],
            false,
            false,
            &root,
            &[],
            crate::local_copies::MAX_TOTAL_BYTES,
        );
        assert!(app.apply_dropped_files(prep2));
        assert_eq!(app.browser.saved.tabs.len(), 2);
        assert_eq!(app.browser.saved.active, 1);
        assert_eq!(app.browser.saved.tabs[1].url, uri(&guide));
        assert_eq!(app.browser.toasts.revision(), 1, "the archive is refused");

        app.browser.saved.tabs[1].url = "https://example.org/".into();
        let prep3 = prepare_dropped_files(
            std::slice::from_ref(&archive),
            false,
            false,
            &root,
            &[],
            crate::local_copies::MAX_TOTAL_BYTES,
        );
        assert!(!app.apply_dropped_files(prep3));
        assert_eq!(app.browser.saved.tabs.len(), 2);
        assert_eq!(app.browser.saved.tabs[1].url, "https://example.org/");
        assert!(app.browser.local_grants.is_empty());

        let prep_nospace =
            prepare_dropped_files(std::slice::from_ref(&note), true, false, &root, &[], 1);
        assert_eq!(prep_nospace.no_space_refused, 1);
        assert!(!prep_nospace.no_copy_warning);
        assert!(prep_nospace.uris.is_empty());
        let rev_before = app.browser.toasts.revision();
        assert!(!app.apply_dropped_files(prep_nospace));
        assert!(app.browser.toasts.revision() > rev_before);

        std::fs::remove_dir_all(&folder).expect("clean up");
    }

    #[test]
    fn a_closed_tab_leaves_no_sound_or_mute_behind() {
        let mut app = browser_tests::app();
        let mut other = app.browser.saved.tabs[0].clone();
        other.key = next_tab_key();
        app.browser.saved.tabs.push(other);
        app.browser.sleeping.push(None);
        for left in [1, 0] {
            let key = app.browser.saved.tabs[left].key;
            app.tab_sounds(key, true);
            app.browser.muted.insert(key);
            drop(app.browser_command(Command::Close(left)));
            app.tab_sounds(key, true);
            assert!(app.browser.audible.is_empty() && app.browser.muted.is_empty());
        }
    }

    #[test]
    fn reopened_and_duplicated_tabs_keep_their_container() {
        let mut app = browser_tests::app();
        let mut work = app.browser.saved.tabs[0].clone();
        work.key = next_tab_key();
        work.url = "https://example.org/".into();
        work.container = Some(2);
        app.browser.saved.tabs[0].container = Some(1);
        app.browser.saved.tabs.push(work);
        app.browser.sleeping.push(None);
        for command in [Command::Close(1), Command::Reopen] {
            drop(app.browser_command(command));
        }
        assert_eq!(app.browser.saved.tabs[1].container, Some(2));
        drop(app.browser_command(Command::Select(0)));
        drop(app.browser_command(Command::Duplicate(1)));
        assert_eq!(app.browser.saved.tabs[2].container, Some(2));
    }
}

fn format_find_status(total: Option<u32>, index: Option<u32>) -> String {
    match total {
        Some(0) => "No matches".into(),
        Some(1) => "1 match".into(),
        Some(n) => format!("{} of {n}", index.unwrap_or(1).clamp(1, n)),
        None => "Many matches".into(),
    }
}
