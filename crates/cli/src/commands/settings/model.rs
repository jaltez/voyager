//! Settings TUI state: loading the editable config layer, provider chain
//! ordering, field editing/validation, keyboard and mouse actions, and save.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use vygr_core::config::{Config, FetchMode, ResearchConf};
use vygr_providers::BUILTIN;

use super::store;

pub const MIN_WIDTH: u16 = 64;
pub const MIN_HEIGHT: u16 = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    User,
    Project,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::Project => "project",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Providers,
    Fetch,
    Research,
    Llm,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Providers, Tab::Fetch, Tab::Research, Tab::Llm];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Providers => "Providers",
            Tab::Fetch => "Fetch",
            Tab::Research => "Research",
            Tab::Llm => "LLM",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Tab::Providers => 0,
            Tab::Fetch => 1,
            Tab::Research => 2,
            Tab::Llm => 3,
        }
    }

    pub fn next(self, delta: i8) -> Self {
        let len = Self::ALL.len() as i8;
        let index = (self.index() as i8 + delta).rem_euclid(len) as usize;
        Self::ALL[index]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProviderRow {
    Provider(String),
    SearxngUrl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResearchField {
    DepthMin,
    DepthMax,
    Breadth,
    Budget,
    MaxResults,
    FetchTop,
    Language,
    TimeRange,
}

impl ResearchField {
    pub const ALL: [ResearchField; 8] = [
        ResearchField::DepthMin,
        ResearchField::DepthMax,
        ResearchField::Breadth,
        ResearchField::Budget,
        ResearchField::MaxResults,
        ResearchField::FetchTop,
        ResearchField::Language,
        ResearchField::TimeRange,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ResearchField::DepthMin => "Depth min",
            ResearchField::DepthMax => "Depth max",
            ResearchField::Breadth => "Breadth",
            ResearchField::Budget => "Budget (USD)",
            ResearchField::MaxResults => "Results per query",
            ResearchField::FetchTop => "Pages fetched",
            ResearchField::Language => "Language",
            ResearchField::TimeRange => "Time range",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|f| *f == self)
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LlmField {
    Backend,
    Model,
    BaseUrl,
    ApiKeyEnv,
}

impl LlmField {
    pub const ALL: [LlmField; 4] = [
        LlmField::Backend,
        LlmField::Model,
        LlmField::BaseUrl,
        LlmField::ApiKeyEnv,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LlmField::Backend => "Backend",
            LlmField::Model => "Model",
            LlmField::BaseUrl => "Base URL",
            LlmField::ApiKeyEnv => "API key env var",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|f| *f == self)
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditField {
    SearxngUrl,
    Research(ResearchField),
    Llm(LlmField),
}

impl EditField {
    pub fn label(self) -> &'static str {
        match self {
            EditField::SearxngUrl => "SearXNG URL",
            EditField::Research(field) => field.label(),
            EditField::Llm(field) => field.label(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResearchSettings {
    pub depth_min: u32,
    pub depth_max: u32,
    pub breadth: u32,
    pub budget_usd: Option<f64>,
    pub max_results_per_query: usize,
    pub fetch_top: usize,
    pub language: Option<String>,
    pub time_range: Option<String>,
}

impl Default for ResearchSettings {
    fn default() -> Self {
        let defaults = ResearchConf::default();
        Self {
            depth_min: defaults.depth_min,
            depth_max: defaults.depth_max,
            breadth: defaults.breadth,
            budget_usd: defaults.budget_usd,
            max_results_per_query: defaults.max_results_per_query,
            fetch_top: defaults.fetch_top,
            language: defaults.language,
            time_range: defaults.time_range,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LlmSettings {
    pub backend: Option<String>,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub api_key_env: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Click,
    ScrollUp,
    ScrollDown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    SwitchTab(Tab),
    FocusProvider(String),
    ToggleProvider(String),
    MoveProvider { id: String, up: bool },
    SelectRow(usize),
    CycleFetch { forward: bool },
    CycleTimeRange { forward: bool },
    EditField(EditField),
    Save,
    ToggleHelp,
    RequestQuit,
    ModalSaveQuit,
    ModalDiscardQuit,
    ModalCancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: Action,
}

impl HitRegion {
    pub fn contains(&self, column: u16, row: u16) -> bool {
        column >= self.rect.x
            && column < self.rect.x.saturating_add(self.rect.width)
            && row >= self.rect.y
            && row < self.rect.y.saturating_add(self.rect.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modal {
    Help,
    QuitConfirm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Success,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditState {
    pub field: EditField,
    pub buffer: Vec<char>,
    pub cursor: usize,
    pub error: Option<String>,
}

impl EditState {
    pub fn new(field: EditField, value: String) -> Self {
        let buffer: Vec<char> = value.chars().collect();
        let cursor = buffer.len();
        Self {
            field,
            buffer,
            cursor,
            error: None,
        }
    }

    pub fn text(&self) -> String {
        self.buffer.iter().collect()
    }

    fn insert(&mut self, ch: char) {
        self.buffer.insert(self.cursor, ch);
        self.cursor += 1;
        self.error = None;
    }

    fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.buffer.remove(self.cursor);
            self.error = None;
        }
    }

    fn delete(&mut self) {
        if self.cursor < self.buffer.len() {
            self.buffer.remove(self.cursor);
            self.error = None;
        }
    }

    fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    fn right(&mut self) {
        if self.cursor < self.buffer.len() {
            self.cursor += 1;
        }
    }

    fn home(&mut self) {
        self.cursor = 0;
    }

    fn end(&mut self) {
        self.cursor = self.buffer.len();
    }

    fn clear(&mut self) {
        self.buffer.clear();
        self.cursor = 0;
        self.error = None;
    }
}

pub struct App {
    pub path: PathBuf,
    pub scope: Scope,
    pub tab: Tab,
    pub chain: Vec<String>,
    pub searxng_url: String,
    pub fetch_backend: FetchMode,
    pub research: ResearchSettings,
    pub llm: LlmSettings,
    pub table: toml::Table,
    pub selected: [usize; 4],
    pub dirty: bool,
    pub modal: Option<Modal>,
    pub edit: Option<EditState>,
    pub notice: Option<Notice>,
    pub should_quit: bool,
    pub base_cfg: Config,
    pub hits: Vec<HitRegion>,
}

impl App {
    pub fn new(
        path: PathBuf,
        scope: Scope,
        base_cfg: Config,
    ) -> Result<Self, vygr_core::VygrError> {
        let table = store::read_table(&path)?;
        let chain = load_chain(&table);
        let searxng_url =
            nested_str(&table, &["providers", "searxng", "base_url"]).unwrap_or_default();
        let fetch_backend = nested_str(&table, &["fetch", "backend"])
            .and_then(|value| FetchMode::parse(&value).ok())
            .unwrap_or(FetchMode::Auto);
        let research = load_research(&table);
        let llm = load_llm(&table);
        Ok(Self {
            path,
            scope,
            tab: Tab::Providers,
            chain,
            searxng_url,
            fetch_backend,
            research,
            llm,
            table,
            selected: [0; 4],
            dirty: false,
            modal: None,
            edit: None,
            notice: None,
            should_quit: false,
            base_cfg,
            hits: Vec::new(),
        })
    }

    pub fn display_path(&self) -> String {
        if let Some(home) = dirs::home_dir() {
            if let Ok(rel) = self.path.strip_prefix(&home) {
                return format!("~/{}", rel.display());
            }
        }
        if let Ok(cwd) = std::env::current_dir() {
            if let Ok(rel) = self.path.strip_prefix(&cwd) {
                return rel.display().to_string();
            }
        }
        self.path.display().to_string()
    }

    pub fn provider_rows(&self) -> Vec<ProviderRow> {
        let mut rows: Vec<ProviderRow> = self
            .chain
            .iter()
            .filter(|id| BUILTIN.contains(&id.as_str()))
            .cloned()
            .map(ProviderRow::Provider)
            .collect();
        for id in BUILTIN {
            if !self.chain.iter().any(|known| known == id) {
                rows.push(ProviderRow::Provider((*id).to_string()));
            }
        }
        rows.push(ProviderRow::SearxngUrl);
        rows
    }

    pub fn row_count(&self, tab: Tab) -> usize {
        match tab {
            Tab::Providers => self.provider_rows().len(),
            Tab::Fetch => 1,
            Tab::Research => ResearchField::ALL.len(),
            Tab::Llm => LlmField::ALL.len(),
        }
    }

    pub fn selected_index(&self) -> usize {
        let count = self.row_count(self.tab).saturating_sub(1);
        self.selected[self.tab.index()].min(count)
    }

    pub fn selected_provider(&self) -> Option<String> {
        let rows = self.provider_rows();
        match rows.get(self.selected_index()) {
            Some(ProviderRow::Provider(id)) => Some(id.clone()),
            _ => None,
        }
    }

    pub fn selected_research_field(&self) -> ResearchField {
        ResearchField::ALL[self
            .selected_index()
            .min(ResearchField::ALL.len().saturating_sub(1))]
    }

    pub fn selected_llm_field(&self) -> LlmField {
        LlmField::ALL[self
            .selected_index()
            .min(LlmField::ALL.len().saturating_sub(1))]
    }

    pub fn provider_ready(&self, id: &str) -> bool {
        if id == "searxng" && !self.searxng_url.trim().is_empty() {
            let mut cfg = self.base_cfg.clone();
            cfg.providers
                .entry("searxng".to_string())
                .or_default()
                .base_url = Some(self.searxng_url.trim().to_string());
            vygr_providers::ready(id, &cfg)
        } else {
            vygr_providers::ready(id, &self.base_cfg)
        }
    }

    pub fn provider_status(&self, id: &str) -> String {
        if self.provider_ready(id) {
            return "ready".to_string();
        }
        if let Some(env) = vygr_providers::env_requirement(id) {
            return format!("needs {env}");
        }
        match vygr_providers::canonical(id) {
            Some("searxng") => "needs instance URL".to_string(),
            Some("donsetch") => "needs donsetch CLI".to_string(),
            _ => "not ready".to_string(),
        }
    }

    pub fn donsetch_ready(&self) -> bool {
        self.provider_ready("donsetch")
    }

    pub fn env_warning(&self) -> Option<String> {
        let vars: &[&str] = match self.tab {
            Tab::Providers => &["VGR_DEFAULT_PROVIDER"],
            Tab::Fetch => &["VGR_FETCH_BACKEND"],
            Tab::Research => &[],
            Tab::Llm => &["VGR_LLM_BACKEND", "VGR_LLM_MODEL"],
        };
        let active: Vec<String> = vars
            .iter()
            .filter_map(|name| {
                std::env::var(name)
                    .ok()
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
                    .map(|value| format!("{name}={value}"))
            })
            .collect();
        if active.is_empty() {
            None
        } else {
            Some(format!(
                "env override active: {} (saved file applies once unset)",
                active.join(", ")
            ))
        }
    }

    pub fn active_hint(&self) -> &'static str {
        match self.tab {
            Tab::Providers => {
                "Click [x] to include providers; use ←/→ or ↑/↓ buttons to order the chain."
            }
            Tab::Fetch => "auto uses donsetch first when installed, with builtin fallback.",
            Tab::Research => "Enter edits a value; ←/→ adjusts numbers and cycles time range.",
            Tab::Llm => "Values are saved under [llm]; API key values are never stored.",
        }
    }

    pub fn research_display(&self, field: ResearchField) -> String {
        match field {
            ResearchField::DepthMin => self.research.depth_min.to_string(),
            ResearchField::DepthMax => self.research.depth_max.to_string(),
            ResearchField::Breadth => self.research.breadth.to_string(),
            ResearchField::Budget => self
                .research
                .budget_usd
                .map(|value| format!("${value:.2}"))
                .unwrap_or_else(|| "unlimited".to_string()),
            ResearchField::MaxResults => self.research.max_results_per_query.to_string(),
            ResearchField::FetchTop => self.research.fetch_top.to_string(),
            ResearchField::Language => self
                .research
                .language
                .clone()
                .unwrap_or_else(|| "(auto)".to_string()),
            ResearchField::TimeRange => self
                .research
                .time_range
                .clone()
                .unwrap_or_else(|| "any".to_string()),
        }
    }

    pub fn llm_display(&self, field: LlmField) -> String {
        let value = match field {
            LlmField::Backend => &self.llm.backend,
            LlmField::Model => &self.llm.model,
            LlmField::BaseUrl => &self.llm.base_url,
            LlmField::ApiKeyEnv => &self.llm.api_key_env,
        };
        value
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "(not set)".to_string())
    }

    pub fn switch_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.notice = None;
        }
        let max = self.row_count(self.tab).saturating_sub(1);
        self.selected[self.tab.index()] = self.selected[self.tab.index()].min(max);
    }

    fn move_selection(&mut self, delta: i32) {
        let count = self.row_count(self.tab);
        if count == 0 {
            return;
        }
        let max = count.saturating_sub(1) as i32;
        let current = self.selected_index() as i32;
        let next = (current + delta).clamp(0, max) as usize;
        self.selected[self.tab.index()] = next;
    }

    fn focus_provider(&mut self, id: &str) {
        if let Some(index) = self
            .provider_rows()
            .iter()
            .position(|row| matches!(row, ProviderRow::Provider(known) if known == id))
        {
            self.selected[Tab::Providers.index()] = index;
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.notice = None;
    }

    fn set_error(&mut self, message: impl Into<String>) {
        self.notice = Some(Notice {
            kind: NoticeKind::Error,
            text: message.into(),
        });
    }

    pub fn toggle_provider(&mut self, id: &str) {
        if !BUILTIN.contains(&id) {
            return;
        }
        self.focus_provider(id);
        if let Some(position) = self.chain.iter().position(|known| known == id) {
            if self.chain.len() == 1 {
                self.set_error("Keep at least one provider in the chain.");
                return;
            }
            self.chain.remove(position);
        } else {
            self.chain.push(id.to_string());
        }
        self.mark_dirty();
        self.focus_provider(id);
    }

    fn move_provider(&mut self, id: &str, up: bool) {
        let Some(position) = self.chain.iter().position(|known| known == id) else {
            return;
        };
        let target = if up {
            position.checked_sub(1)
        } else {
            Some(position + 1).filter(|index| *index < self.chain.len())
        };
        if let Some(target) = target {
            self.chain.swap(position, target);
            self.mark_dirty();
            self.focus_provider(id);
        }
    }

    fn cycle_fetch(&mut self, forward: bool) {
        let order = [FetchMode::Auto, FetchMode::Donsetch, FetchMode::Builtin];
        let current = order
            .iter()
            .position(|mode| *mode == self.fetch_backend)
            .unwrap_or(0);
        let next = if forward {
            (current + 1) % order.len()
        } else {
            (current + order.len() - 1) % order.len()
        };
        self.fetch_backend = order[next];
        self.selected[Tab::Fetch.index()] = 0;
        self.mark_dirty();
    }

    fn cycle_time_range(&mut self, forward: bool) {
        let order = [None, Some("day"), Some("week"), Some("month"), Some("year")];
        let current = self
            .research
            .time_range
            .as_deref()
            .and_then(|value| order.iter().position(|candidate| *candidate == Some(value)))
            .unwrap_or(0);
        let next = if forward {
            (current + 1) % order.len()
        } else {
            (current + order.len() - 1) % order.len()
        };
        self.research.time_range = order[next].map(str::to_string);
        self.selected[Tab::Research.index()] = ResearchField::TimeRange.index();
        self.mark_dirty();
    }

    fn activate_selected(&mut self) {
        match self.tab {
            Tab::Providers => match self.provider_rows().get(self.selected_index()).cloned() {
                Some(ProviderRow::Provider(id)) => self.toggle_provider(&id),
                Some(ProviderRow::SearxngUrl) => self.begin_edit(EditField::SearxngUrl),
                None => {}
            },
            Tab::Fetch => self.cycle_fetch(true),
            Tab::Research => {
                let field = self.selected_research_field();
                if field == ResearchField::TimeRange {
                    self.cycle_time_range(true);
                } else {
                    self.begin_edit(EditField::Research(field));
                }
            }
            Tab::Llm => {
                let field = self.selected_llm_field();
                self.begin_edit(EditField::Llm(field));
            }
        }
    }

    fn adjust_selected(&mut self, delta: i8) {
        if delta == 0 {
            return;
        }
        match self.tab {
            Tab::Providers => {
                if let Some(id) = self.selected_provider() {
                    self.move_provider(&id, delta < 0);
                }
            }
            Tab::Fetch => self.cycle_fetch(delta > 0),
            Tab::Research => {
                let field = self.selected_research_field();
                match field {
                    ResearchField::TimeRange => self.cycle_time_range(delta > 0),
                    ResearchField::DepthMin => {
                        let next = step_u32(self.research.depth_min, delta, 1);
                        if next > self.research.depth_max {
                            self.set_error("Depth min cannot exceed depth max.");
                        } else if next != self.research.depth_min {
                            self.research.depth_min = next;
                            self.mark_dirty();
                        }
                    }
                    ResearchField::DepthMax => {
                        let next =
                            step_u32(self.research.depth_max, delta, self.research.depth_min);
                        if next != self.research.depth_max {
                            self.research.depth_max = next;
                            self.mark_dirty();
                        }
                    }
                    ResearchField::Breadth => {
                        let next = step_u32(self.research.breadth, delta, 1);
                        if next != self.research.breadth {
                            self.research.breadth = next;
                            self.mark_dirty();
                        }
                    }
                    ResearchField::MaxResults => {
                        let next = step_usize(self.research.max_results_per_query, delta, 1);
                        if next != self.research.max_results_per_query {
                            self.research.max_results_per_query = next;
                            self.mark_dirty();
                        }
                    }
                    ResearchField::FetchTop => {
                        let next = step_usize(self.research.fetch_top, delta, 1);
                        if next != self.research.fetch_top {
                            self.research.fetch_top = next;
                            self.mark_dirty();
                        }
                    }
                    ResearchField::Budget | ResearchField::Language => {}
                }
            }
            Tab::Llm => {}
        }
    }

    fn begin_edit(&mut self, field: EditField) {
        let current = match field {
            EditField::SearxngUrl => self.searxng_url.clone(),
            EditField::Research(ResearchField::DepthMin) => self.research.depth_min.to_string(),
            EditField::Research(ResearchField::DepthMax) => self.research.depth_max.to_string(),
            EditField::Research(ResearchField::Breadth) => self.research.breadth.to_string(),
            EditField::Research(ResearchField::Budget) => self
                .research
                .budget_usd
                .map(format_input_number)
                .unwrap_or_default(),
            EditField::Research(ResearchField::MaxResults) => {
                self.research.max_results_per_query.to_string()
            }
            EditField::Research(ResearchField::FetchTop) => self.research.fetch_top.to_string(),
            EditField::Research(ResearchField::Language) => {
                self.research.language.clone().unwrap_or_default()
            }
            EditField::Research(ResearchField::TimeRange) => return,
            EditField::Llm(LlmField::Backend) => self.llm.backend.clone().unwrap_or_default(),
            EditField::Llm(LlmField::Model) => self.llm.model.clone().unwrap_or_default(),
            EditField::Llm(LlmField::BaseUrl) => self.llm.base_url.clone().unwrap_or_default(),
            EditField::Llm(LlmField::ApiKeyEnv) => self.llm.api_key_env.clone().unwrap_or_default(),
        };
        self.notice = None;
        self.edit = Some(EditState::new(field, current));
    }

    fn edit_field(&mut self, field: EditField) {
        match field {
            EditField::SearxngUrl => {
                if let Some(index) = self
                    .provider_rows()
                    .iter()
                    .position(|row| matches!(row, ProviderRow::SearxngUrl))
                {
                    self.selected[Tab::Providers.index()] = index;
                }
                self.begin_edit(field);
            }
            EditField::Research(research) => {
                self.tab = Tab::Research;
                self.selected[Tab::Research.index()] = research.index();
                self.begin_edit(field);
            }
            EditField::Llm(llm) => {
                self.tab = Tab::Llm;
                self.selected[Tab::Llm.index()] = llm.index();
                self.begin_edit(field);
            }
        }
    }

    fn commit_edit(&mut self) {
        let Some(mut edit) = self.edit.take() else {
            return;
        };
        let raw = edit.text().trim().to_string();
        match self.apply_field(edit.field, &raw) {
            Ok(()) => {}
            Err(message) => {
                edit.error = Some(message);
                self.edit = Some(edit);
            }
        }
    }

    fn apply_field(&mut self, field: EditField, raw: &str) -> Result<(), String> {
        match field {
            EditField::SearxngUrl => {
                if !raw.is_empty() && !is_http_url(raw) {
                    return Err("SearXNG URL must start with http:// or https://.".to_string());
                }
                self.searxng_url = raw.to_string();
            }
            EditField::Research(research) => match research {
                ResearchField::DepthMin => {
                    let value = parse_u32(raw, "Depth min", 1)?;
                    if value > self.research.depth_max {
                        return Err(format!(
                            "Depth min cannot exceed depth max ({}).",
                            self.research.depth_max
                        ));
                    }
                    self.research.depth_min = value;
                }
                ResearchField::DepthMax => {
                    let value = parse_u32(raw, "Depth max", 1)?;
                    if value < self.research.depth_min {
                        return Err(format!(
                            "Depth max cannot be lower than depth min ({}).",
                            self.research.depth_min
                        ));
                    }
                    self.research.depth_max = value;
                }
                ResearchField::Breadth => {
                    self.research.breadth = parse_u32(raw, "Breadth", 1)?;
                }
                ResearchField::Budget => {
                    if raw.is_empty() {
                        self.research.budget_usd = None;
                    } else {
                        let value: f64 = raw.parse().map_err(|_| {
                            "Budget: enter a number in USD or leave empty.".to_string()
                        })?;
                        if !value.is_finite() || value < 0.0 {
                            return Err("Budget: enter a non-negative amount in USD.".to_string());
                        }
                        self.research.budget_usd = Some(value);
                    }
                }
                ResearchField::MaxResults => {
                    self.research.max_results_per_query = parse_usize(raw, "Results per query", 1)?;
                }
                ResearchField::FetchTop => {
                    self.research.fetch_top = parse_usize(raw, "Pages fetched", 1)?;
                }
                ResearchField::Language => {
                    if raw.is_empty() {
                        self.research.language = None;
                    } else {
                        if !raw
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
                        {
                            return Err("Language: use an ISO code like en or pt-BR.".to_string());
                        }
                        self.research.language = Some(raw.to_ascii_lowercase());
                    }
                }
                ResearchField::TimeRange => {
                    return Err("Time range cycles with ←/→.".to_string());
                }
            },
            EditField::Llm(llm) => match llm {
                LlmField::Backend => {
                    if raw.is_empty() {
                        self.llm.backend = None;
                    } else if raw.chars().any(char::is_whitespace) {
                        return Err(
                            "Backend: use an id like pi, ollama, openai-compat or openrouter."
                                .to_string(),
                        );
                    } else {
                        self.llm.backend = Some(raw.to_string());
                    }
                }
                LlmField::Model => {
                    self.llm.model = (!raw.is_empty()).then(|| raw.to_string());
                }
                LlmField::BaseUrl => {
                    if raw.is_empty() {
                        self.llm.base_url = None;
                    } else if !is_http_url(raw) {
                        return Err("Base URL must start with http:// or https://.".to_string());
                    } else {
                        self.llm.base_url = Some(raw.to_string());
                    }
                }
                LlmField::ApiKeyEnv => {
                    if raw.is_empty() {
                        self.llm.api_key_env = None;
                    } else if !is_env_var_name(raw) {
                        return Err(
                            "API key env var: enter a variable name like OPENAI_API_KEY, not the key itself."
                                .to_string(),
                        );
                    } else {
                        self.llm.api_key_env = Some(raw.to_string());
                    }
                }
            },
        }
        self.mark_dirty();
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        if self.chain.is_empty() {
            return Err("Select at least one provider in the chain.".to_string());
        }
        if self.research.depth_min == 0 || self.research.depth_max == 0 {
            return Err("Depth values must be at least 1.".to_string());
        }
        if self.research.depth_max < self.research.depth_min {
            return Err("Depth max cannot be lower than depth min.".to_string());
        }
        if self.research.breadth == 0 {
            return Err("Breadth must be at least 1.".to_string());
        }
        if self.research.max_results_per_query == 0 {
            return Err("Results per query must be at least 1.".to_string());
        }
        if self.research.fetch_top == 0 {
            return Err("Pages fetched must be at least 1.".to_string());
        }
        if let Some(budget) = self.research.budget_usd {
            if !budget.is_finite() || budget < 0.0 {
                return Err("Budget must be a non-negative number in USD.".to_string());
            }
        }
        Ok(())
    }

    fn try_save(&mut self) -> Result<(), String> {
        self.validate()?;
        let mut table = self.table.clone();
        apply_to_table(&mut table, self);
        store::write_table(&self.path, &table).map_err(|e| e.to_string())?;
        self.table = table;
        Ok(())
    }

    pub fn save(&mut self) -> bool {
        match self.try_save() {
            Ok(()) => {
                self.dirty = false;
                self.notice = Some(Notice {
                    kind: NoticeKind::Success,
                    text: format!("Saved {}", self.display_path()),
                });
                true
            }
            Err(message) => {
                self.set_error(message);
                false
            }
        }
    }

    fn request_quit(&mut self) {
        if self.dirty {
            self.modal = Some(Modal::QuitConfirm);
        } else {
            self.should_quit = true;
        }
    }

    fn handle_edit_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Esc {
            self.edit = None;
            return;
        }
        if key.code == KeyCode::Enter {
            self.commit_edit();
            return;
        }
        let Some(edit) = self.edit.as_mut() else {
            return;
        };
        match key.code {
            KeyCode::Backspace => edit.backspace(),
            KeyCode::Delete => edit.delete(),
            KeyCode::Left => edit.left(),
            KeyCode::Right => edit.right(),
            KeyCode::Home => edit.home(),
            KeyCode::End => edit.end(),
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => edit.clear(),
            KeyCode::Char(ch)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                edit.insert(ch);
            }
            _ => {}
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }
        if let Some(modal) = self.modal {
            match modal {
                Modal::Help => {
                    if matches!(
                        key.code,
                        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('?') | KeyCode::Char('q')
                    ) {
                        self.modal = None;
                    }
                }
                Modal::QuitConfirm => match key.code {
                    KeyCode::Char('s') | KeyCode::Enter => self.apply_action(Action::ModalSaveQuit),
                    KeyCode::Char('d') | KeyCode::Char('n') => {
                        self.apply_action(Action::ModalDiscardQuit)
                    }
                    KeyCode::Esc | KeyCode::Char('q') => self.apply_action(Action::ModalCancel),
                    _ => {}
                },
            }
            return;
        }
        if self.edit.is_some() {
            self.handle_edit_key(key);
            return;
        }
        match key.code {
            KeyCode::Char('q') => self.request_quit(),
            KeyCode::Char('s') => {
                self.apply_action(Action::Save);
            }
            KeyCode::Char('?') => self.apply_action(Action::ToggleHelp),
            KeyCode::Tab => self.switch_tab(self.tab.next(1)),
            KeyCode::BackTab => self.switch_tab(self.tab.next(-1)),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Home => self.selected[self.tab.index()] = 0,
            KeyCode::End => {
                let max = self.row_count(self.tab).saturating_sub(1);
                self.selected[self.tab.index()] = max;
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.activate_selected(),
            KeyCode::Left | KeyCode::Char('h') => self.adjust_selected(-1),
            KeyCode::Right | KeyCode::Char('l') => self.adjust_selected(1),
            KeyCode::Esc => self.notice = None,
            _ => {}
        }
    }

    pub fn handle_mouse(&mut self, action: MouseAction, column: u16, row: u16) {
        if let Some(modal) = self.modal {
            match modal {
                Modal::Help => {
                    if action == MouseAction::Click {
                        self.modal = None;
                    }
                }
                Modal::QuitConfirm => {
                    if action == MouseAction::Click {
                        self.click_at(column, row);
                    }
                }
            }
            return;
        }
        if self.edit.is_some() {
            return;
        }
        match action {
            MouseAction::ScrollUp => self.move_selection(-1),
            MouseAction::ScrollDown => self.move_selection(1),
            MouseAction::Click => self.click_at(column, row),
        }
    }

    fn click_at(&mut self, column: u16, row: u16) {
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|hit| hit.contains(column, row))
            .map(|hit| hit.action.clone());
        if let Some(action) = hit {
            self.apply_action(action);
        }
    }

    pub fn apply_action(&mut self, action: Action) {
        match action {
            Action::SwitchTab(tab) => self.switch_tab(tab),
            Action::FocusProvider(id) => self.focus_provider(&id),
            Action::ToggleProvider(id) => {
                self.focus_provider(&id);
                self.toggle_provider(&id);
            }
            Action::MoveProvider { id, up } => self.move_provider(&id, up),
            Action::SelectRow(index) => {
                let max = self.row_count(self.tab).saturating_sub(1);
                self.selected[self.tab.index()] = index.min(max);
            }
            Action::CycleFetch { forward } => self.cycle_fetch(forward),
            Action::CycleTimeRange { forward } => self.cycle_time_range(forward),
            Action::EditField(field) => self.edit_field(field),
            Action::Save => {
                self.save();
            }
            Action::ToggleHelp => self.modal = Some(Modal::Help),
            Action::RequestQuit => self.request_quit(),
            Action::ModalSaveQuit => {
                if self.save() {
                    self.modal = None;
                    self.should_quit = true;
                } else {
                    self.modal = None;
                }
            }
            Action::ModalDiscardQuit => {
                self.modal = None;
                self.should_quit = true;
            }
            Action::ModalCancel => self.modal = None,
        }
    }
}

fn load_chain(table: &toml::Table) -> Vec<String> {
    let mut chain = Vec::new();
    if let Some(spec) = table.get("default_provider").and_then(toml::Value::as_str) {
        for part in spec.split(',') {
            if let Some(id) = vygr_providers::canonical(part.trim()) {
                if !chain.iter().any(|known: &String| known == id) {
                    chain.push(id.to_string());
                }
            }
        }
    }
    if chain.is_empty() {
        chain.push("ddgs".to_string());
    }
    chain
}

fn nested<'a>(table: &'a toml::Table, path: &[&str]) -> Option<&'a toml::Value> {
    let (first, rest) = path.split_first()?;
    let mut value = table.get(*first)?;
    for key in rest {
        value = value.as_table()?.get(*key)?;
    }
    Some(value)
}

fn nested_str(table: &toml::Table, path: &[&str]) -> Option<String> {
    nested(table, path)
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn nested_u32(table: &toml::Table, path: &[&str], default: u32) -> u32 {
    nested(table, path)
        .and_then(toml::Value::as_integer)
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(default)
}

fn nested_usize(table: &toml::Table, path: &[&str], default: usize) -> usize {
    nested(table, path)
        .and_then(toml::Value::as_integer)
        .and_then(|value| usize::try_from(value).ok())
        .unwrap_or(default)
}

fn nested_budget(table: &toml::Table, path: &[&str]) -> Option<f64> {
    nested(table, path).and_then(|value| {
        value
            .as_float()
            .or_else(|| value.as_integer().map(|integer| integer as f64))
    })
}

fn load_research(table: &toml::Table) -> ResearchSettings {
    let defaults = ResearchConf::default();
    let time_range = nested_str(table, &["research", "time_range"]).and_then(|raw| {
        let lowered = raw.to_ascii_lowercase();
        matches!(lowered.as_str(), "day" | "week" | "month" | "year").then_some(lowered)
    });
    ResearchSettings {
        depth_min: nested_u32(table, &["research", "depth_min"], defaults.depth_min),
        depth_max: nested_u32(table, &["research", "depth_max"], defaults.depth_max),
        breadth: nested_u32(table, &["research", "breadth"], defaults.breadth),
        budget_usd: nested_budget(table, &["research", "budget_usd"]),
        max_results_per_query: nested_usize(
            table,
            &["research", "max_results_per_query"],
            defaults.max_results_per_query,
        ),
        fetch_top: nested_usize(table, &["research", "fetch_top"], defaults.fetch_top),
        language: nested_str(table, &["research", "language"]),
        time_range,
    }
}

fn load_llm(table: &toml::Table) -> LlmSettings {
    LlmSettings {
        backend: nested_str(table, &["llm", "backend"]),
        model: nested_str(table, &["llm", "model"]),
        base_url: nested_str(table, &["llm", "base_url"]),
        api_key_env: nested_str(table, &["llm", "api_key_env"]),
    }
}

fn table_entry<'a>(table: &'a mut toml::Table, key: &str) -> &'a mut toml::Table {
    let value = table
        .entry(key.to_string())
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !matches!(value, toml::Value::Table(_)) {
        *value = toml::Value::Table(toml::Table::new());
    }
    match value {
        toml::Value::Table(inner) => inner,
        _ => unreachable!("value was just checked as a table"),
    }
}

fn set_optional_string(table: &mut toml::Table, key: &str, value: &Option<String>) {
    match value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(value) => {
            table.insert(key.to_string(), toml::Value::String(value.to_string()));
        }
        None => {
            table.remove(key);
        }
    }
}

fn apply_to_table(table: &mut toml::Table, app: &App) {
    table.insert(
        "default_provider".to_string(),
        toml::Value::String(app.chain.join(",")),
    );

    {
        let fetch = table_entry(table, "fetch");
        fetch.insert(
            "backend".to_string(),
            toml::Value::String(app.fetch_backend.to_string()),
        );
    }

    {
        let research = table_entry(table, "research");
        research.insert(
            "depth_min".to_string(),
            toml::Value::Integer(app.research.depth_min as i64),
        );
        research.insert(
            "depth_max".to_string(),
            toml::Value::Integer(app.research.depth_max as i64),
        );
        research.insert(
            "breadth".to_string(),
            toml::Value::Integer(app.research.breadth as i64),
        );
        match app.research.budget_usd {
            Some(value) => {
                research.insert("budget_usd".to_string(), toml::Value::Float(value));
            }
            None => {
                research.remove("budget_usd");
            }
        }
        research.insert(
            "max_results_per_query".to_string(),
            toml::Value::Integer(app.research.max_results_per_query as i64),
        );
        research.insert(
            "fetch_top".to_string(),
            toml::Value::Integer(app.research.fetch_top as i64),
        );
        set_optional_string(research, "language", &app.research.language);
        set_optional_string(research, "time_range", &app.research.time_range);
    }

    {
        let llm = table_entry(table, "llm");
        set_optional_string(llm, "backend", &app.llm.backend);
        set_optional_string(llm, "model", &app.llm.model);
        set_optional_string(llm, "base_url", &app.llm.base_url);
        set_optional_string(llm, "api_key_env", &app.llm.api_key_env);
        if llm.is_empty() {
            table.remove("llm");
        }
    }

    {
        let providers = table_entry(table, "providers");
        {
            let searxng = table_entry(providers, "searxng");
            if app.searxng_url.trim().is_empty() {
                searxng.remove("base_url");
            } else {
                searxng.insert(
                    "base_url".to_string(),
                    toml::Value::String(app.searxng_url.trim().to_string()),
                );
            }
            if searxng.is_empty() {
                providers.remove("searxng");
            }
        }
        if providers.is_empty() {
            table.remove("providers");
        }
    }
}

fn is_http_url(value: &str) -> bool {
    (value.starts_with("http://") && value.len() > "http://".len())
        || (value.starts_with("https://") && value.len() > "https://".len())
}

fn is_env_var_name(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn parse_u32(raw: &str, label: &str, min: u32) -> Result<u32, String> {
    let value: u32 = raw
        .parse()
        .map_err(|_| format!("{label}: enter a whole number."))?;
    if value < min {
        return Err(format!("{label}: must be at least {min}."));
    }
    Ok(value)
}

fn parse_usize(raw: &str, label: &str, min: usize) -> Result<usize, String> {
    let value: usize = raw
        .parse()
        .map_err(|_| format!("{label}: enter a whole number."))?;
    if value < min {
        return Err(format!("{label}: must be at least {min}."));
    }
    Ok(value)
}

fn step_u32(current: u32, delta: i8, min: u32) -> u32 {
    if delta < 0 {
        current.saturating_sub(1).max(min)
    } else {
        current.saturating_add(1)
    }
}

fn step_usize(current: usize, delta: i8, min: usize) -> usize {
    if delta < 0 {
        current.saturating_sub(1).max(min)
    } else {
        current.saturating_add(1)
    }
}

fn format_input_number(value: f64) -> String {
    if value.fract().abs() < f64::EPSILON {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with(content: &str) -> (tempfile::TempDir, App) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        if !content.is_empty() {
            std::fs::write(&path, content).unwrap();
        }
        let app = App::new(path, Scope::User, Config::default()).unwrap();
        (tmp, app)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn set_edit_text(app: &mut App, text: &str) {
        let edit = app.edit.as_mut().expect("edit active");
        edit.clear();
        for ch in text.chars() {
            edit.insert(ch);
        }
    }

    #[test]
    fn loads_values_and_saves_while_preserving_unknown_keys() {
        let content = r#"
default_provider = "brave, ddg, unknown, brave"

[fetch]
backend = "donsetch"

[providers.searxng]
base_url = "https://searx.example"
enabled = true

[research]
depth_min = 1
budget_usd = 2.5
language = "en"
keep_me = "yes"

[llm]
model = "test-model"

[custom]
keep = "value"
"#;
        let (_tmp, mut app) = app_with(content);
        assert_eq!(app.chain, vec!["brave", "ddgs"]);
        assert_eq!(app.searxng_url, "https://searx.example");
        assert_eq!(app.fetch_backend, FetchMode::Donsetch);
        assert_eq!(app.research.depth_min, 1);
        assert_eq!(app.research.budget_usd, Some(2.5));
        assert_eq!(app.research.language.as_deref(), Some("en"));
        assert_eq!(app.llm.model.as_deref(), Some("test-model"));

        app.toggle_provider("arxiv");
        app.toggle_provider("brave");
        assert_eq!(app.chain, vec!["ddgs", "arxiv"]);
        assert!(app.save());
        assert!(!app.dirty);
        assert_eq!(
            app.notice.as_ref().map(|n| n.kind),
            Some(NoticeKind::Success)
        );

        let table = store::read_table(&app.path).unwrap();
        assert_eq!(table["default_provider"].as_str(), Some("ddgs,arxiv"));
        assert_eq!(table["custom"]["keep"].as_str(), Some("value"));
        assert_eq!(
            table["providers"]["searxng"]["enabled"].as_bool(),
            Some(true)
        );
        assert_eq!(
            table["providers"]["searxng"]["base_url"].as_str(),
            Some("https://searx.example")
        );
        assert_eq!(table["research"]["keep_me"].as_str(), Some("yes"));
        assert_eq!(table["fetch"]["backend"].as_str(), Some("donsetch"));
        assert_eq!(table["llm"]["model"].as_str(), Some("test-model"));

        let reloaded = App::new(app.path.clone(), Scope::User, Config::default()).unwrap();
        assert_eq!(reloaded.chain, vec!["ddgs", "arxiv"]);
        assert_eq!(reloaded.fetch_backend, FetchMode::Donsetch);
        assert_eq!(reloaded.research.budget_usd, Some(2.5));
        assert_eq!(reloaded.llm.model.as_deref(), Some("test-model"));
    }

    #[test]
    fn provider_rows_follow_chain_order_and_toggles_guard_the_last_provider() {
        let (_tmp, mut app) = app_with("default_provider = \"ddgs,brave\"\n");
        let rows = app.provider_rows();
        assert_eq!(rows.len(), BUILTIN.len() + 1);
        assert_eq!(rows[0], ProviderRow::Provider("ddgs".into()));
        assert_eq!(rows[1], ProviderRow::Provider("brave".into()));
        assert_eq!(rows.last(), Some(&ProviderRow::SearxngUrl));

        app.toggle_provider("brave");
        assert_eq!(app.chain, vec!["ddgs"]);
        app.toggle_provider("ddgs");
        assert_eq!(app.chain, vec!["ddgs"]);
        let notice = app.notice.as_ref().unwrap();
        assert_eq!(notice.kind, NoticeKind::Error);
        assert!(notice.text.contains("at least one"));

        app.toggle_provider("brave");
        assert_eq!(app.chain, vec!["ddgs", "brave"]);
        app.move_provider("brave", true);
        assert_eq!(app.chain, vec!["brave", "ddgs"]);
        assert_eq!(app.selected_provider().as_deref(), Some("brave"));
        app.move_provider("brave", true);
        assert_eq!(app.chain, vec!["brave", "ddgs"]);
    }

    #[test]
    fn fetch_and_research_cycles_and_validation_work() {
        let (_tmp, mut app) = app_with("");
        app.cycle_fetch(true);
        assert_eq!(app.fetch_backend, FetchMode::Donsetch);
        app.cycle_fetch(false);
        assert_eq!(app.fetch_backend, FetchMode::Auto);
        app.cycle_time_range(true);
        assert_eq!(app.research.time_range.as_deref(), Some("day"));
        app.cycle_time_range(false);
        assert_eq!(app.research.time_range, None);

        app.begin_edit(EditField::Research(ResearchField::DepthMin));
        set_edit_text(&mut app, "9");
        app.commit_edit();
        let edit = app.edit.as_ref().expect("invalid edit stays open");
        assert!(edit.error.as_deref().unwrap().contains("depth max"));
        assert_eq!(app.research.depth_min, 2);
        set_edit_text(&mut app, "1");
        app.commit_edit();
        assert!(app.edit.is_none());
        assert_eq!(app.research.depth_min, 1);

        app.begin_edit(EditField::Research(ResearchField::Budget));
        set_edit_text(&mut app, "-1");
        app.commit_edit();
        assert!(app.edit.is_some());
        set_edit_text(&mut app, "1.5");
        app.commit_edit();
        assert!(app.edit.is_none());
        assert_eq!(app.research.budget_usd, Some(1.5));
        app.begin_edit(EditField::Research(ResearchField::Budget));
        set_edit_text(&mut app, "");
        app.commit_edit();
        assert_eq!(app.research.budget_usd, None);

        app.begin_edit(EditField::Research(ResearchField::Language));
        set_edit_text(&mut app, "pt BR");
        app.commit_edit();
        assert!(app.edit.is_some());
        set_edit_text(&mut app, "pt-BR");
        app.commit_edit();
        assert_eq!(app.research.language.as_deref(), Some("pt-br"));

        app.begin_edit(EditField::Llm(LlmField::ApiKeyEnv));
        set_edit_text(&mut app, "sk-secret-key");
        app.commit_edit();
        assert!(app.edit.as_ref().unwrap().error.is_some());
        set_edit_text(&mut app, "OPENAI_API_KEY");
        app.commit_edit();
        assert_eq!(app.llm.api_key_env.as_deref(), Some("OPENAI_API_KEY"));

        app.begin_edit(EditField::Llm(LlmField::BaseUrl));
        set_edit_text(&mut app, "not-a-url");
        app.commit_edit();
        assert!(app.edit.is_some());
        set_edit_text(&mut app, "https://llm.example/v1");
        app.commit_edit();
        assert_eq!(app.llm.base_url.as_deref(), Some("https://llm.example/v1"));

        app.begin_edit(EditField::SearxngUrl);
        set_edit_text(&mut app, "http://searx.local");
        app.commit_edit();
        assert_eq!(app.searxng_url, "http://searx.local");
    }

    #[test]
    fn edit_keys_move_cursor_and_apply_or_cancel() {
        let (_tmp, mut app) = app_with("");
        app.apply_action(Action::SwitchTab(Tab::Llm));
        app.handle_key(key(KeyCode::Down));
        assert_eq!(app.selected_llm_field(), LlmField::Model);
        app.handle_key(key(KeyCode::Enter));
        assert!(app.edit.is_some());
        app.handle_key(key(KeyCode::Char('x')));
        app.handle_key(key(KeyCode::Char('y')));
        app.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        app.handle_key(key(KeyCode::Backspace));
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(app.llm.model.as_deref(), Some("y"));

        app.handle_key(key(KeyCode::Enter));
        app.handle_key(key(KeyCode::Char('z')));
        app.handle_key(key(KeyCode::Esc));
        assert!(app.edit.is_none());
        assert_eq!(app.llm.model.as_deref(), Some("y"));
    }

    #[test]
    fn quit_flow_saves_or_discards_and_dirty_state_is_respected() {
        let (_tmp, mut app) = app_with("");
        app.toggle_provider("brave");
        app.handle_key(key(KeyCode::Char('q')));
        assert_eq!(app.modal, Some(Modal::QuitConfirm));
        assert!(!app.should_quit);
        app.handle_key(key(KeyCode::Esc));
        assert_eq!(app.modal, None);

        app.handle_key(key(KeyCode::Char('q')));
        app.handle_key(key(KeyCode::Char('d')));
        assert!(app.should_quit);
        assert!(store::read_table(&app.path).unwrap().is_empty());

        let (_tmp2, mut saved_app) = app_with("");
        saved_app.toggle_provider("brave");
        saved_app.handle_key(key(KeyCode::Char('q')));
        saved_app.handle_key(key(KeyCode::Char('s')));
        assert!(saved_app.should_quit);
        let table = store::read_table(&saved_app.path).unwrap();
        assert_eq!(table["default_provider"].as_str(), Some("ddgs,brave"));
    }

    #[test]
    fn mouse_clicks_dispatch_to_hits_and_wheel_moves_selection() {
        let (_tmp, mut app) = app_with("default_provider = \"ddgs,brave\"\n");
        let rows = app.provider_rows();
        let brave_index = rows
            .iter()
            .position(|row| *row == ProviderRow::Provider("brave".into()))
            .unwrap();
        let y = 10 + brave_index as u16;
        app.hits = vec![
            HitRegion {
                rect: Rect::new(0, y, 40, 1),
                action: Action::FocusProvider("brave".into()),
            },
            HitRegion {
                rect: Rect::new(2, y, 3, 1),
                action: Action::ToggleProvider("brave".into()),
            },
        ];
        app.handle_mouse(MouseAction::Click, 3, y);
        assert_eq!(app.chain, vec!["ddgs"]);

        let before = app.selected_index();
        app.handle_mouse(MouseAction::ScrollDown, 0, 0);
        assert_eq!(app.selected_index(), before + 1);
        app.handle_mouse(MouseAction::ScrollUp, 0, 0);
        assert_eq!(app.selected_index(), before);
    }

    #[test]
    fn save_creates_missing_parents_and_rejects_an_empty_chain() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested").join("config.toml");
        let mut app = App::new(path.clone(), Scope::User, Config::default()).unwrap();
        app.chain.clear();
        assert!(!app.save());
        assert!(!path.exists());
        assert_eq!(
            app.notice.as_ref().map(|notice| notice.kind),
            Some(NoticeKind::Error)
        );
        app.chain.push("ddgs".into());
        app.chain.push("donsetch".into());
        assert!(app.save());
        assert!(path.exists());
        let table = store::read_table(&path).unwrap();
        assert_eq!(table["default_provider"].as_str(), Some("ddgs,donsetch"));
    }
}
