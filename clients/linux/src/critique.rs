use crate::widgets::*;
use adw::prelude::*;
use krit_core::*;

pub fn fill(page: &Page, c: &Critique) {
    page.clear();
    let body = &page.body;

    let head = gtk::Box::builder().spacing(18).build();
    let tone = match c.score.round() as i64 {
        85.. => "good",
        70.. => "fair",
        _ => "poor",
    };
    head.append(&gtk::Label::builder().label(&c.grade).css_classes(["grade", tone]).valign(gtk::Align::Center).build());
    let about = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).hexpand(true).valign(gtk::Align::Center).build();
    about.append(&text(&c.name, &["title-2"]));
    about.append(&text(&c.summary, &["dim-label"]));
    let t = &c.tally;
    let mut counts = format!("{} pass · {} partial · {} fail", t.pass, t.partial, t.fail);
    if t.unknown > 0 {
        counts.push_str(&format!(" · {} unknown", t.unknown));
    }
    if t.not_applicable > 0 {
        counts.push_str(&format!(" · {} not for private repos", t.not_applicable));
    }
    about.append(&text(&counts, &["dim-label", "caption"]));
    head.append(&about);
    let score = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).build();
    score.append(&gtk::Label::builder().label(format!("{:.0}/100", c.score)).css_classes(["title-1", "numeric"]).build());
    score.append(&gtk::Label::builder().label(&c.grade_label).css_classes(["dim-label"]).build());
    head.append(&score);
    body.append(&head);

    for w in &c.warnings {
        body.append(&text(w, &["dim-label"]));
    }

    let pillars = group("Pillars");
    pillars.set_description(Some(&format!("Weighed as: {}", gtk::glib::markup_escape_text(&c.archetype.name))));
    for p in &c.pillars {
        let r = row(&p.pillar.name, &format!("Weight {:.0}", p.weight));
        let bar = gtk::LevelBar::builder().min_value(0.0).max_value(100.0).value(p.percent.unwrap_or(0.0)).width_request(180).valign(gtk::Align::Center).build();
        // The default offsets recolour the bar at low values, which reads as an error.
        for o in [gtk::LEVEL_BAR_OFFSET_LOW, gtk::LEVEL_BAR_OFFSET_HIGH, gtk::LEVEL_BAR_OFFSET_FULL] {
            bar.remove_offset_value(Some(o));
        }
        r.add_suffix(&bar);
        let pct = p.percent.map_or("?".into(), |x| format!("{x:.0}%"));
        r.add_suffix(&gtk::Label::builder().label(pct).width_chars(5).xalign(1.0).css_classes(["numeric"]).build());
        pillars.add(&r);
    }
    body.append(&pillars);

    let list = |title: &str, about: &str, ids: &[String]| {
        if ids.is_empty() {
            return;
        }
        let g = group(title);
        g.set_description(Some(about));
        for f in ids.iter().take(6).filter_map(|id| c.finding(id)) {
            g.add(&finding(f));
        }
        body.append(&g);
    };
    list("Quick wins", "Under 15 minutes each, most valuable first", &c.quick_wins);
    list("Strengths", "The most valuable checks this repository already passes", &c.strengths);

    let all = group("Every check");
    for p in &c.pillars {
        let mine: Vec<&Finding> = c.findings.iter().filter(|f| f.check.pillar == p.pillar.id).collect();
        let passed = mine.iter().filter(|f| f.status == Status::Pass).count();
        let e = expander(&p.pillar.name, &format!("{passed} of {} pass", mine.len()));
        for f in mine {
            e.add_row(&finding(f));
        }
        all.add(&e);
    }
    body.append(&all);
}

fn finding(f: &Finding) -> adw::ActionRow {
    let r = row(&f.check.title, &f.evidence);
    r.add_prefix(&status_icon(f.status));
    r.add_suffix(&gain(f.gain));
    r.set_tooltip_text(Some(&f.check.tip));
    r
}
