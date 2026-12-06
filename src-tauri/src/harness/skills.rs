use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use super::file_state::{safe_resolve, smills_home_dir};

const BUILTIN_FLOCK_SKILL: &str = include_str!("builtin_skills/flock/SKILL.md");
const BUILTIN_REVIEW_SKILL: &str = include_str!("builtin_skills/code-review/SKILL.md");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillMeta {
    pub name: String,
    pub description: String,
    pub icon: String,
    pub source: String,
    pub disable_model_invocation: bool,
    pub disable_slash_command: bool,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct LoadedSkill {
    pub meta: SkillMeta,
    pub body: String,
    pub dir: PathBuf,
}

pub fn builtin_skills_dir() -> PathBuf {
    let dir = smills_home_dir().join("builtin").join("skills");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn user_skills_dir() -> PathBuf {
    let dir = smills_home_dir().join("skills");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn sync_builtin_skills() {
    let root = builtin_skills_dir();
    let _ = fs::remove_dir_all(root.join("ask"));
    let entries = [
        ("flock", BUILTIN_FLOCK_SKILL),
        ("code-review", BUILTIN_REVIEW_SKILL),
    ];
    for (slug, content) in entries {
        let dir = root.join(slug);
        if fs::create_dir_all(&dir).is_ok() {
            let file = dir.join("SKILL.md");
            let needs_write = fs::read_to_string(&file)
                .map(|cur| cur != content)
                .unwrap_or(true);
            if needs_write {
                let _ = fs::write(&file, content);
            }
        }
    }
}

fn parse_frontmatter(raw: &str, fallback_name: &str, source: &str, path: &Path) -> LoadedSkill {
    let norm = raw.replace("\r\n", "\n");
    let mut name = fallback_name.to_string();
    let mut description = String::new();
    let mut icon = "spark".to_string();
    let mut disable_model_invocation = false;
    let mut disable_slash_command = false;
    let mut body = norm.trim().to_string();

    if let Some(rest) = norm.strip_prefix("---\n") {
        if let Some(end_idx) = rest.find("\n---\n") {
            let fm = &rest[..end_idx];
            body = rest[end_idx + 5..].trim().to_string();
            for line in fm.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches(['"', '\'']).to_string();
                    match key.as_str() {
                        "name" if !val.is_empty() => name = val,
                        "description" => description = val,
                        "icon" if !val.is_empty() => icon = val,
                        "disable-model-invocation" => {
                            disable_model_invocation = val.eq_ignore_ascii_case("true");
                        }
                        "disable-slash-command" => {
                            disable_slash_command = val.eq_ignore_ascii_case("true");
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    LoadedSkill {
        meta: SkillMeta {
            name,
            description,
            icon,
            source: source.to_string(),
            disable_model_invocation,
            disable_slash_command,
            path: path.to_string_lossy().replace('\\', "/"),
        },
        body,
        dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
    }
}

fn scan_skills_root(root: &Path, source: &str, out: &mut BTreeMap<String, LoadedSkill>) {
    let Ok(rd) = fs::read_dir(root) else { return; };
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let skill_file = dir.join("SKILL.md");
        if !skill_file.is_file() {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&skill_file) else { continue; };
        let fallback = entry.file_name().to_string_lossy().to_string();
        let parsed = parse_frontmatter(&raw, &fallback, source, &skill_file);
        out.insert(parsed.meta.name.to_ascii_lowercase(), parsed);
    }
}

pub fn discover_skills(project_root: Option<&str>) -> Vec<LoadedSkill> {
    sync_builtin_skills();
    let mut map: BTreeMap<String, LoadedSkill> = BTreeMap::new();
    scan_skills_root(&builtin_skills_dir(), "builtin", &mut map);
    scan_skills_root(&user_skills_dir(), "user", &mut map);
    if let Ok(proj) = safe_resolve(project_root, ".") {
        scan_skills_root(&proj.join(".smills").join("skills"), "project", &mut map);
    }
    map.into_values().collect()
}

pub fn list_skill_metas(project_root: Option<&str>) -> Vec<SkillMeta> {
    discover_skills(project_root)
        .into_iter()
        .map(|s| s.meta)
        .collect()
}

pub fn load_skill_content(
    project_root: Option<&str>,
    name: &str,
    sub_file: Option<&str>,
) -> Result<(SkillMeta, String), String> {
    let target = name.trim().to_ascii_lowercase();
    let skills = discover_skills(project_root);
    let Some(found) = skills
        .into_iter()
        .find(|s| s.meta.name.to_ascii_lowercase() == target)
    else {
        return Err(format!("Skill '{}' not found.", name));
    };

    if let Some(rel) = sub_file.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(rel);
        for c in p.components() {
            if matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
                return Err("Invalid skill file path.".to_string());
            }
        }
        let full = found.dir.join(p);
        let text = fs::read_to_string(&full)
            .map_err(|e| format!("Cannot read skill file '{}': {}", rel, e))?;
        return Ok((found.meta, text));
    }

    Ok((found.meta, found.body))
}

pub fn build_skills_catalog_hint(project_root: Option<&str>) -> String {
    let skills: Vec<SkillMeta> = list_skill_metas(project_root)
        .into_iter()
        .filter(|s| !s.disable_model_invocation)
        .collect();
    if skills.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = skills
        .iter()
        .map(|s| format!("- `{}`: {}", s.name, s.description))
        .collect();
    format!(
        "<available_skills>\nUse `read_skill(name)` to load full instructions on demand:\n{}\n</available_skills>",
        lines.join("\n")
    )
}
