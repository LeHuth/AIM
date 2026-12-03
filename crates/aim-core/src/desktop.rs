//! Reading the `.desktop` file an AppImage ships and rewriting it so its `Exec=`
//! and `Icon=` lines point at the installed files.

use std::path::Path;

use crate::error::{Error, Result};

const MAIN_GROUP: &str = "Desktop Entry";
/// Actions ("New window", …) each have their own `Exec=` that must launch the same file.
const ACTION_GROUP_PREFIX: &str = "Desktop Action ";

/// The fields of the `[Desktop Entry]` group that AIM uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopEntry {
    pub name: String,
    pub comment: Option<String>,
    pub icon: Option<String>,
    pub startup_wm_class: Option<String>,
}

impl DesktopEntry {
    pub fn parse(text: &str) -> Result<DesktopEntry> {
        let mut entry = DesktopEntry {
            name: String::new(),
            comment: None,
            icon: None,
            startup_wm_class: None,
        };
        let mut in_main_group = false;
        for line in text.lines() {
            if let Some(group) = group_name(line) {
                in_main_group = group == MAIN_GROUP;
                continue;
            }
            let Some((key, value)) = key_value(line).filter(|_| in_main_group) else {
                continue;
            };
            let value = unescape(value);
            match key {
                "Name" => entry.name = value,
                "Comment" => entry.comment = Some(value),
                "Icon" => entry.icon = Some(value),
                "StartupWMClass" => entry.startup_wm_class = Some(value),
                _ => {}
            }
        }
        if entry.name.is_empty() {
            return Err(Error::InvalidDesktopFile(
                "the .desktop file has no Name in its [Desktop Entry] group".to_owned(),
            ));
        }
        Ok(entry)
    }
}

/// Points every `Exec=` (main group and actions) at `appimage` with `flags` in front of
/// the original arguments, and `Icon=` at `icon`. All other lines stay as they are.
pub fn rewrite(text: &str, appimage: &Path, flags: &[&str], icon: Option<&Path>) -> String {
    let mut program = escape(&exec_quote(&appimage.to_string_lossy()));
    for flag in flags {
        program.push(' ');
        program.push_str(flag);
    }
    let mut output = String::with_capacity(text.len() + 256);
    let mut group = String::new();
    for line in text.lines() {
        if let Some(name) = group_name(line) {
            group = name.to_owned();
        }
        let in_launch_group = group == MAIN_GROUP || group.starts_with(ACTION_GROUP_PREFIX);
        let rewritten = match key_value(line).filter(|_| in_launch_group) {
            Some(("Exec", value)) => Some(format!("Exec={}", replace_program(value, &program))),
            Some(("TryExec", _)) => {
                Some(format!("TryExec={}", escape(&appimage.to_string_lossy())))
            }
            Some(("Icon", _)) if group == MAIN_GROUP => {
                icon.map(|icon| format!("Icon={}", escape(&icon.to_string_lossy())))
            }
            _ => None,
        };
        output.push_str(rewritten.as_deref().unwrap_or(line));
        output.push('\n');
    }
    output
}

fn group_name(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
}

/// `Key=Value`, without localized keys such as `Name[de]`.
fn key_value(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    if line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim_end(), value.trim_start()))
}

/// Replaces the program of an `Exec=` value and keeps its arguments. A leading
/// `env VAR=value …` stays in front of the program.
fn replace_program(value: &str, program: &str) -> String {
    let tokens = token_spans(value);
    let mut index = 0;
    if tokens
        .first()
        .is_some_and(|&(start, end)| &value[start..end] == "env")
    {
        index = 1;
        while tokens
            .get(index)
            .is_some_and(|&(start, end)| value[start..end].contains('='))
        {
            index += 1;
        }
    }
    match tokens.get(index) {
        Some(&(start, end)) => format!("{}{}{}", &value[..start], program, &value[end..]),
        None => format!("{value} {program}").trim_start().to_owned(),
    }
}

/// Byte ranges of the space-separated tokens of an `Exec=` value. A token in double
/// quotes may contain spaces and backslash-escaped characters.
fn token_spans(value: &str) -> Vec<(usize, usize)> {
    let bytes = value.as_bytes();
    let mut spans = Vec::new();
    let mut position = 0;
    while position < bytes.len() {
        if bytes[position] == b' ' {
            position += 1;
            continue;
        }
        let start = position;
        let mut in_quotes = false;
        while position < bytes.len() && (in_quotes || bytes[position] != b' ') {
            match bytes[position] {
                b'\\' => position += 1,
                b'"' => in_quotes = !in_quotes,
                _ => {}
            }
            position += 1;
        }
        let end = position.min(bytes.len());
        spans.push((start, end));
    }
    spans
}

/// Quotes one `Exec=` argument as the Desktop Entry spec requires; `%` is the field-code marker.
fn exec_quote(argument: &str) -> String {
    let mut quoted = String::from("\"");
    for character in argument.chars() {
        match character {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

/// The string-value escaping that applies to every value, on top of the `Exec=` quoting.
fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
}

fn unescape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => output.push(' '),
            Some('n') => output.push('\n'),
            Some('t') => output.push('\t'),
            Some('r') => output.push('\r'),
            Some(other) => output.push(other),
            None => output.push('\\'),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
[Desktop Entry]
Name=Obsidian
Name[de]=Obsidian DE
Comment=Knowledge base
Exec=AppRun --no-sandbox %U
TryExec=obsidian
Icon=obsidian
StartupWMClass=obsidian
Actions=new;

[Desktop Action new]
Name=New window
Exec=obsidian --new-window
Icon=other
";

    #[test]
    fn reads_the_main_group_only() {
        let entry = DesktopEntry::parse(SAMPLE).unwrap();
        assert_eq!(entry.name, "Obsidian");
        assert_eq!(entry.comment.as_deref(), Some("Knowledge base"));
        assert_eq!(entry.icon.as_deref(), Some("obsidian"));
        assert_eq!(entry.startup_wm_class.as_deref(), Some("obsidian"));
    }

    #[test]
    fn a_file_without_name_is_rejected() {
        assert!(DesktopEntry::parse("[Desktop Entry]\nExec=app\n").is_err());
    }

    #[test]
    fn rewrites_exec_in_every_group_and_icon_in_the_main_group() {
        let rewritten = rewrite(
            SAMPLE,
            Path::new("/home/me/Applications/obsidian.AppImage"),
            &["--appimage-extract-and-run"],
            Some(Path::new("/home/me/icons/obsidian.png")),
        );
        assert!(rewritten.contains(
            "\nExec=\"/home/me/Applications/obsidian.AppImage\" --appimage-extract-and-run --no-sandbox %U\n"
        ));
        assert!(rewritten.contains(
            "\nExec=\"/home/me/Applications/obsidian.AppImage\" --appimage-extract-and-run --new-window\n"
        ));
        assert!(rewritten.contains("\nTryExec=/home/me/Applications/obsidian.AppImage\n"));
        assert!(rewritten.contains("\nIcon=/home/me/icons/obsidian.png\n"));
        // The action's own icon is not the app icon.
        assert!(rewritten.contains("\nIcon=other\n"));
        assert!(rewritten.contains("\nName[de]=Obsidian DE\n"));
    }

    #[test]
    fn keeps_an_env_prefix_and_replaces_a_quoted_program() {
        assert_eq!(
            replace_program("env A=1 B=\"x y\" \"/opt/my app/run\" %F", "\"/new\""),
            "env A=1 B=\"x y\" \"/new\" %F"
        );
        assert_eq!(replace_program("app", "\"/new\""), "\"/new\"");
    }

    #[test]
    fn quotes_special_characters_in_the_path() {
        assert_eq!(exec_quote("/a b/100%/$x\"y"), "\"/a b/100%%/\\$x\\\"y\"");
        assert_eq!(escape(&exec_quote("/a\\b")), "\"/a\\\\\\\\b\"");
    }

    #[test]
    fn unescapes_values() {
        assert_eq!(unescape("a\\sb\\\\c"), "a b\\c");
    }
}
