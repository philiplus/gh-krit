//! The pages that don't depend on a repository.

use crate::widgets::*;
use adw::prelude::*;
use krit_core::{Scope, knowledge};
use std::rc::Rc;

pub fn rubric() -> Page {
    let page = Page::new();
    let names: Vec<&str> = knowledge::archetypes().iter().map(|a| a.name.as_str()).collect();
    let pick = gtk::DropDown::from_strings(&names);
    pick.set_valign(gtk::Align::Center);
    let kind = row("Kind of repository", "");
    kind.add_suffix(&pick);
    let top = group("Weights");
    top.add(&kind);
    page.body.append(&top);

    let mut weights = Vec::new();
    for p in knowledge::pillars() {
        let checks: Vec<_> = knowledge::checks().iter().filter(|c| c.pillar == p.id).collect();
        let e = expander(&p.name, &format!("{} checks", checks.len()));
        let w = gtk::Label::builder().css_classes(["numeric"]).build();
        e.add_suffix(&w);
        weights.push((p.id.clone(), w));
        for c in checks {
            let mut about = format!("{}\n{}", c.tip, c.effort.label());
            if c.scope != Scope::All {
                about.push_str(&format!(" · {}", c.scope.label()));
            }
            let r = row(&c.title, &about);
            r.add_suffix(&gtk::Label::builder().label(c.points.to_string()).css_classes(["numeric", "dim-label"]).build());
            e.add_row(&r);
        }
        top.add(&e);
    }
    let show = Rc::new(move |i: u32| {
        let a = &knowledge::archetypes()[i as usize];
        kind.set_subtitle(&a.description);
        for (id, l) in &weights {
            l.set_label(&format!("{:.0}", a.weights[id]));
        }
    });
    show(0);
    pick.connect_selected_notify(move |d| show(d.selected()));
    page
}

pub fn matrix() -> Page {
    let page = Page::new();
    let g = group("What GitHub Free includes");
    g.set_description(Some("Public and private repositories get different things"));
    for m in knowledge::matrix() {
        let e = expander(&m.name, &m.category);
        for (title, body) in [("Public", &m.public), ("Private", &m.private), ("Free workaround", &m.workaround)] {
            e.add_row(&row(title, body));
        }
        g.add(&e);
    }
    page.body.append(&g);
    page
}

pub fn patterns() -> Page {
    let page = Page::new();
    for p in knowledge::patterns() {
        let g = group(&p.title);
        g.set_description(Some(&gtk::glib::markup_escape_text(&p.tag)));
        let copy = gtk::Button::builder().label("Copy").valign(gtk::Align::Center).build();
        copy.connect_clicked(|b| {
            b.clipboard().set_text(&p.code);
            b.set_label("Copied");
            let b = b.clone();
            gtk::glib::timeout_add_seconds_local_once(2, move || b.set_label("Copy"));
        });
        g.set_header_suffix(Some(&copy));
        g.add(&code(&p.code));
        page.body.append(&g);
    }
    page
}
