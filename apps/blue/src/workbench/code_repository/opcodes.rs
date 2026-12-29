//! Opcode names, categories and manual page names from the Csound manual, for
//! menu grouping and manual lookup. See `assets/csound-opcodes-NOTICE.txt`.
pub(super) mod menu;
pub(crate) mod scan;

pub(crate) use menu::{CatalogEntry, OpcodeCatalog};

use std::{cmp::Ordering, sync::LazyLock};

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: &'static str,
    /// Manual category, with levels separated by `:`.
    pub(crate) category: &'static str,
    /// Page under `opcodes/` at the manual address.
    pub(crate) page: &'static str,
}

const TABLE: &str = include_str!("../../../assets/csound-opcodes.tsv");

/// Every entry, ordered by name without case.
pub(super) fn all() -> &'static [Entry] {
    static ENTRIES: LazyLock<Vec<Entry>> = LazyLock::new(|| {
        TABLE
            .lines()
            .filter_map(|line| {
                let (name, rest) = line.split_once('\t')?;
                let (category, page) = rest.split_once('\t')?;
                Some(Entry {
                    name,
                    category,
                    page,
                })
            })
            .collect()
    });
    &ENTRIES
}

fn order(a: &str, b: &str) -> Ordering {
    let lower = |text: &str| text.to_ascii_lowercase();
    lower(a).cmp(&lower(b))
}

/// The entry for a name, ignoring case.
pub(crate) fn find(name: &str) -> Option<&'static Entry> {
    let entries = all();
    let index = entries.binary_search_by(|entry| order(entry.name, name));
    Some(&entries[index.ok()?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, env, fs, path::PathBuf};

    fn word(text: &str) -> bool {
        !text.is_empty() && text.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    }

    #[test]
    fn table_has_three_valid_fields_sorted_without_duplicates() {
        for line in TABLE.lines() {
            let fields: Vec<_> = line.split('\t').collect();
            let [name, category, page] = fields[..] else {
                panic!("not three fields: {line}");
            };
            assert!(word(name) && word(page), "{line}");
            assert!(
                !category.is_empty() && category.trim() == category,
                "{line}"
            );
        }
        assert_eq!(all().len(), TABLE.lines().count());
        for pair in all().windows(2) {
            assert_eq!(
                order(pair[0].name, pair[1].name),
                Ordering::Less,
                "{pair:?}"
            );
        }
    }

    #[test]
    fn lookup_ignores_case_and_follows_shared_pages() {
        assert_eq!(find("OSCIL").map(|e| e.name), Some("oscil"));
        assert_eq!(find("atsadd").map(|e| e.page), Some("ATSadd"));
        assert_eq!(find("chnseta").map(|e| e.page), Some("chnset"));
        assert_eq!(find("vaddi").map(|e| e.page), Some("vadd_i"));
        assert_eq!(find("not_an_opcode"), None);
        assert_eq!(find(""), None);
    }

    /// Names called in the `csound-orc` blocks of a page's Syntax section.
    fn called_names(page: &str) -> Vec<&str> {
        let (mut in_syntax, mut fence, mut names) = (false, None, Vec::new());
        for line in page.lines().map(str::trim) {
            if let Some(language) = line.strip_prefix("```") {
                fence = match fence {
                    None => Some(language.trim()),
                    Some(_) => None,
                };
            } else if fence.is_none() && line.starts_with("## ") {
                in_syntax = line.starts_with("## Syntax");
            } else if in_syntax && fence == Some("csound-orc") && !line.starts_with(['#', '$']) {
                let code = [";", "//", "/*"]
                    .iter()
                    .fold(line, |code, mark| code.split(mark).next().unwrap_or(""));
                for (end, _) in code.match_indices('(') {
                    let mut head = &code[..end];
                    for rate in [":a", ":k", ":i", ":S"] {
                        head = head.strip_suffix(rate).unwrap_or(head);
                    }
                    let start = head
                        .rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .map_or(0, |at| at + head[at..].chars().next().unwrap().len_utf8());
                    let name = &head[start..];
                    // `name` is the placeholder of the user-defined opcode form.
                    if word(name)
                        && !name.starts_with(|c: char| c.is_ascii_digit())
                        && !head[..start].ends_with('.')
                        && name != "name"
                    {
                        names.push(name);
                    }
                }
            }
        }
        names
    }

    /// A page names its opcode in its heading; the metadata `id` gives the
    /// preferred case. Other names come from an older underscore spelling in
    /// the file name and from the calls in its syntax. A name claimed by
    /// several pages goes to the page named after it.
    fn extract(checkout: &std::path::Path) -> String {
        let mut paths: Vec<PathBuf> = fs::read_dir(checkout.join("docs/opcodes"))
            .expect("manual opcode pages")
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "md"))
            .collect();
        paths.sort();
        // Lowercase name to (rank, name, category, page); the lowest rank wins.
        let mut table = BTreeMap::<String, (u8, String, String, String)>::new();
        for path in paths {
            let page = path.file_stem().unwrap().to_str().unwrap();
            let text = fs::read_to_string(&path).unwrap();
            let field = |prefix: &str| {
                text.lines()
                    .find_map(|line| line.strip_prefix(prefix))
                    .map(str::trim)
                    .unwrap_or_else(|| panic!("{page}: no {prefix}"))
            };
            let (id, category, heading) = (field("id:"), field("category:"), field("# "));
            // A renamed opcode keeps its old name as the metadata id.
            let renamed = text.contains(&format!("`{id}` is a deprecated alias of `{heading}`"));
            let cased = |name: &'_ str| {
                if renamed && heading.eq_ignore_ascii_case(name) {
                    heading.to_owned()
                } else if id.eq_ignore_ascii_case(name) {
                    id.to_owned()
                } else {
                    name.to_owned()
                }
            };
            let mut add = |rank, name: String| {
                let key = name.to_ascii_lowercase();
                if table.get(&key).is_none_or(|held| rank < held.0) {
                    table.insert(key, (rank, name, category.to_owned(), page.to_owned()));
                }
            };
            let plain = |name: &str| name.replace('_', "").to_ascii_lowercase();
            // Operator pages have a symbol as heading.
            if word(heading) {
                add(
                    u8::from(!page.eq_ignore_ascii_case(heading)),
                    cased(heading),
                );
                if !page.eq_ignore_ascii_case(heading) && plain(page) == plain(heading) {
                    add(1, cased(page));
                }
            }
            for name in called_names(&text) {
                add(
                    if plain(page) == plain(name) { 2 } else { 3 },
                    name.to_owned(),
                );
            }
        }
        table
            .into_values()
            .map(|(_, name, category, page)| format!("{name}\t{category}\t{page}\n"))
            .collect()
    }

    #[test]
    #[ignore = "requires BLUE_CSOUND_MANUAL_DIR, a manual checkout at the recorded revision"]
    fn table_matches_the_manual_checkout() {
        let checkout = env::var_os("BLUE_CSOUND_MANUAL_DIR").expect("BLUE_CSOUND_MANUAL_DIR");
        let fresh = extract(checkout.as_ref());
        if env::var_os("BLUE_WRITE_OPCODE_TABLE").is_some() {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/csound-opcodes.tsv");
            fs::write(path, fresh).unwrap();
        } else {
            assert!(
                fresh == TABLE,
                "assets/csound-opcodes.tsv differs from the manual; set BLUE_WRITE_OPCODE_TABLE=1"
            );
        }
    }
}
