use super::{Element, HashSet, Result, WidgetMetadata, Writer, label};

#[derive(Retained, Clone, Debug)]
pub(super) struct Dropdown {
    pub selected: usize,
    pub(super) size: i64,
    pub(super) random: bool,
    pub items: Vec<Item>,
}
#[derive(Retained, Clone, Debug)]
pub(super) struct Item {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) value: String,
}

impl Dropdown {
    pub fn read(n: &Element) -> Result<Self> {
        let selected = n
            .one("selectedIndex")
            .map(|v| v.integer(0, i32::MAX.into()))
            .transpose()?
            .unwrap_or_default() as usize;
        let mut size = n
            .one("fontSize")
            .map(|v| v.integer(8, 36))
            .transpose()?
            .unwrap_or(12);
        let mut items = Vec::new();
        if let Some(list) = n.one("bsbDropdownItemList") {
            list.shape(&[], &["bsbDropdownItem"], &["bsbDropdownItem"])?;
            let mut ids = HashSet::new();
            for item in list.many("bsbDropdownItem") {
                item.shape(&["uniqueId"], &["name", "value"], &[])?;
                if let Some(id) = item.attr("uniqueId")
                    && (id.trim().is_empty() || !ids.insert(id.to_owned()))
                {
                    return Err(item.unsupported("empty or duplicate dropdown item identity"));
                }
            }
            let mut next = 0;
            for item in list.many("bsbDropdownItem") {
                let id = if let Some(id) = item.attr("uniqueId") {
                    id.to_owned()
                } else {
                    loop {
                        let id = format!("dropdown-{next}");
                        next += 1;
                        if ids.insert(id.clone()) {
                            break id;
                        }
                    }
                };
                let mut name = item.string_or("name", "name")?;
                if n.attr("version") != Some("2") {
                    let (plain, font, _) = label::swing(&name);
                    name = plain;
                    if font.size != 12. {
                        size = font.size as i64;
                    }
                }
                items.push(Item {
                    id,
                    name,
                    value: item.string_or("value", "value")?,
                });
            }
        }
        if !items.is_empty() && selected >= items.len() {
            return Err(n.unsupported("missing selected dropdown item"));
        }
        Ok(Self {
            selected,
            size,
            random: n.bool_or("randomizable", true)?,
            items,
        })
    }
    pub fn value(&self, automate: bool) -> String {
        if self.items.is_empty() {
            "0".into()
        } else if automate {
            self.selected.to_string()
        } else {
            self.items[self.selected].value.clone()
        }
    }
    pub fn write(&self, w: &mut Writer, meta: &WidgetMetadata) {
        w.leaf("automationAllowed", meta.automate);
        meta.write_parameter_name(w);
        w.leaf("selectedIndex", self.selected);
        w.leaf("fontSize", self.size);
        w.leaf("randomizable", self.random);
        if !self.items.is_empty() {
            w.open("bsbDropdownItemList", &[]);
            for item in &self.items {
                w.open("bsbDropdownItem", &[("uniqueId", &item.id)]);
                w.leaf("name", &item.name);
                w.leaf("value", &item.value);
                w.close("bsbDropdownItem");
            }
            w.close("bsbDropdownItemList");
        }
    }
}
