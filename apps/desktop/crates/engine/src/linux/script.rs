//! What an extension is started with, and the one to begin with.

use std::path::Path;

pub const FILE: &str = "run.sh";

/// What runs this file: here every program says so itself.
pub fn with(_: &Path) -> Vec<String> {
    Vec::new()
}

/// Let a new file be started.
pub fn allow(file: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))
}

pub const TEXT: &str = r#"#!/bin/sh
# Zeph starts this with what was typed as "$1", and lists what it prints.
# Each line has three parts with a tab between them:
#
#   title    a note below it    what Enter does
#
# Enter can do one of these; without a third part it copies the title:
#   copy:TEXT       copy a text
#   open:ADDRESS    open a page or a file
#   type:TEXT       put a text in the search field
#   do:WORD         start this again with "do" as "$1" and WORD as "$2"
#
# Any language works. It has 8 seconds to answer.

if [ "$1" = "do" ]; then
    echo "Done: $2"
    exit
fi

upper=$(printf '%s' "$1" | tr '[:lower:]' '[:upper:]')
printf '%s\tIn capitals\tcopy:%s\n' "$upper" "$upper"
printf '%s letters\tHow long it is\n' "${#1}"
printf 'Say it\tCalls this extension again\tdo:%s\n' "$1"
"#;
