use crate::widgets::Page;
use crate::{account, critique, fixes, reference};
use adw::prelude::*;
use gtk::{gio, glib};
use krit_core::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// One finished critique and what it was made from.
pub struct Loaded {
    pub snap: Snapshot,
    pub access: Access,
    pub critique: Critique,
    pub plan: Vec<Fix>,
}

pub struct Window {
    pub root: adw::ApplicationWindow,
    pub fixes: Page,
    critique: Page,
    results: [gtk::Stack; 2],
    status: [adw::StatusPage; 2],
    toasts: adw::ToastOverlay,
    entry: gtk::Entry,
    kind: gtk::DropDown,
    account: gtk::DropDown,
    accounts: RefCell<Vec<Account>>,
    data: RefCell<Option<Arc<Loaded>>>,
    /// Goes up with each request, so a slow old answer can't replace a newer one.
    turn: Cell<u32>,
}

pub fn open(app: &adw::Application, target: Option<String>) {
    let entry = gtk::Entry::builder().placeholder_text("owner/repo, a GitHub URL or a folder").hexpand(true).activates_default(false).build();
    let folder = gtk::Button::builder().icon_name("folder-open-symbolic").tooltip_text("Choose a folder").build();
    let go = gtk::Button::builder().label("Critique").css_classes(["suggested-action"]).build();
    let mut kinds = vec!["Detect kind"];
    kinds.extend(knowledge::archetypes().iter().map(|a| a.name.as_str()));
    let kind = gtk::DropDown::from_strings(&kinds);
    kind.set_tooltip_text(Some("Kind of repository, which sets the weights"));
    let sign_in = account::button();
    let account = gtk::DropDown::from_strings(&["Any account"]);
    account.set_tooltip_text(Some("GitHub account to read and apply with"));

    let bar = gtk::Box::builder().spacing(8).margin_top(8).margin_bottom(8).margin_start(12).margin_end(12).build();
    bar.append(&entry);
    bar.append(&folder);
    bar.append(&kind);
    bar.append(&account);
    bar.append(&go);

    let (critique, fixes) = (Page::new(), Page::new());
    let status = [(); 2].map(|_| adw::StatusPage::new());
    let results = [&critique, &fixes].map(|p| {
        let s = gtk::Stack::new();
        s.add_named(&p.root, Some("page"));
        s
    });
    for (s, st) in results.iter().zip(&status) {
        s.add_named(st, Some("status"));
        s.set_visible_child_name("status");
    }
    let stack = adw::ViewStack::new();
    stack.add_titled_with_icon(&results[0], Some("critique"), "Critique", "view-list-symbolic");
    stack.add_titled_with_icon(&results[1], Some("fixes"), "Fixes", "document-edit-symbolic");
    stack.add_titled_with_icon(&reference::rubric().root, Some("rubric"), "Rubric", "view-grid-symbolic");
    stack.add_titled_with_icon(&reference::matrix().root, Some("free"), "Free tier", "dialog-information-symbolic");
    stack.add_titled_with_icon(&reference::patterns().root, Some("patterns"), "Patterns", "edit-copy-symbolic");
    let switcher = adw::ViewSwitcher::builder().stack(&stack).policy(adw::ViewSwitcherPolicy::Wide).build();

    let view = adw::ToolbarView::builder().content(&stack).build();
    let header = adw::HeaderBar::builder().title_widget(&switcher).build();
    header.pack_end(&sign_in);
    view.add_top_bar(&header);
    view.add_top_bar(&bar);
    // The bar is about one repository; the last three pages aren't.
    stack.connect_visible_child_name_notify(move |s| {
        bar.set_visible(matches!(s.visible_child_name().as_deref(), Some("critique" | "fixes")));
    });
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&view));
    let root = adw::ApplicationWindow::builder().application(app).title("gh-krit").default_width(1000).default_height(760).content(&toasts).build();

    let win = Rc::new(Window {
        root,
        fixes,
        critique,
        results,
        status,
        toasts,
        entry,
        kind,
        account,
        accounts: RefCell::default(),
        data: RefCell::default(),
        turn: Cell::new(0),
    });
    win.say("system-search-symbolic", "Critique a repository", "Type owner/repo, paste a GitHub URL, or choose a folder.");

    let w = win.clone();
    win.entry.connect_activate(move |_| w.reload());
    let w = win.clone();
    go.connect_clicked(move |_| w.reload());
    let w = win.clone();
    win.kind.connect_selected_notify(move |_| w.reweigh());
    let w = win.clone();
    folder.connect_clicked(move |_| {
        let w = w.clone();
        glib::spawn_future_local(async move {
            let picked = gtk::FileDialog::builder().title("Choose a folder").build().select_folder_future(Some(&w.root)).await;
            if let Some(path) = picked.ok().and_then(|f| f.path()) {
                w.entry.set_text(&path.to_string_lossy());
                w.reload();
            }
        });
    });
    let w = win.clone();
    sign_in.connect_clicked(move |b| account::clicked(&w, b));
    win.load_accounts(false);
    win.root.present();
    if let Some(t) = target {
        win.entry.set_text(&t);
        win.reload();
    }
}

impl Window {
    fn say(&self, icon: &str, title: &str, about: &str) {
        for (st, s) in self.status.iter().zip(&self.results) {
            st.set_paintable(gtk::gdk::Paintable::NONE);
            st.set_icon_name(Some(icon));
            st.set_title(title);
            st.set_description(Some(&glib::markup_escape_text(about)));
            s.set_visible_child_name("status");
        }
    }

    pub fn toast(&self, message: &str) {
        self.toasts.add_toast(adw::Toast::builder().title(message).use_markup(false).timeout(6).build());
    }

    pub fn toast_link(self: &Rc<Self>, message: &str, url: &str) {
        let t = adw::Toast::builder().title(message).use_markup(false).button_label("Open").timeout(0).build();
        let (w, url) = (self.clone(), url.to_string());
        t.connect_button_clicked(move |_| gtk::UriLauncher::new(&url).launch(Some(&w.root), gio::Cancellable::NONE, |_| ()));
        self.toasts.add_toast(t);
    }

    /// Fills the list of accounts, and selects the browser sign-in if asked.
    pub fn load_accounts(self: &Rc<Self>, select_browser: bool) {
        let w = self.clone();
        glib::spawn_future_local(async move {
            // Folders work without an account, so a failure here only matters once GitHub is needed.
            let all = gio::spawn_blocking(accounts).await.ok().and_then(Result::ok).unwrap_or_default();
            let mut names = vec!["Any account".to_string()];
            names.extend(all.iter().map(|a| match a.source {
                Source::Gh => a.login.clone(),
                Source::Browser => format!("{} (browser)", a.login),
            }));
            w.account.set_model(Some(&gtk::StringList::new(&names.iter().map(String::as_str).collect::<Vec<_>>())));
            let browser = all.iter().position(|a| a.source == Source::Browser);
            w.accounts.replace(all);
            if let (true, Some(i)) = (select_browser, browser) {
                w.account.set_selected(i as u32 + 1);
            }
        });
    }

    pub fn browser_login(&self) -> Option<String> {
        self.accounts.borrow().iter().find(|a| a.source == Source::Browser).map(|a| a.login.clone())
    }

    fn archetype(&self) -> Option<&'static str> {
        let i = self.kind.selected().checked_sub(1)?;
        knowledge::archetypes().get(i as usize).map(|a| a.id.as_str())
    }

    /// Reads the repository again and shows the result.
    pub fn reload(self: &Rc<Self>) {
        let input = self.entry.text().to_string();
        let target = match Target::parse(&input) {
            Ok(t) => t,
            Err(e) => return self.toast(&e.to_string()),
        };
        let login = self.account.selected().checked_sub(1).and_then(|i| self.accounts.borrow().get(i as usize).map(Account::id));
        let kind = self.archetype();
        let turn = self.turn.get() + 1;
        self.turn.set(turn);
        self.data.replace(None);
        self.say("", "Reading…", &input);
        for st in &self.status {
            st.set_paintable(Some(&adw::SpinnerPaintable::new(Some(st))));
        }
        let w = self.clone();
        glib::spawn_future_local(async move {
            let done = gio::spawn_blocking(move || -> Result<Loaded> {
                let access = match (&login, &target) {
                    (Some(l), Target::GitHub { .. }) => Access::account(l)?,
                    _ => Access::choose(&target, false)?,
                };
                let snap = read(&target, &access)?;
                let critique = krit_core::critique(&snap, kind)?;
                let plan = plan(&snap, &critique);
                Ok(Loaded { snap, access, critique, plan })
            })
            .await;
            if w.turn.get() != turn {
                return;
            }
            match done {
                Ok(Ok(d)) => {
                    w.show(d);
                    // The kind may have been changed while this was loading.
                    if w.archetype() != kind {
                        w.reweigh();
                    }
                }
                Ok(Err(e)) => w.say("dialog-warning-symbolic", "That didn't work", &e.to_string()),
                Err(_) => w.say("dialog-warning-symbolic", "That didn't work", "The engine stopped unexpectedly."),
            }
        });
    }

    /// Scores what was already read with other weights.
    fn reweigh(self: &Rc<Self>) {
        let Some(old) = self.data.borrow().clone() else { return };
        if let Ok(critique) = krit_core::critique(&old.snap, self.archetype()) {
            let plan = plan(&old.snap, &critique);
            self.show(Loaded { snap: old.snap.clone(), access: old.access.clone(), critique, plan });
        }
    }

    fn show(self: &Rc<Self>, d: Loaded) {
        let d = Arc::new(d);
        critique::fill(&self.critique, &d.critique);
        fixes::fill(self, &d);
        self.data.replace(Some(d));
        for s in &self.results {
            s.set_visible_child_name("page");
        }
    }
}
