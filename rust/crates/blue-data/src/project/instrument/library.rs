//! Migrate historical category paths before assignment loading. Every reference
//! owns an independent copy, while diagnostics keep the original library path.
use super::{Element, Result};
use std::collections::BTreeSet;

pub(in crate::project) fn resolve_library(root: &mut Element) -> Result<()> {
    let Some(library) = root.take("instrumentLibrary") else {
        return Ok(());
    };
    library.shape(&[], &["instrumentCategory"], &[])?;
    let category = library.required("instrumentCategory")?;
    let mut unused = BTreeSet::new();
    check_category(category, true, &mut unused)?;
    if let Some(arrangement) = root.children.iter_mut().find(|e| e.name == "arrangement") {
        for item in arrangement
            .children
            .iter_mut()
            .filter(|e| e.name == "instrumentAssignment")
        {
            let Some(reference) = item.attr("instrumentId") else {
                continue;
            };
            if item.one("instrument").is_some() {
                return Err(item.issue(
                    "conflict",
                    Some("@instrumentId"),
                    Some(reference),
                    "Assignment contains both an inline instrument and a historical reference.",
                    "Choose one instrument representation.",
                ));
            }
            let mut node = category;
            let mut indices = reference.split(':').peekable();
            while let Some(token) = indices.next() {
                let name = if indices.peek().is_some() {
                    "instrumentCategory"
                } else {
                    "instrument"
                };
                node = token
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| node.many(name).nth(n))
                    .ok_or_else(|| {
                        item.issue(
                        "reference",Some("@instrumentId"),Some(reference),
                        "Historical instrument path is out of range.",
                        "Repair the category-index reference in a compatible historical editor.",
                    )
                    })?;
                unused.remove(node.path.as_str());
            }
            item.children.push(node.clone());
            item.attributes.retain(|(k, _)| k != "instrumentId");
        }
    }
    if !unused.is_empty() {
        return Err(library.issue(
            "reference",
            None,
            None,
            "Historical library contains unaccounted instruments or categories.",
            "Export the library before converting this project.",
        ));
    }
    Ok(())
}

fn check_category<'a>(node: &'a Element, root: bool, unused: &mut BTreeSet<&'a str>) -> Result<()> {
    node.shape(
        &["categoryName", "isRoot"],
        &["instrumentCategory", "instrument"],
        &["instrumentCategory", "instrument"],
    )?;
    if node.attr("isRoot").is_some() && node.attr_bool("isRoot")? != root {
        return Err(node.issue(
            "value",
            Some("@isRoot"),
            node.attr("isRoot"),
            "Category root flag conflicts with its structural position.",
            "Correct the category root flag.",
        ));
    }
    for child in &node.children {
        unused.insert(&child.path);
        if child.name == "instrumentCategory" {
            check_category(child, false, unused)?;
        }
    }
    Ok(())
}
