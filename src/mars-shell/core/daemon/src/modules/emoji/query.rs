use serde_json::Value;
use serde_json::json;

use super::data::Asked;
use super::data::Data;
use super::data::Item;
use super::data::Kitchen;
use super::data::State;
use crate::util;

const DEFAULT_TAB: &str = "frequent";

#[derive(Default, Clone)]
pub(super) struct Query {
    pub generation: Value,
    pub text: String,
    pub tab: String,
    pub base: Option<String>,
}

impl Query {
    #[must_use]
    pub(super) fn from_args(args: &Value) -> Query {
        Query {
            generation: args["gen"].clone(),
            text: args["text"].as_str().unwrap_or("").to_string(),
            tab: args["tab"].as_str().unwrap_or("").to_string(),
            base: args["base"].as_str().map(String::from),
        }
    }

    #[must_use]
    pub(super) fn wants_kitchen(&self) -> bool {
        self.tab == "kitchen"
    }

    #[must_use]
    pub(super) fn results(&self, data: &Data, state: &State, kitchen: Option<&Kitchen>) -> Value {
        let terms = super::data::words(&self.text);
        let base = self
            .base
            .as_ref()
            .and_then(|base| data.by_base.get(base).copied());
        let tab = if self.tab.is_empty() {
            DEFAULT_TAB
        } else {
            self.tab.as_str()
        };
        let asked = Asked {
            tab,
            terms: &terms,
            kitchen,
            base,
        };
        let base_name = base.map_or("", |base| data.emoji[base].name.as_str());
        let sections: Vec<Value> = data
            .sections(&asked, state, util::now_s())
            .into_iter()
            .map(|section| {
                let items: Vec<Value> = section
                    .items
                    .iter()
                    .map(|item| item_json(data, base_name, item))
                    .collect();
                json!({"title": section.title, "kind": section.kind.name(), "items": items})
            })
            .collect();
        json!({"gen": self.generation, "tab": tab, "query": terms, "base": self.base, "sections": sections})
    }
}

#[must_use]
pub(super) fn item_json(data: &Data, base_name: &str, item: &Item) -> Value {
    match item {
        Item::Emoji(index) => json!(data.emoji[*index].base),
        Item::Kao(index) => json!(data.kaomoji[*index].text),
        Item::Mix { partner, path } => {
            let partner = &data.emoji[*partner];
            json!({"partner": partner.base, "path": path, "name": format!("{base_name} + {}", partner.name)})
        }
    }
}
