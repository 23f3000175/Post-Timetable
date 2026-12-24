//! Colors and other looks.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub dark: bool,
    pub colors: BTreeMap<String, String>,
}
#[derive(Deserialize)]
struct File {
    themes: Vec<Theme>,
}
pub static THEMES: LazyLock<Vec<Theme>> = LazyLock::new(|| serde_json::from_str::<File>(include_str!("../../../../shared/assets/themes.json")).expect("the colors are readable").themes);

pub fn theme(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[0])
}

impl Theme {
    pub fn css(&self) -> String {
        let colors: String = self.colors.iter().map(|(k, v)| format!("@define-color {k} {v};\n")).collect();
        // Little pictures of every theme, for Settings.
        let samples: String = THEMES
            .iter()
            .map(|t| {
                let c = &t.colors;
                format!(".look-{0} {{ background: {1}; color: {2}; }}\n.look-{0} .ground {{ background: {3}; padding: 10px; border-radius: 12px 12px 0 0; }}\n.look-{0} .a {{ background: {4}; border-radius: 7px; }}\n.look-{0} .b1 {{ background: {1}; border-radius: 7px; }}\n.look-{0} .c {{ background: {5}; border-radius: 7px; }}\n", t.id, c["paper"], c["ink"], c["ground"], c["rail"], c["new"])
            })
            .collect();
        // X's black label needs an edge to stand out from a dark page.
        let dark = if self.dark { ".code.x { border-color: @edge; }\n" } else { "" };
        format!("{colors}{}{dark}{samples}", include_str!("look.css"))
    }
}
