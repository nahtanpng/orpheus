//! Model & effort helpers matching `app/src/store/models.ts`.

use orpheus_core::models::{Catalog, Model, Source};

use super::board::efforts_for_kind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Claude,
    Codex,
    OpenCode,
    Antigravity,
}

impl Family {
    pub fn from_kind(kind: orpheus_core::agent::AgentKind) -> Option<Self> {
        match kind {
            orpheus_core::agent::AgentKind::Claude => Some(Family::Claude),
            orpheus_core::agent::AgentKind::Codex => Some(Family::Codex),
            orpheus_core::agent::AgentKind::OpenCode => Some(Family::OpenCode),
            orpheus_core::agent::AgentKind::Antigravity => Some(Family::Antigravity),
            orpheus_core::agent::AgentKind::Shell => None,
        }
    }

    pub fn as_kind(self) -> orpheus_core::agent::AgentKind {
        match self {
            Family::Claude => orpheus_core::agent::AgentKind::Claude,
            Family::Codex => orpheus_core::agent::AgentKind::Codex,
            Family::OpenCode => orpheus_core::agent::AgentKind::OpenCode,
            Family::Antigravity => orpheus_core::agent::AgentKind::Antigravity,
        }
    }
}

pub fn find_model<'a>(catalog: Option<&'a Catalog>, value: &str) -> Option<&'a Model> {
    let models = &catalog?.models;
    models.iter().find(|m| m.value == value).or_else(|| {
        let lower = value.to_lowercase();
        models.iter().find(|m| {
            !m.folded
                && m.name
                    .split(' ')
                    .next()
                    .is_some_and(|first| first.to_lowercase() == lower)
        })
    })
}

pub fn model_name(catalog: Option<&Catalog>, value: &str) -> String {
    find_model(catalog, value)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| value.to_string())
}

pub fn efforts_for(catalog: Option<&Catalog>, family: Family, model: &str) -> Vec<String> {
    if !model.is_empty()
        && let Some(efforts) = find_model(catalog, model).and_then(|m| m.efforts.as_ref())
    {
        return efforts.clone();
    }
    if let Some(cat) = catalog
        && model.is_empty()
        && !cat.default_efforts.is_empty()
    {
        return cat.default_efforts.clone();
    }
    efforts_for_kind(family.as_kind())
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

#[derive(Debug, Clone)]
pub struct ModelRow {
    pub value: String,
    pub name: String,
    pub hint: String,
    pub custom: bool,
}

#[derive(Debug, Clone)]
pub struct ModelRows {
    pub top: Vec<ModelRow>,
    pub folded: Vec<ModelRow>,
    pub custom: Option<String>,
}

pub fn model_rows(
    catalog: Option<&Catalog>,
    query: &str,
    current: &str,
    default_hint: &str,
) -> ModelRows {
    let q = query.trim().to_lowercase();
    let matches = |row: &ModelRow| {
        format!("{} {} {}", row.name, row.value, row.hint)
            .to_lowercase()
            .contains(&q)
    };
    let models = catalog.map(|c| c.models.as_slice()).unwrap_or(&[]);
    let missing = catalog.is_some_and(|c| c.source == Source::Missing);

    let mut top = Vec::new();
    if !missing {
        let row = ModelRow {
            value: String::new(),
            name: "Default".into(),
            hint: default_hint.into(),
            custom: false,
        };
        if matches(&row) {
            top.push(row);
        }
    }
    if !current.is_empty() && catalog.is_some() && find_model(catalog, current).is_none() {
        let row = ModelRow {
            value: current.into(),
            name: current.into(),
            hint: "custom".into(),
            custom: true,
        };
        if matches(&row) {
            top.push(row);
        }
    }
    for m in models.iter().filter(|m| !m.folded) {
        let row = ModelRow {
            value: m.value.clone(),
            name: m.name.clone(),
            hint: m.hint.clone(),
            custom: false,
        };
        if matches(&row) {
            top.push(row);
        }
    }
    let folded: Vec<ModelRow> = models
        .iter()
        .filter(|m| m.folded)
        .map(|m| ModelRow {
            value: m.value.clone(),
            name: m.name.clone(),
            hint: m.hint.clone(),
            custom: false,
        })
        .filter(&matches)
        .collect();

    let custom = (!q.is_empty() && catalog.is_some() && top.is_empty() && folded.is_empty())
        .then(|| query.trim().to_string());
    ModelRows {
        top,
        folded,
        custom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_custom_and_folded_models() {
        let cat = Catalog {
            models: vec![
                Model {
                    value: "claude-sonnet-4-6".into(),
                    name: "Sonnet 4.6".into(),
                    hint: "balanced".into(),
                    efforts: None,
                    folded: false,
                },
                Model {
                    value: "claude-3-5".into(),
                    name: "Old 3.5".into(),
                    hint: "legacy".into(),
                    efforts: None,
                    folded: true,
                },
            ],
            default_efforts: vec!["low".into(), "high".into()],
            source: Source::Cli,
            problem: None,
        };
        let rows = model_rows(Some(&cat), "my-custom", "", "default");
        assert!(rows.top.is_empty());
        assert_eq!(rows.custom.as_deref(), Some("my-custom"));
        let all = model_rows(Some(&cat), "", "", "default");
        assert_eq!(all.top.len(), 2);
        assert_eq!(all.folded.len(), 1);
    }
}
