use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Skill {
    pub area: String,
    pub topic: String,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Drill {
    pub id: String,
    #[serde(default)]
    pub starter: Option<String>,
    #[serde(default)]
    pub reference: Option<String>,
    pub title: String,
    pub family: String,
    pub arg: String,
    #[serde(default)]
    pub files: bool,
    #[serde(default)]
    pub adapter: String,
    #[serde(default)]
    pub level: usize,
    #[serde(default)]
    pub prerequisites: Vec<String>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub scenario: Option<String>,
    pub prompt: String,
    #[serde(default)]
    pub output: String,
    pub hint: String,
    pub solution: String,
    pub why: String,
    #[serde(default)]
    pub cases: Vec<(Value, Value)>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Exercise {
    pub skill: Skill,
    pub drill: Drill,
}

impl Exercise {
    pub fn starter(&self) -> String {
        self.drill
            .starter
            .clone()
            .unwrap_or_else(|| format!("def solve({}):\n    ", self.drill.arg))
    }
}

impl Drill {
    pub fn root(&self) -> &str {
        self.id.split(':').next().unwrap_or(&self.id)
    }

    pub fn manual_only(&self) -> bool {
        self.id.contains(':')
    }

    pub fn featured(&self) -> bool {
        !self.manual_only()
            && self
                .origin
                .as_deref()
                .is_some_and(|s| s.starts_with("Copilot "))
    }

    pub fn format(&self) -> &'static str {
        if self.starter.is_some() {
            "Repair"
        } else if self.adapter == "counterexample" {
            "Break it"
        } else {
            "Build"
        }
    }

    pub fn same_contract(&self, other: &Self) -> bool {
        self.arg == other.arg && self.kind() == other.kind() && self.cases == other.cases
    }

    pub fn instructions(&self) -> String {
        if self.output.is_empty() {
            return self.prompt.clone();
        }
        if self.starter.is_some() {
            format!(
                "Fix the code in the editor.\n{}\n{}",
                self.prompt, self.output
            )
        } else if self.id.contains(':') {
            format!("1. {}\n2. {}", self.prompt, self.output)
        } else {
            format!("{}\n{}", self.prompt, self.output)
        }
    }

    pub fn kind(&self) -> &str {
        if self.files { "files" } else { &self.adapter }
    }
}

pub fn restore_variant(items: &mut Vec<Exercise>, saved: Exercise) {
    if saved.drill.manual_only() {
        items.push(refresh_cached(items, saved));
    } else if let Some(existing) = items
        .iter_mut()
        .find(|item| item.drill.id == saved.drill.id)
    {
        // Copilot adds a checked example to a real problem, not a second library entry.
        if saved.drill.featured()
            && saved.drill.cases.get(1..) == Some(existing.drill.cases.as_slice())
        {
            existing.drill.cases.insert(0, saved.drill.cases[0].clone());
        }
        existing.drill.origin = saved.drill.origin;
        existing.drill.scenario = saved.drill.scenario;
    }
}

pub fn refresh_cached(items: &[Exercise], saved: Exercise) -> Exercise {
    let Some((base, mode)) = saved.drill.id.split_once(':') else {
        return saved;
    };
    if !crate::recipes::EXTRA.contains(&mode) {
        return saved;
    }
    let Some(seed) = items.iter().find(|e| e.drill.id == base) else {
        return saved;
    };
    let mut current = crate::recipes::variant(seed, mode);
    if !current.drill.same_contract(&saved.drill) {
        return saved;
    }
    current.drill.origin = saved.drill.origin;
    current.drill.scenario = saved.drill.scenario;
    current
}

#[derive(Deserialize)]
struct Group {
    skill: Skill,
    drills: Vec<Drill>,
}

pub fn load() -> anyhow::Result<Vec<Exercise>> {
    let mut items = seeds()?;
    let count = items.len();
    #[derive(Deserialize)]
    struct Mission {
        parent: String,
        #[serde(flatten)]
        drill: Drill,
    }
    let missions: Vec<Mission> = serde_json::from_str(include_str!("missions.json"))?;
    for mut mission in missions {
        let parent = items[..count]
            .iter()
            .find(|item| item.drill.id == mission.parent)
            .ok_or_else(|| anyhow::anyhow!("Missing mission parent {}", mission.parent))?;
        mission
            .drill
            .prerequisites
            .clone_from(&parent.drill.prerequisites);
        items.push(Exercise {
            skill: parent.skill.clone(),
            drill: mission.drill,
        });
    }
    let groups: Vec<Group> = serde_json::from_str(include_str!("exercism/drills.json"))?;
    let mut fixtures: std::collections::HashMap<String, Vec<(Value, Value)>> =
        serde_json::from_str(include_str!("exercism/cases.json"))?;
    for group in groups {
        for mut drill in group.drills {
            drill.cases = fixtures
                .remove(&drill.id)
                .ok_or_else(|| anyhow::anyhow!("Missing Exercism cases for {}", drill.id))?;
            drill.origin = Some("Exercism".into());
            items.push(Exercise {
                skill: group.skill.clone(),
                drill,
            });
        }
    }
    anyhow::ensure!(fixtures.is_empty(), "Unmapped Exercism cases");
    let mut ids = std::collections::HashSet::new();
    for item in &items {
        anyhow::ensure!(
            !item.drill.cases.is_empty() && ids.insert(&item.drill.id),
            "Empty or duplicate drill {}",
            item.drill.id
        );
    }
    for i in 0..count {
        for mode in crate::recipes::OFFLINE {
            items.push(crate::recipes::variant(&items[i], mode));
        }
    }
    Ok(items)
}

pub fn seeds() -> serde_json::Result<Vec<Exercise>> {
    let mut groups: Vec<Group> = serde_json::from_str(include_str!("drills.json"))?;
    groups.extend(serde_json::from_str::<Vec<Group>>(include_str!(
        "practical.json"
    ))?);
    groups.extend(serde_json::from_str::<Vec<Group>>(include_str!(
        "extended.json"
    ))?);
    Ok(groups
        .into_iter()
        .flat_map(|group| {
            group.drills.into_iter().map(move |drill| Exercise {
                skill: group.skill.clone(),
                drill,
            })
        })
        .collect())
}
