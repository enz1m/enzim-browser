use super::{
    Credential, Result, Secret, Settings, Site,
    accounts::Storage,
    web_logins::{Change, Login, Scope, Snapshot},
};
use std::path::Path;
pub(crate) const PREFIX: &str = "web1:";
pub(crate) fn shared_ref(id: &str) -> bool {
    super::router::split_reference(id)
        .is_ok_and(|(source, item)| source == "system" && item.starts_with(PREFIX))
}
pub(crate) fn eligible(c: &Credential) -> bool {
    c.site.container.is_none()
        && c.totp.is_none()
        && c.notes.is_empty()
        && c.remote_uri.is_none()
        && c.passkey.is_none()
        && !c.password.is_empty()
}
pub(crate) fn row(c: &Credential, edit: bool) -> Result<Login> {
    if !eligible(c) {
        return Err("Only a plain website login in the default session can be shared. Keep codes, notes, containers and passkeys separate.".into());
    }
    c.validate()?;
    Ok(Login {
        id: if edit {
            c.id.strip_prefix(PREFIX)
                .ok_or("Not a shared record.")?
                .into()
        } else {
            String::new()
        },
        origin: c.site.origin.clone(),
        title: c.name.expose().into(),
        username: c.username.expose().into(),
        password: c.password.expose().into(),
    })
}
pub(crate) fn from_row(r: &Login) -> Result<Credential> {
    r.check()?;
    let mut c = Credential::new(Site::parse(&r.origin, None)?)?;
    c.id = format!("{PREFIX}{}", r.id);
    c.modified = 0;
    c.username = Secret::new(r.username.clone());
    c.name = Secret::new(r.title.clone());
    c.password = Secret::new(r.password.clone());
    c.validate()?;
    Ok(c)
}
pub(crate) fn supported() -> bool {
    crate::browser_profile::primary_profile() && Scope::current().is_some()
}
pub(crate) fn profile(vault: &Path, settings: &Path) -> Option<Scope> {
    if !crate::browser_profile::primary_profile()
        || vault != super::Vault::default_path()
        || settings != super::config::path()
    {
        return None;
    }
    Scope::current()
}
pub(crate) fn fresh(s: &mut Settings, supported: bool, empty: bool) {
    if !supported || !empty || s != &Settings::default() {
        return;
    }
    s.storage = Storage::System;
    s.web_logins = true;
    s.system_store = true;
    s.browser_store = false;
    s.desktop_unlock = false;
}
pub(crate) fn access(
    scope: &Scope,
    change: Change,
    expected: Option<enzui_core::state_authority::StateIdentity>,
    permitted: impl Fn() -> bool,
) -> Result<Snapshot> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Local website logins unavailable.")?;
    rt.block_on(scope.transact(change, expected, permitted))
        .map_err(String::from)
}

pub(crate) fn can_publish(c: &Credential) -> bool {
    eligible(c)
        && super::router::split_reference(&c.id)
            .is_ok_and(|(s, id)| s == "system" && !id.starts_with(PREFIX))
}
