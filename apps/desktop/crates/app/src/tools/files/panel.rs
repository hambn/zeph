use crate::item::{Act, Art, Details, Icon, Row, action};
use crate::tools::ocr::acts::OcrAct;
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::ui::glyphs::Glyph;
use crate::ui::pics;
use engine::{dirs, mime, time};
use engine::files::{self, BIN, Item};
use host::Clip;

/// Applications for a file or for several, the default first.
fn openers(a: &App, items: &[Item]) -> Vec<usize> {
    let mut common: Option<Vec<usize>> = None;
    for i in items.iter().take(20) {
        let v: Vec<usize> = mime::openers(&a.world.apps, &i.path, i.dir).iter().filter_map(|p| a.world.apps.iter().position(|x| x.id == p.id)).collect();
        common = Some(match common {
            None => v,
            Some(c) => c.into_iter().filter(|x| v.contains(x)).collect(),
        });
    }
    common.unwrap_or_default()
}

/// A file or a folder.
pub fn details(a: &mut App, i: &Item, r: &Row, d: &mut Details) {
    let f = a.facts.as_ref().filter(|f| f.0 == i.path).and_then(|f| f.1.clone());
    let inside = a.browser.as_ref().is_some_and(|b| b.focus);
    // Work on what is chosen in the folder when that is where the keys go.
    let chosen: Vec<Item> = match &a.browser {
        Some(b) if b.focus => {
            if b.picked.is_empty() { b.items.get(b.at).cloned().into_iter().collect() } else { b.picked.iter().filter_map(|k| b.items.get(*k).cloned()).collect() }
        }
        _ => vec![i.clone()],
    };
    let apps = openers(a, &chosen);
    if !inside {
        a.openers = apps.iter().copied().take(5).collect();
    }
    if let Some(f) = &f {
        if let Some(b) = &a.browser {
            d.art = Art::Files;
            d.title = if b.dir == i.path { i.name.clone() } else { Item::new(b.dir.clone(), true).name };
            d.about = dirs::short(&b.dir);
        } else if i.dir {
            d.about = dirs::short(&i.path);
        } else if pics::has_photo(&i.path) {
            d.art = Art::Photo(i.path.clone());
        } else if !f.text.is_empty() {
            // What was found in a letter is read, not looked at.
            d.art = Art::Text(f.text.clone(), a.facts_at.is_none() || mime::is_text(&f.mime));
        }
        if !i.dir {
            d.facts.push(("Size".into(), files::size(f.size)));
            // Early, as below a picture there is room for three.
            let mut tags = f.tags.0.clone();
            tags.sort_by_key(|t| t.0);
            d.facts.extend(tags.into_iter().take(5).map(|(t, v)| (t.name().into(), v)));
            if f.lines > 0 {
                d.facts.push(("Lines".into(), f.lines.to_string()));
            }
            d.facts.push(("Changed".into(), time::ago(f.modified, &a.world.zone)));
            // Rows of what was found in it, or in its details, don't tell that.
            let first = if r.note == i.place() { d.facts.len() } else { 0 };
            d.facts.insert(first, ("Where".into(), i.place()));
            d.tags.push((Glyph::File, f.kind.clone(), None));
            // These narrow the search down to others like it.
            let end = i.name.rsplit_once('.').filter(|e| !e.0.is_empty() && e.1.len() < 9).map(|e| Filter::Ext(e.1.to_lowercase()));
            let place = i.path.rsplit_once('/').filter(|p| !p.0.is_empty()).map(|p| Filter::In(p.0.to_string()));
            for t in end.into_iter().chain(place).filter(|t| !a.filters.contains(t)) {
                d.tags.push((Glyph::Filter, t.label(), Some(Act::Filter(t))));
            }
        }
    } else if !i.dir {
        d.about = i.place();
    }
    offer(a, &chosen, &apps, inside, d);
    if a.world.usage.last(&r.id) > 0 {
        d.acts.push(action(Glyph::Close, "Forget how often it is used", "", Act::Forget(r.id.clone())));
    }
}

/// What was picked in the list.
pub fn many(a: &mut App) -> Details {
    let items = a.picks.items.clone();
    a.openers.clear();
    a.opener = None;
    let folders = items.iter().filter(|i| i.dir).count();
    let mut d = Details { art: Art::Stack(a.picks.icons()), title: format!("{} items", items.len()), about: String::new(), facts: Vec::new(), tags: Vec::new(), acts: Vec::new() };
    if let [one] = &items[..] {
        (d.title, d.about) = (one.name.clone(), one.place());
    } else {
        let mut names = items.iter().take(3).map(|i| i.name.clone()).collect::<Vec<_>>().join(", ");
        if items.len() > 3 {
            names += &format!(" and {} more", items.len() - 3);
        }
        d.about = names;
        if folders > 0 && folders < items.len() {
            d.facts = vec![("Files".into(), (items.len() - folders).to_string()), ("Folders".into(), folders.to_string())];
        }
    }
    let apps = openers(a, &items);
    offer(a, &items, &apps, false, &mut d);
    d
}

/// What can be done with one of them, or with several at once. `inside` is
/// for those of the folder shown beside the list.
fn offer(a: &App, chosen: &[Item], apps: &[usize], inside: bool, d: &mut Details) {
    if chosen.is_empty() {
        return;
    }
    let many = chosen.len() > 1;
    let one = &chosen[0];
    let paths: Vec<String> = chosen.iter().map(|c| c.path.clone()).collect();
    let label = |n: &str| if many { format!("{n} {} items", chosen.len()) } else { n.to_string() };
    let first = a.opener.and_then(|o| a.openers.get(o)).copied();
    match first.or(apps.first().copied()) {
        Some(p) => {
            let mut x = action(Glyph::Open, format!("{} with {}", label("Open"), a.world.apps[p].name), "Enter", if first.is_some() { Act::OpenWith(p, paths.clone()) } else { Act::Open(paths.clone()) });
            x.icon = Some(Icon::Theme(vec![a.world.apps[p].icon.clone()]));
            d.acts.push(x);
        }
        None => d.acts.push(action(Glyph::Open, label("Open"), "Enter", Act::Open(paths.clone()))),
    }
    if inside && one.dir && !many {
        d.acts.insert(0, action(Glyph::Folder, "Look inside", "Enter", Act::Browse(one.path.clone())));
    }
    if !many && !one.dir && pics::has_photo(&one.path) {
        d.acts.push(action(Glyph::Maximize, "Look closer", "Shift+Enter", Act::Look(one.path.clone())));
    }
    if !many && !one.dir && crate::models::ocr_enabled(&a.world.set) && is_ocr_candidate(&one.path) {
        d.acts.push(action(Glyph::Scan, "Read text (OCR)", "", Act::Ocr(OcrAct::File(one.path.clone()))));
    }
    d.acts.push(action(Glyph::Folder, "Show in folder", "Ctrl+Enter", Act::Reveal(paths.clone())));
    d.acts.push(action(Glyph::Copy, label("Copy"), "Ctrl+C", Act::Copy(Clip::Files(paths.clone()))));
    d.acts.push(action(Glyph::Text, if many { "Copy paths" } else { "Copy path" }, "Ctrl+Shift+C", Act::Copy(Clip::Text(paths.iter().map(|p| dirs::native(p)).collect::<Vec<_>>().join("\n")))));
    if !many {
        let dir = if one.dir { one.path.clone() } else { dirs::above(&one.path) };
        d.acts.push(action(Glyph::Terminal, "Open terminal here", "", Act::Terminal(dir)));
    }
    if one.dir && !many && a.tools.files.places.iter().any(|p| p.icon == "user-trash" && p.path == one.path) {
        d.acts.push(action(Glyph::Trash, format!("Empty the {BIN}"), "", Act::Confirm { ask: format!("Delete everything in the {BIN} for good?"), yes: "Empty it", act: Box::new(Act::EmptyTrash) }));
        return;
    }
    let ask = if many { format!("Move {} items to the {BIN}?", chosen.len()) } else { format!("Move “{}” to the {BIN}?", one.name) };
    d.acts.push(action(Glyph::Trash, format!("Move to {BIN}"), "Ctrl+Delete", Act::Confirm { ask, yes: "Move it", act: Box::new(Act::Trash(paths.clone())) }));
    let used = first.or(apps.first().copied());
    for p in apps.iter().filter(|p| Some(**p) != used).take(8) {
        let mut x = action(Glyph::Open, format!("Open with {}", a.world.apps[*p].name), "", Act::OpenWith(*p, paths.clone()));
        x.icon = Some(Icon::Theme(vec![a.world.apps[*p].icon.clone()]));
        d.acts.push(x);
    }
}

fn is_ocr_candidate(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "webp" | "gif" | "bmp"
            | "pdf"
            | "mp4" | "m4v" | "mov" | "mkv"
            | "docx" | "docm" | "pptx" | "pptm" | "ppsx" | "xlsx" | "xlsm" | "odt" | "odp" | "ods" | "epub"
    )
}
