//! Choosing, previewing and applying fixes. Nothing is changed without a dialog that says what
//! will change, where, and as which account.

use crate::widgets::*;
use crate::window::{Loaded, Window};
use adw::prelude::*;
use gtk::{gio, glib};
use krit_core::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

pub fn fill(win: &Rc<Window>, data: &Arc<Loaded>) {
    let page = &win.fixes;
    page.clear();
    let local = matches!(data.snap.target, Target::Local { .. });
    let of = |k: fn(&FixKind) -> bool| data.plan.iter().enumerate().filter(move |(_, f)| k(&f.kind));

    let files = group("Files");
    let who = data.access.login.as_deref().unwrap_or_default();
    let about_files = if local {
        "Written to the folder, not committed".to_string()
    } else if can_send(data) {
        "Sent together as one pull request".into()
    } else {
        format!("Preview only: {who} can't push to this repository")
    };
    files.set_description(Some(&about_files));
    let review = gtk::Button::builder().label("Review…").sensitive(false).css_classes(["suggested-action"]).valign(gtk::Align::Center).build();
    files.set_header_suffix(Some(&review));
    let chosen: Rc<RefCell<BTreeSet<usize>>> = Rc::default();
    let mut any = false;
    for (i, f) in of(|k| matches!(k, FixKind::Files(_))) {
        any = true;
        let r = row(&f.title, &about(f, data));
        let tick = gtk::CheckButton::builder().valign(gtk::Align::Center).build();
        r.add_prefix(&tick);
        r.add_suffix(&gain(f.gain));
        r.set_activatable_widget(Some(&tick));
        let (chosen, review) = (chosen.clone(), review.clone());
        tick.connect_toggled(move |t| {
            let mut c = chosen.borrow_mut();
            if t.is_active() { c.insert(i) } else { c.remove(&i) };
            review.set_sensitive(!c.is_empty());
            review.set_label(&if c.is_empty() { "Review…".into() } else { format!("Review {}…", c.len()) });
        });
        files.add(&r);
    }
    if any {
        page.body.append(&files);
    }
    let (w, d) = (win.clone(), data.clone());
    review.connect_clicked(move |_| review_files(&w, &d, chosen.borrow().iter().copied().collect()));

    let settings = group("Settings on GitHub");
    settings.set_description(Some("Changed one at a time, after you confirm"));
    let mut any = false;
    for (i, f) in of(|k| matches!(k, FixKind::Setting(_))) {
        any = true;
        let r = row(&f.title, &about(f, data));
        r.add_suffix(&gain(f.gain));
        let b = gtk::Button::builder().label("Change…").valign(gtk::Align::Center).build();
        let (w, d) = (win.clone(), data.clone());
        b.connect_clicked(move |b| change_setting(&w, &d, i, b));
        r.add_suffix(&b);
        settings.add(&r);
    }
    if any {
        page.body.append(&settings);
    }

    let guides = group("By hand");
    guides.set_description(Some("These need your judgement, or access this account doesn't have"));
    let mut any = false;
    for (_, f) in of(|k| matches!(k, FixKind::Guide(_))) {
        any = true;
        let FixKind::Guide(how) = &f.kind else { continue };
        let r = row(&f.title, &format!("{}\n{how}", evidence(f, data)));
        r.add_suffix(&gain(f.gain));
        guides.add(&r);
    }
    if any {
        page.body.append(&guides);
    }
    if data.plan.is_empty() {
        page.body.append(&adw::StatusPage::builder().icon_name("object-select-symbolic").title("Nothing to fix").build());
    }
}

/// Whether this account may deliver file fixes to the target.
fn can_send(data: &Loaded) -> bool {
    data.snap.github.as_ref().is_none_or(|g| g.can_push && !g.archived)
}

fn evidence<'a>(f: &Fix, data: &'a Loaded) -> &'a str {
    data.critique.finding(&f.check).map_or("", |c| c.evidence.as_str())
}

fn about(f: &Fix, data: &Loaded) -> String {
    match &f.note {
        Some(n) => format!("{}\n{n}", evidence(f, data)),
        None => evidence(f, data).into(),
    }
}

fn review_files(win: &Rc<Window>, data: &Arc<Loaded>, ids: Vec<usize>) {
    let pick = |d: &Loaded, ids: &[usize]| -> Vec<Fix> { ids.iter().map(|i| d.plan[*i].clone()).collect() };
    let fixes = pick(data, &ids);
    let edits = match combine(&data.snap, &fixes.iter().collect::<Vec<_>>()) {
        Ok(e) => e,
        Err(e) => return win.toast(&e.to_string()),
    };
    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).margin_top(12).margin_bottom(12).margin_start(12).margin_end(12).build();
    for e in &edits {
        body.append(&text(&format!("{} ({})", e.path, if e.before.is_some() { "edit" } else { "new" }), &["heading"]));
        body.append(&diff(e));
    }
    let scroll = gtk::ScrolledWindow::builder().child(&body).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();

    let local = matches!(data.snap.target, Target::Local { .. });
    let who = data.access.login.clone().unwrap_or_default();
    let (action, about) = if local {
        ("Write files", format!("Writes {} to {}. Nothing is committed.", count(edits.len()), data.snap.name))
    } else {
        ("Open pull request", format!("Opens one pull request on {} as {who}, with {}. Nothing is merged.", data.snap.name, count(edits.len())))
    };
    let about = if can_send(data) { about } else { format!("{who} can't push to {}, so this is only a preview.", data.snap.name) };
    let go = gtk::Button::builder().label(action).css_classes(["suggested-action"]).visible(can_send(data)).build();
    let bar = gtk::Box::builder().spacing(12).margin_top(10).margin_bottom(10).margin_start(12).margin_end(12).build();
    let label = text(&about, &["dim-label"]);
    label.set_hexpand(true);
    bar.append(&label);
    bar.append(&go);
    let view = adw::ToolbarView::builder().content(&scroll).build();
    view.add_top_bar(&adw::HeaderBar::builder().title_widget(&adw::WindowTitle::new("Review changes", "")).build());
    view.add_bottom_bar(&bar);
    let dialog = adw::Dialog::builder().title("Review changes").content_width(760).content_height(640).child(&view).build();

    let (w, d, dlg) = (win.clone(), data.clone(), dialog.clone());
    go.connect_clicked(move |b| {
        b.set_sensitive(false);
        dlg.set_can_close(false);
        let (w, d, dlg, b, label) = (w.clone(), d.clone(), dlg.clone(), b.clone(), label.clone());
        let fixes = pick(&d, &ids);
        glib::spawn_future_local(async move {
            let job = d.clone();
            let done = gio::spawn_blocking(move || apply_files(&job.snap, &job.access, &fixes.iter().collect::<Vec<_>>())).await;
            dlg.set_can_close(true);
            match done {
                Ok(Ok(Applied::PullRequest { url })) => {
                    dlg.close();
                    w.toast_link("Pull request opened", &url);
                }
                Ok(Ok(Applied::Files(f))) => {
                    dlg.close();
                    w.toast(&format!("Wrote {}", count(f.len())));
                    w.reload();
                }
                Ok(Err(e)) => {
                    b.set_sensitive(true);
                    label.set_label(&e.to_string());
                }
                Err(_) => label.set_label("Something went wrong; check the repository before trying again."),
            }
        });
    });
    dialog.present(Some(&win.root));
}

fn count(n: usize) -> String {
    format!("{n} file{}", if n == 1 { "" } else { "s" })
}

/// The file with added lines highlighted. Fixes only ever add lines.
fn diff(e: &FileEdit) -> gtk::ScrolledWindow {
    let w = code("");
    let Some(v) = w.child().and_downcast::<gtk::TextView>() else { return w };
    let b = v.buffer();
    let added = gtk::TextTag::builder().name("added").paragraph_background_rgba(&gtk::gdk::RGBA::new(0.2, 0.75, 0.35, 0.16)).build();
    b.tag_table().add(&added);
    let mut old = e.before.as_deref().unwrap_or("").lines().peekable();
    let mut lines = e.after.lines().peekable();
    while let Some(l) = lines.next() {
        let same = old.next_if_eq(&l).is_some();
        let end = if lines.peek().is_some() { "\n" } else { "" };
        let mut at = b.end_iter();
        let line = format!("{l}{end}");
        if same || e.before.is_none() { b.insert(&mut at, &line) } else { b.insert_with_tags(&mut at, &line, &[&added]) }
    }
    w
}

fn change_setting(win: &Rc<Window>, data: &Arc<Loaded>, i: usize, button: &gtk::Button) {
    let fix = &data.plan[i];
    let FixKind::Setting(s) = &fix.kind else { return };
    let who = data.access.login.clone().unwrap_or_default();
    let now = if s.current.is_empty() { "empty" } else { &s.current };
    let mut body = format!("On {} as {who}.\n\nNow: {now}", data.snap.name);
    if !s.editable {
        body.push_str(&format!("\nNew: {}", s.proposed));
    }
    if let Some(n) = &fix.note {
        body.push_str(&format!("\n\n{n}"));
    }
    let dialog = adw::AlertDialog::builder().heading(&fix.title).body(body).heading_use_markup(false).body_use_markup(false).build();
    dialog.add_responses(&[("cancel", "Cancel"), ("go", "Change on GitHub")]);
    dialog.set_response_appearance("go", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("cancel");
    let entry = gtk::Entry::builder().text(&s.proposed).build();
    entry.update_property(&[gtk::accessible::Property::Label("New value")]);
    if s.editable {
        dialog.set_extra_child(Some(&entry));
    }
    let (w, d, b) = (win.clone(), data.clone(), button.clone());
    glib::spawn_future_local(async move {
        if dialog.choose_future(Some(&w.root)).await != "go" {
            return;
        }
        b.set_sensitive(false);
        let value = entry.text().to_string();
        let job = d.clone();
        let done = gio::spawn_blocking(move || match &job.plan[i].kind {
            FixKind::Setting(s) => apply_setting(&job.snap, &job.access, s, &value),
            _ => Ok(()),
        })
        .await;
        match done {
            Ok(Ok(())) => {
                b.set_label("Changed");
                w.toast("Changed on GitHub");
            }
            Ok(Err(e)) => {
                b.set_sensitive(true);
                w.toast(&e.to_string());
            }
            Err(_) => w.toast("Something went wrong; check the setting on GitHub."),
        }
    });
}
