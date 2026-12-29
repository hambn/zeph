//! Plasma's shortcut service.

use crate::linux::bus::{Bus, V, s};
use host::keys::{Action, Code, Shortcuts};
use std::time::{Duration, Instant};

const SHORTCUTS: &str = "org.kde.kglobalaccel";

pub struct Keys(Bus);

impl Shortcuts for Keys {
    fn desktop(&self) -> &'static str {
        "KDE"
    }

    fn takes_held(&self) -> bool {
        true
    }

    fn keys(&mut self, a: &Action) -> Vec<Code> {
        call(&mut self.0, "shortcutKeys", &[id(a)]).ok().and_then(|r| Some(codes(r.first()?))).unwrap_or_default()
    }

    fn owner(&mut self, c: Code) -> Option<Action> {
        // Only those that have exactly this one.
        let r = call(&mut self.0, "globalShortcutsByKey", &[sequence(c), V::Struct(vec![V::I32(0)])]).ok()?;
        let t = r.first()?.list().first()?.list().iter().map(|v| v.str().to_string()).collect::<Vec<_>>();
        Some(Action { action: t.first()?.clone(), action_name: t.get(1)?.clone(), program: t.get(2)?.clone(), program_name: t.get(3)?.clone() })
    }

    fn set(&mut self, a: &Action, keys: &[Code], _run: &str) -> Result<(), String> {
        let v = V::Arr("(ai)".into(), keys.iter().map(|k| sequence(*k)).collect());
        if a.program == "zeph.desktop" {
            // The service reads the program's menu entry on this. It looks for
            // new ones every 1.5 s at most, so one just written can take a while.
            let end = Instant::now() + Duration::from_secs(4);
            loop {
                call(&mut self.0, "doRegister", &[id(a)])?;
                if call(&mut self.0, "getComponent", &[s(&a.program)]).is_ok() || Instant::now() > end {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            // Present, and these keys instead of any it remembers.
            // Without the first, a new action works from the next login.
            call(&mut self.0, "setShortcutKeys", &[id(a), v, V::U32(2 | 4)])?;
        } else {
            call(&mut self.0, "setForeignShortcutKeys", &[id(a), v])?;
        }
        let mut now = self.keys(a);
        let mut want = keys.to_vec();
        (now.sort(), want.sort());
        if now == want { Ok(()) } else { Err("the desktop did not accept that key".into()) }
    }

    fn forget(&mut self, a: &Action) {
        let _ = self.set(a, &[], "");
        let _ = call(&mut self.0, "unregister", &[s(&a.program), s(&a.action)]);
    }
}

/// Plasma's service, if it is there.
pub fn shortcuts() -> Option<Keys> {
    let mut b = Bus::session().ok()?;
    b.names().iter().any(|n| n == SHORTCUTS).then_some(Keys(b))
}

pub(super) fn call(b: &mut Bus, member: &str, args: &[V]) -> Result<Vec<V>, String> {
    b.call(SHORTCUTS, "/kglobalaccel", "org.kde.KGlobalAccel", member, args).map_err(|e| e.to_string())
}

/// An action as the service names it.
pub(super) fn id(a: &Action) -> V {
    V::Arr("s".into(), [&a.program, &a.action, &a.program_name, &a.action_name].map(|t| s(t)).to_vec())
}

fn sequence(c: Code) -> V {
    V::Struct(vec![V::Arr("i".into(), vec![V::I32(c), V::I32(0), V::I32(0), V::I32(0)])])
}

fn codes(v: &V) -> Vec<Code> {
    v.list().iter().filter_map(|q| q.list().first()?.list().first()?.num()).map(|n| n as Code).filter(|c| *c != 0).collect()
}
