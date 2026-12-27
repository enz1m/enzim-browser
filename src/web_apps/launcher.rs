//! The launcher of a web app, written and removed by the desktop's
//! `DynamicLauncher` portal.
use super::WebApp;
use iced::futures::StreamExt as _;
use std::collections::HashMap;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const LAUNCHER: &str = "org.freedesktop.portal.DynamicLauncher";
const REQUEST: &str = "org.freedesktop.portal.Request";
const WEB_APP: u32 = 2;

pub(crate) async fn available() -> bool {
    let Ok(connection) = Connection::session().await else {
        return false;
    };
    let Ok(portal) = Proxy::new(&connection, DESKTOP, PATH, LAUNCHER).await else {
        return false;
    };
    portal
        .get_property::<u32>("version")
        .await
        .is_ok_and(|version| version >= 1)
        && portal
            .get_property::<u32>("SupportedLauncherTypes")
            .await
            .is_ok_and(|types| types & WEB_APP != 0)
}

fn trusted_desktop(desktops: &str) -> bool {
    desktops.split(':').next() == Some("enzimOS")
}

fn plain(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, ..)
            if name.as_str().starts_with("org.freedesktop.DBus.Error.") =>
        {
            "This desktop cannot add web apps to its launcher.".into()
        }
        zbus::Error::MethodError(_, Some(reason), _) => reason.clone(),
        error => error.to_string(),
    }
}

/// The command a launcher starts. In a sandbox the portal puts `flatpak run`
/// around it.
fn command() -> String {
    if std::path::Path::new("/.flatpak-info").exists() {
        return "enzim-browser".into();
    }
    std::env::current_exe()
        .ok()
        .and_then(|path| path.into_os_string().into_string().ok())
        .filter(|path| !path.contains([' ', '"', '\'', '\\', '$', '`', '%']))
        .unwrap_or_else(|| "enzim-browser".into())
}

/// `None` when the person said no in the desktop's own question.
pub(crate) async fn install(app: &WebApp) -> Result<Option<()>, String> {
    let connection = Connection::session().await.map_err(|error| plain(&error))?;
    let portal = Proxy::new(&connection, DESKTOP, PATH, LAUNCHER)
        .await
        .map_err(|error| plain(&error))?;
    let picture = app.icon_bytes();
    let icon = || Value::from(("bytes", Value::from(picture.clone())));
    // A token grant can crash older portal frontends. Only enzimOS ships a known compatible pair.
    let token = if trusted_desktop(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()) {
        let token: Result<String, _> = portal
            .call(
                "RequestInstallToken",
                &(&app.name, icon(), HashMap::<&str, Value<'_>>::new()),
            )
            .await;
        token.ok()
    } else {
        None
    };
    let token = match token {
        Some(token) => token,
        None => match prepare(&connection, &portal, app, icon()).await? {
            Some(token) => token,
            None => return Ok(None),
        },
    };
    portal
        .call::<_, _, ()>(
            "Install",
            &(
                token,
                format!("{}.desktop", app.launcher_id()),
                app.desktop_entry(&command()),
                HashMap::<&str, Value<'_>>::new(),
            ),
        )
        .await
        .map_err(|error| plain(&error))?;
    Ok(Some(()))
}

async fn prepare(
    connection: &Connection,
    portal: &Proxy<'_>,
    app: &WebApp,
    icon: Value<'_>,
) -> Result<Option<String>, String> {
    let sender = connection
        .unique_name()
        .ok_or("The desktop did not answer.")?;
    let sender = sender.as_str().trim_start_matches(':').replace('.', "_");
    let handle = "enzim_browser_web_app";
    let path = format!("{PATH}/request/{sender}/{handle}");
    let request = Proxy::new(connection, DESKTOP, path.as_str(), REQUEST)
        .await
        .map_err(|error| plain(&error))?;
    let mut responses = request
        .receive_signal("Response")
        .await
        .map_err(|error| plain(&error))?;
    let options = HashMap::from([
        ("handle_token", Value::from(handle)),
        ("launcher_type", Value::from(WEB_APP)),
        ("target", Value::from(app.start_url.as_str())),
        ("modifiable_name", Value::from(false)),
        ("modifiable_icon", Value::from(false)),
    ]);
    let _: OwnedObjectPath = portal
        .call("PrepareInstall", &("", &app.name, icon, options))
        .await
        .map_err(|error| plain(&error))?;
    let response = responses
        .next()
        .await
        .ok_or("The desktop stopped answering.")?;
    let (code, results): (u32, HashMap<String, OwnedValue>) = response
        .body()
        .deserialize()
        .map_err(|error| plain(&error))?;
    match code {
        0 => results
            .get("token")
            .and_then(|token| <&str>::try_from(token).ok())
            .map(|token| Some(token.to_owned()))
            .ok_or_else(|| "The desktop gave an unexpected answer.".into()),
        1 => Ok(None),
        _ => Err("The desktop did not add the app.".into()),
    }
}

/// Removes the launcher. One that is already gone counts as removed.
pub(crate) async fn uninstall(launcher_id: &str) -> Result<(), String> {
    let connection = Connection::session().await.map_err(|error| plain(&error))?;
    let portal = Proxy::new(&connection, DESKTOP, PATH, LAUNCHER)
        .await
        .map_err(|error| plain(&error))?;
    let file = format!("{launcher_id}.desktop");
    let options = HashMap::<&str, Value<'_>>::new;
    if let Err(error) = portal
        .call::<_, _, ()>("Uninstall", &(&file, options()))
        .await
    {
        let present: Result<String, _> = portal.call("GetDesktopEntry", &(&file,)).await;
        if present.is_ok() {
            return Err(plain(&error));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_enzimos_skips_the_desktop_question() {
        assert!(super::trusted_desktop("enzimOS:enzUI:Hyprland"));
        for desktop in ["", "ubuntu:GNOME", "KDE", "GNOME:enzimOS", "enzimOS-test"] {
            assert!(!super::trusted_desktop(desktop));
        }
    }
}
