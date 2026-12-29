//! Listing a Linux that runs inside Windows.
//!
//! Every file of it can be reached from Windows, but asking for each folder
//! takes a hundred times as long as there. So it lists them itself, with what
//! every Linux has, and what it says is made into lists here.

use super::index::{FILLED, OWN, PIECES, REST, SYSTEM};
use super::list::{self, Out, Part, Sort, UNKNOWN};
use std::io::{self, BufRead};
use std::path::Path;

/// Something for `sh`: list all folders, or only those for the first list.
pub fn script(all: bool) -> String {
    let path = |p: &str| format!("-path '{p}'");
    let mut skip: Vec<String> = PIECES.iter().map(|p| path(&format!("*{p}"))).collect();
    skip.extend(["/mnt/?*", "/proc", "/sys", "/dev", "/run", "/tmp", "/lost+found", "/var/lib/docker", "*/containers/storage/overlay"].map(path));
    if !all {
        skip.push("-name '.?*'".into());
        skip.extend(FILLED.map(|n| format!("-name '{n}'")));
        skip.extend(SYSTEM.iter().filter(|n| **n != "root").map(|n| path(&format!("/{n}"))));
    }
    // With "/" there are always two of them, so that each gets a headline.
    format!("cd / && export LC_ALL=C && exec nice -n 19 find / -xdev '(' {} ')' -prune -o -type d -exec sh -c 'exec ls -1Ap \"$@\" /' x '{{}}' + 2>/dev/null\n", skip.join(" -o "))
}

/// Whether a folder there is for the first list.
fn is_own(dir: &str) -> bool {
    let mut parts = dir.split('/').skip(1);
    let first = parts.next().unwrap_or("");
    let one = |p: &str| p.starts_with('.') || FILLED.contains(&p);
    first == "root" || !(SYSTEM.contains(&first) || one(first)) && !parts.any(one)
}

/// Make lists of what the script says, for folders that are here in `top`.
/// Gives how many there were; without any, the lists stay as they are.
pub fn read(said: impl BufRead, top: &str, base: &Path, name: &str, all: bool) -> io::Result<usize> {
    let mut own = Out::new(base, &format!("{name}-{OWN}"))?;
    let mut rest = Out::new(base, &format!("{name}-{REST}"))?;
    let (mut dir, mut names, mut count) = (None::<String>, Vec::new(), 0);
    let mut hand = |dir: &mut Option<String>, names: &mut Vec<u8>| -> io::Result<()> {
        let Some(d) = dir.take() else { return Ok(()) };
        // The top comes with every bunch.
        if d != "/" || count == 0 {
            count += 1;
            let path = format!("{top}{}", d.trim_end_matches('/'));
            let out = if is_own(&d) { &mut own } else { &mut rest };
            out.put(&Part { sort: Sort::Plain, dir: &path, time: UNKNOWN, names })?;
        }
        names.clear();
        Ok(())
    };
    let mut lines = said.split(b'\n');
    while let Some(l) = lines.next().transpose()? {
        // Not every name there is one that Windows can say.
        let Ok(l) = std::str::from_utf8(&l) else { continue };
        if l.is_empty() {
            continue;
        }
        if let Some(d) = l.strip_suffix(':').filter(|d| d.starts_with('/')) {
            hand(&mut dir, &mut names)?;
            dir = Some(d.into());
        } else if !l.starts_with('/') {
            let name = l.trim_end_matches('/');
            list::put_line(&mut names, name, name.len() < l.len(), name.starts_with('.'));
        }
    }
    hand(&mut dir, &mut names)?;
    if count > 0 {
        own.finish(&list::path(base, &format!("{name}-{OWN}")))?;
        if all {
            rest.finish(&list::path(base, &format!("{name}-{REST}")))?;
        }
    }
    Ok(count)
}

/// The names of a list for each such system that has one.
pub fn lists(base: &Path, which: &str) -> Vec<String> {
    let end = format!("-{which}.list");
    let one = |e: std::fs::DirEntry| e.file_name().to_str().filter(|n| n.starts_with("wsl-"))?.strip_suffix(&end).map(|n| format!("{n}-{which}"));
    std::fs::read_dir(base).into_iter().flatten().flatten().filter_map(one).collect()
}

/// What `wsl.exe` says, which is in the letters of Windows.
pub fn words(b: &[u8]) -> Vec<String> {
    let text = if b.contains(&0) {
        String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(b).into_owned()
    };
    text.lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').to_string()).filter(|l| !l.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_it_says_is_listed() {
        let base = std::env::temp_dir().join(format!("zeph-guest-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let said = "/:\nhome/\netc/\ninit\n\n/home:\nada/\n\n/home/ada:\n.zshrc\nnotes: a kite.md\nwork/\n\n/:\nhome/\n\n/home/ada/work:\n\n/etc:\nkite.conf\n\n/home/ada/.cfg:\nkite\n";
        assert_eq!(read(said.as_bytes(), "//wsl$/Arch", &base, "wsl-Arch", true).unwrap(), 6);
        assert_eq!((lists(&base, OWN), lists(&base, REST)), (vec!["wsl-Arch-own".to_string()], vec!["wsl-Arch-rest".to_string()]));
        let dirs = |which: &str| {
            let mut v = Vec::new();
            list::List::open(&list::path(&base, which)).unwrap().each(|p| v.push((p.dir.to_string(), String::from_utf8_lossy(p.names).into_owned()))).unwrap();
            v
        };
        let own = dirs("wsl-Arch-own");
        assert_eq!(own.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(), ["//wsl$/Arch", "//wsl$/Arch/home", "//wsl$/Arch/home/ada", "//wsl$/Arch/home/ada/work"]);
        assert_eq!(own[2].1, "F .zshrc\nf notes: a kite.md\nd work\n");
        assert_eq!(dirs("wsl-Arch-rest").len(), 2);
        // One that did not answer leaves everything as it was.
        assert_eq!(read(&b""[..], "//wsl$/Arch", &base, "wsl-Arch", true).unwrap(), 0);
        assert_eq!(dirs("wsl-Arch-own").len(), 4);
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn its_names_are_understood() {
        let wide: Vec<u8> = "Ubuntu\r\nmy Arch\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(words(&wide), ["Ubuntu", "my Arch"]);
        assert_eq!(words(b"Ubuntu\n"), ["Ubuntu"]);
    }

    /// The script itself, on this Linux, whose home may be another drive.
    /// Takes a while: `--ignored`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn the_script_runs() {
        use std::process::{Command, Stdio};
        for all in [false, true] {
            let begun = std::time::Instant::now();
            let base = std::env::temp_dir().join(format!("zeph-script-{}", std::process::id()));
            std::fs::create_dir_all(&base).unwrap();
            let mut c = Command::new("sh").arg("-c").arg(script(all).replace(" -xdev", "")).stdout(Stdio::piped()).spawn().unwrap();
            let n = read(io::BufReader::new(c.stdout.take().unwrap()), "//wsl$/Arch", &base, "wsl-Arch", all).unwrap();
            c.wait().unwrap();
            eprintln!("all: {all}, {n} folders in {:?}", begun.elapsed());
            assert!(n > 100);
            std::fs::remove_dir_all(base).unwrap();
        }
    }
}
