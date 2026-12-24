//! Small pieces the pages share.

use adw::prelude::*;
use krit_core::Status;

const CSS: &str = "
.grade { font-size: 34px; font-weight: 800; min-width: 76px; min-height: 76px; border-radius: 18px; }
.grade.good { background: alpha(@success_color, .15); color: @success_color; }
.grade.fair { background: alpha(@accent_color, .15); color: @accent_color; }
.grade.poor { background: alpha(@warning_color, .15); color: @warning_color; }
.code { padding: 12px; font-family: monospace; font-size: .92em; }
";

pub fn load_css() {
    let css = gtk::CssProvider::new();
    css.load_from_string(CSS);
    if let Some(d) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&d, &css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

/// A row with plain text. Never markup: titles and evidence quote other people's repositories.
pub fn row(title: &str, subtitle: &str) -> adw::ActionRow {
    let r = adw::ActionRow::builder().use_markup(false).title_lines(2).build();
    r.set_title(title);
    r.set_subtitle(subtitle);
    r
}

pub fn expander(title: &str, subtitle: &str) -> adw::ExpanderRow {
    let r = adw::ExpanderRow::builder().use_markup(false).build();
    r.set_title(title);
    r.set_subtitle(subtitle);
    r
}

pub fn group(title: &str) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::new();
    // Group titles are always markup.
    g.set_title(&gtk::glib::markup_escape_text(title));
    g
}

pub fn text(s: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::builder().label(s).xalign(0.0).wrap(true).css_classes(classes.to_vec()).build();
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l
}

pub fn gain(points: f64) -> gtk::Label {
    let shown = if points >= 0.05 { format!("+{points:.1}") } else { String::new() };
    gtk::Label::builder().label(shown).css_classes(["numeric", "success"]).valign(gtk::Align::Center).build()
}

pub fn status_icon(s: Status) -> gtk::Image {
    let (icon, class, label) = match s {
        Status::Pass => ("object-select-symbolic", "success", "Pass"),
        Status::Partial => ("content-loading-symbolic", "warning", "Partial"),
        Status::Fail => ("window-close-symbolic", "error", "Fail"),
        Status::Unknown => ("dialog-question-symbolic", "dim-label", "Unknown"),
        Status::NotApplicable => ("list-remove-symbolic", "dim-label", "Doesn't count here"),
    };
    let i = gtk::Image::builder().icon_name(icon).css_classes([class]).tooltip_text(label).build();
    i.update_property(&[gtk::accessible::Property::Label(label)]);
    i
}

pub fn code(s: &str) -> gtk::ScrolledWindow {
    let v = gtk::TextView::builder().editable(false).monospace(true).cursor_visible(false).css_classes(["code"]).build();
    v.buffer().set_text(s);
    gtk::ScrolledWindow::builder()
        .child(&v)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .css_classes(["card"])
        .overflow(gtk::Overflow::Hidden)
        .build()
}

/// A scrolling page of centred sections, emptied and refilled when the data changes.
#[derive(Clone)]
pub struct Page {
    pub root: gtk::ScrolledWindow,
    pub body: gtk::Box,
}

impl Page {
    pub fn new() -> Page {
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(24)
            .margin_top(24)
            .margin_bottom(32)
            .margin_start(16)
            .margin_end(16)
            .build();
        let clamp = adw::Clamp::builder().maximum_size(880).child(&body).build();
        let root = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&clamp).build();
        Page { root, body }
    }

    pub fn clear(&self) {
        while let Some(c) = self.body.first_child() {
            self.body.remove(&c);
        }
    }
}
