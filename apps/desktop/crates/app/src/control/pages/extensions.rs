//! Extensions: what is installed, and making one.

use crate::control::ControlApp;
use crate::control::act::open;
use crate::control::parts::{Control, Do, Group, Row};
use crate::item::Icon;
use crate::prefs;
use crate::ui::glyphs::Glyph;
use engine::{extend, files};

impl ControlApp {
    pub(in crate::control) fn extensions(&self) -> Vec<Group> {
        let mut rows = Vec::new();
        for (e, picture) in &self.good {
            let key = prefs::extension(&e.id);
            let note = format!("{}{}Type “{} …”", e.about, if e.about.is_empty() { "" } else { ". " }, e.keyword);
            let mut r = Row::new(&e.name, note.replace("..", "."), Control::Switch(key.clone())).reset(self.on(&key), Do::Reset(vec![key]));
            r.icon = Some(Icon::Theme(vec![e.icon.clone(), "application-x-addon".into(), "preferences-plugin".into()]));
            r.picture = picture.clone();
            if let Some(m) = self.owner(&e.keyword, "") {
                r.warn = format!("“{}” belongs to {m}, which comes first", e.keyword);
            }
            let ask = format!("Move “{}” to the {}?", e.name, files::BIN);
            rows.push(r.small(Glyph::Folder, Do::Open(e.dir.to_string_lossy().into_owned())).small(Glyph::Trash, Do::Ask(ask, "Remove", Box::new(Do::Drop(e.id.clone())))));
        }
        for (id, why) in &self.bad {
            let mut r = Row::line(Glyph::Puzzle, id, "");
            r.warn = why.clone();
            rows.push(r.small(Glyph::Folder, Do::Open(extend::home().join(id).to_string_lossy().into_owned())));
        }
        if rows.is_empty() {
            rows.push(Row::line(Glyph::Puzzle, "None yet", "An extension adds a keyword, and lists whatever its program answers"));
        }
        vec![
            Group { title: String::new(), rows },
            Group {
                title: "Add".into(),
                rows: vec![
                    Row::new("Fetch one", "From the address of a git repository", Control::Text("add.address".into(), "https://…")).button("Fetch", Do::Fetch),
                    Row::new("Write one", "Makes a small one that works, in any language you like, and opens its folder", Control::Text("add.name".into(), "Its name")).button("Create", Do::Create),
                ],
            },
            Group { title: String::new(), rows: vec![Row::line(Glyph::Lock, "Turn on only what you trust", "An extension is a program that may do all that you may. Each one stays off until you turn it on, and runs only when its keyword is typed.")] },
        ]
    }

    /// Make a small one that works, to change.
    pub(in crate::control) fn create(&mut self) {
        let name = self.drafts.remove("add.name").unwrap_or_default();
        match extend::create(&name) {
            Ok(dir) => {
                self.look_up();
                self.tell(format!("Made. Change “{}” in its folder to what you like", extend::FILE));
                open(&dir.to_string_lossy());
            }
            Err(e) => self.tell(format!("It could not be made: {e}")),
        }
    }

    pub(in crate::control) fn fetch(&mut self) {
        let address = self.drafts.get("add.address").cloned().unwrap_or_default();
        if address.is_empty() {
            return self.edit("add.address");
        }
        self.later("Fetching…", move || {
            let r = extend::add(&address);
            Box::new(move |a: &mut ControlApp| match r {
                Ok(_) => {
                    a.drafts.remove("add.address");
                    a.look_up();
                    a.tell("Fetched. Look at it, then turn it on");
                }
                Err(e) => a.tell(e),
            })
        });
    }

    pub(in crate::control) fn trash(&mut self, id: &str) {
        if let Some((e, _)) = self.good.iter().find(|e| e.0.id == id) {
            let dir = e.dir.to_string_lossy().into_owned();
            self.put(&prefs::extension(id), None);
            match files::trash(&dir) {
                Ok(()) => self.tell(format!("Moved to the {}", files::BIN)),
                Err(e) => self.tell(format!("It could not be moved: {e}")),
            }
            self.look_up();
        }
    }
}
