//! Bilingual export/import of names for external translation workflows.

use anatomy_core::{Anatomy, Lang};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// Vietnamese translation overlay stored at `packs/<id>/i18n/vi.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ViNames {
    #[serde(default)]
    pub structures: BTreeMap<String, String>,
    #[serde(default)]
    pub nodes: BTreeMap<String, String>,
    #[serde(default)]
    pub systems: BTreeMap<String, String>,
}

impl ViNames {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Apply a Vietnamese overlay to an anatomy model (fills every `*_vi` field).
pub fn apply_vi(anatomy: &mut Anatomy, vi: &ViNames) {
    for s in &mut anatomy.systems {
        if let Some(v) = vi.systems.get(&s.number.to_string()) {
            s.name_vi = Some(v.clone());
        }
    }
    for n in &mut anatomy.nodes {
        if let Some(v) = vi.nodes.get(&n.slug) {
            n.name_vi = Some(v.clone());
        }
    }
    for s in &mut anatomy.structures {
        if let Some(v) = vi.structures.get(&s.slug) {
            s.name_vi = Some(v.clone());
        }
    }
}

/// One line of the translation export (JSONL).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct I18nEntry {
    /// `n:<node-slug>` | `s:<structure-slug>` | `sys:<number>`
    pub key: String,
    /// `node` | `structure` | `system`
    pub kind: String,
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub vi: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub variant: bool,
}

/// Build all translatable name entries from an anatomy (English source).
pub fn export_entries(anatomy: &Anatomy) -> Vec<I18nEntry> {
    let mut out = Vec::new();
    for sys in &anatomy.systems {
        out.push(I18nEntry {
            key: format!("sys:{}", sys.number),
            kind: "system".into(),
            en: sys.name_en.clone(),
            vi: sys.name_vi.clone().unwrap_or_default(),
            context: None,
            system: None,
            regions: None,
            variant: false,
        });
    }
    for (i, n) in anatomy.nodes.iter().enumerate() {
        let mut ctx: Vec<String> = anatomy.node_path(i as u32).iter().filter_map(|&p| anatomy.nodes.get(p as usize)).map(|p| p.name_en.clone()).collect();
        ctx.pop(); // drop self
        out.push(I18nEntry {
            key: format!("n:{}", n.slug),
            kind: "node".into(),
            en: n.name_en.clone(),
            vi: n.name_vi.clone().unwrap_or_default(),
            context: if ctx.is_empty() { None } else { Some(ctx.join(" > ")) },
            system: None,
            regions: None,
            variant: false,
        });
    }
    for s in &anatomy.structures {
        let ctx: Vec<String> = anatomy.node_path(s.node).iter().filter_map(|&p| anatomy.nodes.get(p as usize)).map(|p| p.name_en.clone()).collect();
        let system = s
            .systems
            .first()
            .map(|&idx| anatomy.system_name(idx, Lang::En))
            .filter(|t| !t.is_empty());
        let regs: Vec<String> = s.regions.iter().filter_map(|&r| anatomy.nodes.get(r as usize)).map(|r| r.name_en.clone()).collect();
        out.push(I18nEntry {
            key: format!("s:{}", s.slug),
            kind: "structure".into(),
            en: s.name_en.clone(),
            vi: s.name_vi.clone().unwrap_or_default(),
            context: if ctx.is_empty() { None } else { Some(ctx.join(" > ")) },
            system,
            regions: if regs.is_empty() { None } else { Some(regs.join(", ")) },
            variant: s.variant,
        });
    }
    out
}

/// Write translation entries as JSONL.
pub fn write_entries_jsonl(entries: &[I18nEntry], path: &Path) -> Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = std::fs::File::create(path)?;
    let mut w = std::io::BufWriter::new(file);
    for e in entries {
        serde_json::to_writer(&mut w, e)?;
        w.write_all(b"\n")?;
    }
    w.flush()?;
    Ok(())
}

/// Read a translated JSONL file; accepts records with `key` + `vi` (or `translation`).
pub fn read_translations(path: &Path) -> Result<HashMap<String, String>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut out = HashMap::new();
    for (ln, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let v: serde_json::Value = serde_json::from_str(line).with_context(|| format!("{}:{}: invalid json", path.display(), ln + 1))?;
        let key = v.get("key").and_then(|x| x.as_str()).unwrap_or("");
        let trans = v
            .get("vi")
            .and_then(|x| x.as_str())
            .or_else(|| v.get("translation").and_then(|x| x.as_str()))
            .unwrap_or("");
        if key.is_empty() {
            continue;
        }
        let trans = trans.trim();
        if !trans.is_empty() {
            out.insert(key.to_string(), trans.to_string());
        }
    }
    Ok(out)
}

/// Merge translated entries (keyed `s:slug`, `n:slug`, `sys:number`) into a ViNames overlay.
pub fn merge_translations(vi: &mut ViNames, translations: &HashMap<String, String>) -> Result<usize> {
    let mut count = 0;
    for (key, val) in translations {
        if let Some(rest) = key.strip_prefix("s:") {
            vi.structures.insert(rest.to_string(), val.clone());
            count += 1;
        } else if let Some(rest) = key.strip_prefix("n:") {
            vi.nodes.insert(rest.to_string(), val.clone());
            count += 1;
        } else if let Some(rest) = key.strip_prefix("sys:") {
            vi.systems.insert(rest.to_string(), val.clone());
            count += 1;
        } else {
            bail!("unknown key prefix in translation file: {key}");
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_roundtrip() {
        let mut vi = ViNames::default();
        let mut map = HashMap::new();
        map.insert("s:femur-l".to_string(), "Xương đùi (trái)".to_string());
        map.insert("n:skeletal-system".to_string(), "Hệ xương".to_string());
        map.insert("sys:1".to_string(), "Hệ xương".to_string());
        assert_eq!(merge_translations(&mut vi, &map).unwrap(), 3);
        assert_eq!(vi.structures.get("femur-l").unwrap(), "Xương đùi (trái)");
        assert_eq!(vi.systems.get("1").unwrap(), "Hệ xương");
    }
}
