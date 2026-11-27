//! Índice de aplicativos `.desktop` e busca fuzzy (M6-01).
//! Parser puro + descoberta em `$XDG_DATA_DIRS/applications`.

use std::{fs, path::PathBuf};

use serde::Serialize;

/// Entrada pública do `AppEntry` da spec (mais `exec`, usado no launch).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub categories: Vec<String>,
    pub exec: String,
}

/// Diretórios de dados XDG (com fallback padrão).
pub fn data_dirs() -> Vec<PathBuf> {
    let raw =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
    let mut dirs: Vec<PathBuf> = raw
        .split(':')
        .filter(|part| !part.is_empty())
        .map(PathBuf::from)
        .collect();
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share"));
    }
    dirs
}

/// Parseia o conteúdo de um `.desktop`; retorna `None` para apps ocultos.
pub fn parse_desktop_content(id: &str, content: &str) -> Option<AppEntry> {
    let mut name = None;
    let mut icon = String::new();
    let mut exec = String::new();
    let mut categories = Vec::new();
    let mut hidden = false;
    let mut in_main = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_main = line == "[Desktop Entry]";
            continue;
        }
        if !in_main {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "Name" if name.is_none() => name = Some(value.to_owned()),
            "Icon" if icon.is_empty() => value.clone_into(&mut icon),
            "Exec" if exec.is_empty() => value.clone_into(&mut exec),
            "Categories" => {
                categories = value
                    .split(';')
                    .filter(|part| !part.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "NoDisplay" | "Hidden" if value.eq_ignore_ascii_case("true") => hidden = true,
            _ => {}
        }
    }
    if hidden {
        return None;
    }
    Some(AppEntry {
        id: id.to_owned(),
        name: name?,
        icon,
        categories,
        exec,
    })
}

/// Lê todos os `.desktop` dos diretórios XDG, sem duplicar ids.
pub fn load_index() -> Vec<AppEntry> {
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for dir in data_dirs() {
        let Ok(read_dir) = fs::read_dir(dir.join("applications")) else {
            continue;
        };
        for item in read_dir.flatten() {
            let path = item.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !seen.insert(id.to_owned()) {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(entry) = parse_desktop_content(id, &content) {
                entries.push(entry);
            }
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

fn subsequence_score(name: &str, query: &str) -> u32 {
    let mut chars = name.chars();
    let mut matched = 0;
    for query_char in query.chars() {
        for candidate in chars.by_ref() {
            if candidate.eq_ignore_ascii_case(&query_char) {
                matched += 1;
                break;
            }
        }
    }
    matched * 10
}

/// Busca fuzzy com score: prefixo > contém > subsequência > categoria.
pub fn search(entries: &[AppEntry], query: &str, limit: usize) -> Vec<AppEntry> {
    let query = query.trim();
    if query.is_empty() {
        return entries.iter().take(limit).cloned().collect();
    }
    let mut scored: Vec<(u32, usize, AppEntry)> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let lower = entry.name.to_ascii_lowercase();
            let needle = query.to_ascii_lowercase();
            let score = if lower.starts_with(&needle) {
                100
            } else if lower.contains(&needle) {
                70
            } else if subsequence_score(&lower, &needle) as usize >= needle.chars().count() * 10 {
                40
            } else if entry
                .categories
                .iter()
                .any(|category| category.to_ascii_lowercase().contains(&needle))
            {
                20
            } else {
                return None;
            };
            Some((score, index, entry.clone()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, entry)| entry)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entry() {
        let content =
            "[Desktop Entry]\nName=Foot\nExec=foot\nIcon=foot\nCategories=Terminal;Utility;\n";
        let entry = parse_desktop_content("foot.desktop", content).expect("entry");
        assert_eq!(entry.name, "Foot");
        assert_eq!(entry.exec, "foot");
        assert_eq!(entry.categories, vec!["Terminal", "Utility"]);
    }

    #[test]
    fn skips_hidden_entries_and_other_groups() {
        let content = "[Other]\nName=Ignored\n[Desktop Entry]\nName=Hidden\nHidden=true\n";
        assert!(parse_desktop_content("hidden.desktop", content).is_none());
    }

    #[test]
    fn fuzzy_search_ranks_prefix_first_and_limits() {
        let entries = vec![
            AppEntry {
                id: "a".into(),
                name: "Firefox".into(),
                icon: String::new(),
                categories: vec!["Web".into()],
                exec: "firefox".into(),
            },
            AppEntry {
                id: "b".into(),
                name: "Files".into(),
                icon: String::new(),
                categories: vec![],
                exec: "nautilus".into(),
            },
            AppEntry {
                id: "c".into(),
                name: "Fast Terminal".into(),
                icon: String::new(),
                categories: vec!["Utility".into()],
                exec: "foot".into(),
            },
        ];
        let result = search(&entries, "fi", 2);
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].id, "a"); // prefix "Fire..."
        assert_eq!(result[1].id, "b"); // prefix "Files"
        let result = search(&entries, "fa", 2);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "c"); // prefix "Fast Terminal"
    }
}
