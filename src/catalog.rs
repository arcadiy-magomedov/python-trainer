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

pub fn load() -> serde_json::Result<Vec<Exercise>> {
    #[derive(Deserialize)]
    struct Group {
        skill: Skill,
        drills: Vec<Drill>,
    }
    let groups: Vec<Group> = serde_json::from_str(include_str!("drills.json"))?;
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
