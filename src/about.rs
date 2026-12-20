use enzui_widgets::about_dialog::AppAbout;

pub(crate) const INFO: AppAbout = AppAbout {
    name: "Browser",
    icon: include_bytes!("../resources/dev.enzim.Browser.svg"),
    description: "Browse the web and manage tabs and bookmarks.",
    version: env!("CARGO_PKG_VERSION"),
    license: env!("CARGO_PKG_LICENSE"),
    repository: env!("CARGO_PKG_REPOSITORY"),
};
