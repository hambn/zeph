//! What an extension is started with, and the one to begin with.

use std::path::Path;

pub const FILE: &str = "run.ps1";

/// What runs this file; nothing in front of a program.
pub fn with(file: &Path) -> Vec<String> {
    let end = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let v: &[&str] = match end.as_str() {
        "ps1" => &["powershell.exe", "-NoProfile", "-NoLogo", "-ExecutionPolicy", "Bypass", "-File"],
        "py" => &["py.exe"],
        "js" => &["node.exe"],
        _ => &[],
    };
    v.iter().map(|s| s.to_string()).collect()
}

/// Let a new file be started: nothing to do here.
pub fn allow(_: &Path) -> std::io::Result<()> {
    Ok(())
}

pub const TEXT: &str = r#"# Zeph starts this with what was typed as $args[0], and lists what it prints.
# Each line has three parts with a tab between them:
#
#   title    a note below it    what Enter does
#
# Enter can do one of these; without a third part it copies the title:
#   copy:TEXT       copy a text
#   open:ADDRESS    open a page or a file
#   type:TEXT       put a text in the search field
#   do:WORD         start this again with "do" as $args[0] and WORD as $args[1]
#
# Any program works in place of this file. It has 8 seconds to answer.

[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$typed = "$($args[0])"

if ($typed -ceq "do") {
    "Done: $($args[1])"
    exit
}

$upper = $typed.ToUpper()
"$upper`tIn capitals`tcopy:$upper"
"$($typed.Length) letters`tHow long it is"
"Say it`tCalls this extension again`tdo:$typed"
"#;
