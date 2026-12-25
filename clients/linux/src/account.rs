//! The browser sign-in: a header button, and a dialog with the code while the user is on GitHub.

use crate::widgets::text;
use crate::window::Window;
use adw::prelude::*;
use gtk::{gio, glib};
use krit_core::*;
use std::rc::Rc;
use std::sync::Arc;

pub fn button() -> gtk::Button {
    let b = gtk::Button::builder().icon_name("avatar-default-symbolic").tooltip_text("Sign in with your browser").build();
    b.update_property(&[gtk::accessible::Property::Label("Sign in with your browser")]);
    b
}

pub fn clicked(win: &Rc<Window>, button: &gtk::Button) {
    let (w, b) = (win.clone(), button.clone());
    glib::spawn_future_local(async move {
        b.set_sensitive(false);
        match w.browser_login() {
            Some(login) => signed_in(&w, &login).await,
            None => sign_in(&w).await,
        }
        b.set_sensitive(true);
    });
}

async fn sign_in(w: &Rc<Window>) {
    let s = match gio::spawn_blocking(SignIn::start).await {
        Ok(Ok(s)) => Arc::new(s),
        Ok(Err(e)) => return w.toast(&e.to_string()),
        Err(_) => return w.toast("The engine stopped unexpectedly."),
    };

    let code = gtk::Label::builder().label(&s.code).selectable(true).css_classes(["title-1"]).build();
    let open = gtk::Button::builder().label("Copy code and open GitHub").halign(gtk::Align::Center).css_classes(["suggested-action", "pill"]).build();
    let waiting = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    waiting.append(&adw::Spinner::new());
    waiting.append(&text("Waiting for you to finish on GitHub", &["dim-label"]));
    let extra = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(18).build();
    extra.append(&code);
    extra.append(&open);
    extra.append(&waiting);

    let dialog = adw::AlertDialog::builder().heading("Sign in to GitHub").body("Enter this code on GitHub to let gh-krit use your account.").extra_child(&extra).build();
    dialog.add_responses(&[("cancel", "Cancel")]);
    dialog.set_close_response("cancel");
    dialog.set_focus(Some(&open));
    let (win, url, shown) = (w.clone(), s.url.clone(), s.code.clone());
    open.connect_clicked(move |b| {
        b.clipboard().set_text(&shown);
        let win2 = win.clone();
        gtk::UriLauncher::new(&url).launch(Some(&win.root), gio::Cancellable::NONE, move |r| {
            if r.is_err() {
                win2.toast("Couldn't open a browser. Go to github.com/login/device and enter the code there.");
            }
        });
    });
    let job = s.clone();
    dialog.connect_response(None, move |_, _| job.cancel());
    dialog.present(Some(&w.root));

    let job = s.clone();
    let done = gio::spawn_blocking(move || job.wait(Arc::new(SystemStore))).await;
    // Closing it answers "cancel", which no longer matters once `wait` is over.
    let closed_by_user = !dialog.is_mapped();
    dialog.force_close();
    match done {
        Ok(Ok(access)) => {
            w.load_accounts(true);
            w.toast_link(&format!("Signed in as {}. Choose the repos gh-krit may change.", access.login.unwrap_or_default()), INSTALL_URL);
        }
        Ok(Err(_)) if closed_by_user => {}
        Ok(Err(e)) => w.toast(&e.to_string()),
        Err(_) => w.toast("The engine stopped unexpectedly."),
    }
}

async fn signed_in(w: &Rc<Window>, login: &str) {
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Signed in as {login}"))
        .body("gh-krit reads and changes private repos only where you installed its GitHub App.\n\nSigning out forgets the sign-in on this computer. You can also take the permission back in your GitHub settings.")
        .heading_use_markup(false)
        .build();
    dialog.add_responses(&[("close", "Close"), ("repos", "Choose Repos"), ("out", "Sign Out")]);
    dialog.set_response_appearance("out", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("close");
    match dialog.choose_future(Some(&w.root)).await.as_str() {
        "repos" => gtk::UriLauncher::new(INSTALL_URL).launch(Some(&w.root), gio::Cancellable::NONE, |_| ()),
        "out" => match gio::spawn_blocking(|| sign_out(&SystemStore)).await {
            Ok(Ok(())) => {
                w.load_accounts(false);
                w.toast_link("Signed out on this computer", REVOKE_URL);
            }
            Ok(Err(e)) => w.toast(&e.to_string()),
            Err(_) => w.toast("The engine stopped unexpectedly."),
        },
        _ => {}
    }
}
