//! Curated compatibility-fact schema (subject × context × relation).
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

/// How a fact becomes visible for a host + recipe/recommendation set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MatchMode {
    /// Warn only when `subject` appears in launch text, proposals, or recipes.
    #[default]
    Subject,
    /// Warn whenever the host context matches (compositor limits, etc.).
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Incompatible,
    Degraded,
    Preferred,
    Requires,
}

impl Relation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Incompatible => "incompatible",
            Self::Degraded => "degraded",
            Self::Preferred => "preferred",
            Self::Requires => "requires",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    Curated,
    Note,
    Url,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Low,
    Moderate,
    High,
}

impl Confidence {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Moderate => "moderate",
            Self::High => "high",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextKind {
    Compositor,
    Desktop,
    Gpu,
    Distro,
}

impl ContextKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compositor => "compositor",
            Self::Desktop => "desktop",
            Self::Gpu => "gpu",
            Self::Distro => "distro",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactContext {
    pub kind: ContextKind,
    /// Normalized token such as `niri`, `amd`, or `arch`.
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub kind: EvidenceKind,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    pub confidence: Confidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatFact {
    pub id: String,
    /// Token/tool/app id (`gamemoderun`, `steamlink`, …).
    pub subject: String,
    pub context: FactContext,
    /// Extra host dimensions that must also match (e.g. NVIDIA + niri).
    #[serde(default)]
    pub also: Vec<FactContext>,
    pub relation: Relation,
    pub summary: String,
    /// JSON field name is `match` (reserved keyword in Rust).
    #[serde(rename = "match", default)]
    pub match_mode: MatchMode,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactPack {
    pub schema_version: u32,
    /// Human note for pack maintainers (ignored by matching).
    #[serde(default)]
    pub notes: Option<String>,
    pub facts: Vec<CompatFact>,
}

/// A fact that matched the current host context and subject set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompatWarning {
    pub fact_id: String,
    pub subject: String,
    pub context_kind: ContextKind,
    pub context_id: String,
    pub relation: Relation,
    pub summary: String,
    pub confidence: Confidence,
    pub evidence_kind: EvidenceKind,
    pub evidence_note: Option<String>,
    pub evidence_url: Option<String>,
}

impl CompatWarning {
    pub fn from_fact(fact: &CompatFact) -> Self {
        Self {
            fact_id: fact.id.clone(),
            subject: fact.subject.clone(),
            context_kind: fact.context.kind,
            context_id: fact.context.id.clone(),
            relation: fact.relation,
            summary: fact.summary.clone(),
            confidence: fact.evidence.confidence,
            evidence_kind: fact.evidence.kind,
            evidence_note: fact.evidence.note.clone(),
            evidence_url: fact.evidence.url.clone(),
        }
    }

    /// One-line display for Optimize / CLI; never mutates launch text.
    pub fn display_line(&self) -> String {
        format!(
            "[{}] {} on {} {} ({}): {}",
            self.relation.as_str(),
            self.subject,
            self.context_kind.as_str(),
            self.context_id,
            self.confidence.as_str(),
            self.summary
        )
    }
}
