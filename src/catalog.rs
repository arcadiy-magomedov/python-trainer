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
    pub prompt: String,
    pub hint: String,
    pub solution: String,
    pub why: String,
    pub cases: Vec<(Value, Value)>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Exercise {
    pub skill: Skill,
    pub drill: Drill,
}

impl Exercise {
    pub fn starter(&self) -> String {
        format!("def solve({}):\n    ", self.drill.arg)
    }
}

impl Drill {
    pub fn kind(&self) -> &str {
        if self.files { "files" } else { &self.adapter }
    }
}

pub fn load() -> serde_json::Result<Vec<Exercise>> {
    let mut items = seeds()?;
    let count = items.len();
    for i in 0..count {
        for mode in crate::recipes::OFFLINE {
            items.push(crate::recipes::variant(&items[i], mode));
        }
    }
    Ok(items)
}

pub fn seeds() -> serde_json::Result<Vec<Exercise>> {
    #[derive(Deserialize)]
    struct Group {
        skill: Skill,
        drills: Vec<Drill>,
    }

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
