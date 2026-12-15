//! The password manager's app side (FR-SEC-07): offering to save, filling after the user confirms
//! who they are, and the Passwords page. Passwords go to the Keychain or to the page being filled;
//! they are never written to a Lethe file or log.

use crate::{App, handlers};
use lethe_core::{
    ipc::{Command, ErrorInfo, Event, PasswordItem, TabId, ToastLevel},
    passwords::{self, Login, SaveKind, Secret, SecretStore, StoreError},
};
use lethe_platform_macos::{autofill, keychain::KeychainStore};
use tao::window::WindowId;

#[derive(Default)]
pub(crate) struct PasswordState {
    /// A submitted login waiting for Save, Never or Not now.
    save: Option<(WindowId, Login, Secret)>,
    /// The tab and origin the "Saved passwords" dialog was opened for.
    fill: Option<(WindowId, TabId, String)>,
    /// What to do when the identity prompt answers.
    auth: Option<(u64, AuthAction)>,
    next_token: u64,
    /// A CSV export read for import (U-25): its path and logins, until saved or dropped.
    import: Option<(std::path::PathBuf, Vec<(Login, Secret)>)>,
    /// The file imported last, for Show in Finder and Move to Trash.
    imported_file: Option<std::path::PathBuf>,
}

enum AuthAction {
    Fill(WindowId, TabId, Login),
    Reveal(WindowId, Login),
    Copy(WindowId, Login),
}

fn store(app: &App) -> KeychainStore {
    KeychainStore::new(app.profiles.active_id())
}

fn toast(app: &App, wid: WindowId, level: ToastLevel, message: &str, detail: Option<String>) {
    if let Some(win) = app.windows.get(&wid) {
        win.push_event(&Event::Toast {
            level,
            message: message.into(),
            detail,
        });
    }
}

fn store_failed(app: &App, wid: WindowId, message: &str, error: &StoreError) {
    toast(
        app,
        wid,
        ToastLevel::Warning,
        message,
        Some(error.to_string()),
    );
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn push_import(app: &App, wid: WindowId, event: Event) {
    if let Some(win) = app.windows.get(&wid) {
        win.push_event(&event);
    }
}

fn import_event(stage: &str, file: String) -> Event {
    Event::PasswordImport {
        stage: stage.into(),
        file,
        count: 0,
        existing: 0,
        skipped: 0,
        added: 0,
        failed: 0,
        error: None,
        trashed: false,
    }
}

/// Pick a CSV export and say what it holds; nothing is saved yet (U-25).
fn import_choose(app: &mut App, wid: WindowId) {
    app.passwords.import = None;
    let Some(path) = lethe_platform_macos::choose_passwords_file() else {
        return;
    };
    let name = file_name(&path);
    let parsed = std::fs::read_to_string(&path)
        .map_err(|_| "The file could not be read.".to_owned())
        .and_then(|raw| {
            passwords::parse_csv(&raw).ok_or_else(|| {
                "This is not a password export: it needs address and password columns.".to_owned()
            })
        });
    let found = match parsed {
        Ok(found) => found,
        Err(error) => {
            let mut event = import_event("failed", name);
            if let Event::PasswordImport { error: slot, .. } = &mut event {
                *slot = Some(error);
            }
            push_import(app, wid, event);
            return;
        }
    };
    let saved = store(app).list().unwrap_or_default();
    let existing = found
        .logins
        .iter()
        .filter(|(login, _)| saved.contains(login))
        .count();
    push_import(
        app,
        wid,
        Event::PasswordImport {
            stage: "preview".into(),
            file: name,
            count: found.logins.len(),
            existing,
            skipped: found.skipped,
            added: 0,
            failed: 0,
            error: None,
            trashed: false,
        },
    );
    app.passwords.import = Some((path, found.logins));
}

/// Save the logins read from the file; the ones already saved are left as they are.
fn import_confirm(app: &mut App, wid: WindowId) {
    let Some((path, logins)) = app.passwords.import.take() else {
        return;
    };
    let keychain = store(app);
    let saved = keychain.list().unwrap_or_default();
    let (mut added, mut existing, mut failed) = (0, 0, 0);
    let mut error = None;
    for (login, secret) in &logins {
        if saved.contains(login) {
            existing += 1;
            continue;
        }
        match keychain.save(login, secret) {
            Ok(()) => added += 1,
            Err(e) => {
                failed += 1;
                error.get_or_insert_with(|| e.to_string());
            }
        }
    }
    let stage = if added == 0 && failed > 0 {
        "failed"
    } else {
        "done"
    };
    push_import(
        app,
        wid,
        Event::PasswordImport {
            stage: stage.into(),
            file: file_name(&path),
            count: logins.len(),
            existing,
            skipped: 0,
            added,
            failed,
            error,
            trashed: false,
        },
    );
    app.passwords.imported_file = Some(path);
    push_passwords(app, wid);
}

/// Move the imported file to the Trash: it holds every password in plain text.
fn import_trash(app: &mut App, wid: WindowId) {
    let Some(path) = app.passwords.imported_file.take() else {
        return;
    };
    let moved = lethe_platform_macos::move_to_trash(&path);
    if moved.is_err() {
        // Still there: keep it for another try or Show in Finder.
        app.passwords.imported_file = Some(path.clone());
    }
    let mut event = import_event("trashed", file_name(&path));
    if let Event::PasswordImport { trashed, error, .. } = &mut event {
        *trashed = moved.is_ok();
        *error = moved.err();
    }
    push_import(app, wid, event);
}

pub(crate) fn push_passwords(app: &App, wid: WindowId) {
    let Some(win) = app.windows.get(&wid) else {
        return;
    };
    let listed = store(app).list();
    let locked = listed.is_err();
    let items = listed
        .unwrap_or_default()
        .into_iter()
        .map(|l| PasswordItem {
            site: passwords::site_label(&l.origin).to_owned(),
            origin: l.origin,
            username: l.username,
        })
        .collect();
    win.push_event(&Event::Passwords {
        items,
        never: app.settings.passwords.never_save.clone(),
        locked,
    });
}

/// Open one of the password dialogs over the page, unless another dialog is already up.
pub(crate) fn open_dialog(app: &mut App, wid: WindowId, panel: &str) -> bool {
    let settings = &app.settings;
    let history = app.store.as_ref();
    let read_only = app.settings_read_only_version;
    match app.windows.get_mut(&wid) {
        Some(win) if !win.modal_overlay => {
            let permissions = &app.permissions;
            handlers::open_panel(win, history, settings, permissions, read_only, panel, None)
                .is_ok()
        }
        _ => false,
    }
}

/// A login field got focus: offer the saved accounts for that exact origin.
pub(crate) fn on_field_focused(app: &mut App, tab: TabId, origin: String) {
    let Some(wid) = app.window_for_tab(tab) else {
        return;
    };
    let on_screen = app
        .windows
        .get(&wid)
        .and_then(|w| w.target_tab())
        .is_some_and(|t| t.id == tab);
    if !on_screen {
        return;
    }
    // Locked storage means nothing is offered.
    let Ok(listed) = store(app).list() else {
        return;
    };
    let accounts: Vec<String> = listed
        .into_iter()
        .filter(|l| l.origin == origin)
        .map(|l| l.username)
        .collect();
    if accounts.is_empty() || !open_dialog(app, wid, "password_fill") {
        return;
    }
    let site = passwords::site_label(&origin).to_owned();
    app.passwords.fill = Some((wid, tab, origin));
    if let Some(win) = app.windows.get(&wid) {
        win.push_event(&Event::PasswordAccounts { site, accounts });
    }
}

/// A login form was submitted: ask before saving, never in a private window.
pub(crate) fn on_submitted(
    app: &mut App,
    tab: TabId,
    origin: String,
    username: String,
    password: Secret,
) {
    let Some(wid) = app.window_for_tab(tab) else {
        return;
    };
    if app.windows.get(&wid).is_none_or(|w| w.private)
        || !app.settings.passwords.offer_to_save
        || app.settings.passwords.never_save.contains(&origin)
    {
        return;
    }
    let login = Login { origin, username };
    let kind = match passwords::save_kind(&store(app), &login, &password) {
        Ok(SaveKind::Unchanged) | Err(_) => return,
        Ok(kind) => kind,
    };
    if !open_dialog(app, wid, "password_save") {
        return;
    }
    if let Some(win) = app.windows.get(&wid) {
        win.push_event(&Event::PasswordSaveOffer {
            site: passwords::site_label(&login.origin).to_owned(),
            username: login.username.clone(),
            update: kind == SaveKind::Update,
        });
    }
    app.passwords.save = Some((wid, login, password));
}

fn ask_identity(app: &mut App, reason: &str, action: AuthAction) {
    app.passwords.next_token += 1;
    let token = app.passwords.next_token;
    app.passwords.auth = Some((token, action));
    autofill::authenticate(reason, token, app.tx.clone());
}

/// The identity prompt answered. A refusal or an outdated answer does nothing.
pub(crate) fn on_authenticated(app: &mut App, token: u64, ok: bool) {
    let Some((_, action)) = app.passwords.auth.take_if(|(t, _)| *t == token) else {
        return;
    };
    if !ok {
        return;
    }
    let (wid, login) = match &action {
        AuthAction::Fill(wid, _, login)
        | AuthAction::Reveal(wid, login)
        | AuthAction::Copy(wid, login) => (*wid, login.clone()),
    };
    let secret = match store(app).secret(&login) {
        Ok(Some(secret)) => secret,
        Ok(None) => return,
        Err(e) => return store_failed(app, wid, "Could not read the password", &e),
    };
    match action {
        AuthAction::Fill(_, tab, _) => {
            if let Some(win) = app.windows.get(&wid)
                && let Err(e) = win
                    .views
                    .fill_login(tab, &login.origin, &login.username, &secret)
            {
                tracing::warn!(%e, "filling the login form failed");
            }
        }
        AuthAction::Reveal(..) => {
            if let Some(win) = app.windows.get(&wid) {
                win.push_event(&Event::PasswordRevealed {
                    origin: login.origin,
                    username: login.username,
                    password: secret,
                });
            }
        }
        AuthAction::Copy(..) => match autofill::copy_secret(&secret) {
            Ok(()) => toast(app, wid, ToastLevel::Success, "Password copied", None),
            Err(e) => toast(
                app,
                wid,
                ToastLevel::Warning,
                "Could not copy the password",
                Some(e),
            ),
        },
    }
}

fn save_settings(app: &App) {
    if app.settings_read_only_version.is_none()
        && let Err(e) = app.settings.save_atomic(&app.settings_path)
    {
        tracing::warn!(%e, "saving settings failed");
    }
}

pub(crate) fn handle_command(app: &mut App, wid: WindowId, cmd: Command) -> Result<(), ErrorInfo> {
    match cmd {
        Command::PasswordsQuery => push_passwords(app, wid),
        Command::PasswordSaveDecide { choice } => {
            let Some((_, login, secret)) = app.passwords.save.take_if(|(w, ..)| *w == wid) else {
                return Ok(());
            };
            match choice.as_str() {
                "save" => match store(app).save(&login, &secret) {
                    Ok(()) => toast(app, wid, ToastLevel::Success, "Password saved", None),
                    Err(e) => store_failed(app, wid, "Could not save the password", &e),
                },
                "never" => {
                    app.settings.passwords.never_save.push(login.origin);
                    app.settings.passwords.never_save.sort();
                    app.settings.passwords.never_save.dedup();
                    save_settings(app);
                }
                _ => {}
            }
        }
        Command::PasswordsImportChoose => import_choose(app, wid),
        Command::PasswordsImportConfirm => import_confirm(app, wid),
        Command::PasswordsImportCancel => app.passwords.import = None,
        Command::PasswordsImportReveal => {
            if let Some(path) = &app.passwords.imported_file {
                let _ = lethe_platform_macos::web_ops::show_in_finder(&path.to_string_lossy());
            }
        }
        Command::PasswordsImportTrash => import_trash(app, wid),
        Command::PasswordNeverRemove { origin } => {
            app.settings.passwords.never_save.retain(|o| *o != origin);
            save_settings(app);
            push_passwords(app, wid);
        }
        Command::PasswordFill { username } => {
            if let Some((_, tab, origin)) = app.passwords.fill.take_if(|(w, ..)| *w == wid) {
                let reason = format!("fill your password for {}", passwords::site_label(&origin));
                let login = Login { origin, username };
                ask_identity(app, &reason, AuthAction::Fill(wid, tab, login));
            }
        }
        Command::PasswordReveal { origin, username } => ask_identity(
            app,
            "show a saved password",
            AuthAction::Reveal(wid, Login { origin, username }),
        ),
        Command::PasswordCopy { origin, username } => ask_identity(
            app,
            "copy a saved password",
            AuthAction::Copy(wid, Login { origin, username }),
        ),
        Command::PasswordPut {
            original_origin,
            original_username,
            site,
            username,
            password,
        } => {
            let original = original_origin
                .zip(original_username)
                .map(|(origin, username)| Login { origin, username });
            // An unchanged site keeps its stored origin, scheme included.
            let origin = original
                .as_ref()
                .filter(|o| passwords::site_label(&o.origin) == site.trim())
                .map(|o| o.origin.clone())
                .or_else(|| passwords::origin_from_input(&site));
            let Some(origin) = origin else {
                toast(
                    app,
                    wid,
                    ToastLevel::Warning,
                    "Password not saved",
                    Some("Enter a site such as example.com.".into()),
                );
                return Ok(());
            };
            let login = Login { origin, username };
            match passwords::put(&store(app), original.as_ref(), &login, password.as_ref()) {
                Ok(true) => toast(app, wid, ToastLevel::Success, "Password saved", None),
                Ok(false) => toast(
                    app,
                    wid,
                    ToastLevel::Warning,
                    "Password not saved",
                    Some("Enter a password.".into()),
                ),
                Err(e) => store_failed(app, wid, "Could not save the password", &e),
            }
            push_passwords(app, wid);
        }
        Command::PasswordDelete { origin, username } => {
            if let Err(e) = store(app).delete(&Login { origin, username }) {
                store_failed(app, wid, "Could not delete the password", &e);
            }
            push_passwords(app, wid);
        }
        _ => {}
    }
    Ok(())
}
