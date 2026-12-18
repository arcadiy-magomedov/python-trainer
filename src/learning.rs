use crate::{catalog::Exercise, store::Stats};
use std::{
    collections::{HashMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

pub const DAY: i64 = 86400;
pub const LEVELS: [&str; 4] = ["Recall", "Variation", "Composition", "Fluent"];
const INTERVALS: [i64; 5] = [1, 3, 7, 14, 30];

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Default)]
pub struct Progress {
    pub stage: usize,
    stage_problems: HashSet<String>,
    mastered: HashSet<String>,
    pub independent: usize,
    pub due: i64,
    pub last: i64,
    pub interval: usize,
    pub weak: bool,
    pub last_id: i64,
    pub streak: usize,
    pub fresh: usize,
    pub solves: Vec<u64>,
}

pub struct Observation {
    pub id: i64,
    pub at: i64,
    pub passed: Option<bool>,
    pub independent: bool,
    pub solve_ms: Option<u64>,
}

impl Progress {
    fn observe(&mut self, root: &str, fresh: bool, eligible: bool, event: Observation) {
        let cold = self.last != 0 && event.at - self.last >= DAY;
        self.last = event.at;
        self.last_id = event.id;
        if let Some(ms) = event.solve_ms {
            self.solves.push(ms);
        }
        let Some(pass) = event.passed else { return };
        if fresh {
            self.fresh += 1;
        }
        self.weak = !pass || !event.independent;
        if self.weak {
            self.streak = 0;
            self.due = event.at + DAY;
            self.interval = 0;
            if !pass && event.independent && self.stage == 3 {
                self.stage = 2;
                self.stage_problems.clear();
            }
            return;
        }
        self.streak += 1;
        if !eligible {
            return;
        }
        if fresh {
            self.independent += 1;
        }
        self.mastered.insert(root.into());
        // Each stage requires different problems. A delayed review can count for
        // a later stage, but cannot count as a fresh problem or a second root.
        if self.stage < 2 {
            self.stage_problems.insert(root.into());
            if self.stage_problems.len() == 2 {
                self.stage += 1;
                self.stage_problems.clear();
            }
        } else if self.stage == 2 {
            if self.stage_problems.len() < 2 {
                self.stage_problems.insert(root.into());
            } else if cold && !self.stage_problems.contains(root) {
                self.stage = 3;
            }
        }
        if self.due == 0 || event.at >= self.due {
            if self.due > 0 {
                self.interval = (self.interval + 1).min(INTERVALS.len() - 1);
            }
            self.due = event.at + INTERVALS[self.interval] * DAY;
        }
        if self.stage == 2 && self.stage_problems.len() == 2 {
            self.due = event.at + DAY;
        }
    }

    pub fn summary(&self, time: i64) -> String {
        let due = if self.due == 0 {
            "unscheduled".into()
        } else if self.due <= time {
            "due".into()
        } else {
            format!("in {}h", (self.due - time + 3599) / 3600)
        };
        let times = if self.solves.is_empty() {
            String::new()
        } else {
            let mut values = self.solves.clone();
            values.sort_unstable();
            let median = (values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2;
            format!(
                "  Best/avg/median: {}/{}/{}s",
                values[0] / 1000,
                values.iter().sum::<u64>() / values.len() as u64 / 1000,
                median / 1000
            )
        };
        let days = (time - self.last).max(0) / DAY;
        format!(
            "{} | fresh first passes {}/{} | streak {} | last {days}d ago | review {due}{times}",
            LEVELS[self.stage], self.independent, self.fresh, self.streak
        )
    }
}

#[derive(Default)]
pub struct Learning {
    pub vocabulary: crate::vocabulary::Vocabulary,
    pub skills: HashMap<String, Progress>,
    last_practice: HashMap<String, i64>,
    pub last_problem: HashMap<String, i64>,
    recent_areas: HashMap<String, i64>,
    last_format: Option<&'static str>,
}

impl Learning {
    pub fn with_vocabulary(vocabulary: crate::vocabulary::Vocabulary) -> Self {
        Self {
            vocabulary,
            ..Self::default()
        }
    }

    pub fn record(&mut self, item: &Exercise, event: Observation) {
        self.last_problem
            .insert(item.drill.root().to_owned(), event.id);
        self.recent_areas.insert(item.skill.area.clone(), event.id);
        self.last_format = Some(item.drill.format());
        let root = item.drill.root();
        let previous = self.last_practice.insert(root.to_owned(), event.at);
        let eligible =
            !item.drill.manual_only() && previous.is_none_or(|when| event.at - when >= DAY);
        self.skills
            .entry(item.skill.name.clone())
            .or_default()
            .observe(root, previous.is_none(), eligible, event);
    }

    pub fn unlocked(&self, e: &Exercise) -> bool {
        e.drill
            .prerequisites
            .iter()
            .all(|k| self.skills.get(k).is_some_and(|s| s.mastered.len() >= 2))
    }

    pub fn select(
        &self,
        items: &[Exercise],
        stats: &[Stats],
        current: i64,
        time: i64,
        focus: Option<&str>,
        seed: u64,
    ) -> Option<(usize, &'static str, crate::vocabulary::Goal)> {
        use crate::vocabulary::Mode;
        let preferred = Mode::rotation(current);
        let rotation = [0, 1, 2, 3, 0, 1, 2, 3, 0, 1];
        let start = current as usize % rotation.len();
        let empty = Progress::default();
        items
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                if e.drill.manual_only() {
                    return None;
                }
                if let Some(area) = focus {
                    if e.skill.area != area && e.skill.name != area {
                        return None;
                    }
                } else if !self.unlocked(e) {
                    return None;
                }
                let p = self.skills.get(&e.skill.name).unwrap_or(&empty);
                let last = self
                    .last_problem
                    .get(e.drill.root())
                    .copied()
                    .unwrap_or(0)
                    .max(stats[i].last_id);
                let fresh = last == 0 && stats[i].shown == 0;
                let goal = if e.drill.starter.is_some() || e.drill.kind() == "counterexample" {
                    crate::vocabulary::Goal::default()
                } else {
                    self.vocabulary.plan(&e.drill, preferred)
                };
                let api_priority = match (preferred, goal.mode) {
                    (Mode::Free, Mode::Transfer) => 0,
                    (Mode::Free, _) => 1,
                    (wanted, actual) if wanted == actual => 0,
                    _ => 1,
                };
                let cold_wait = p.stage == 2 && p.stage_problems.len() == 2 && time - p.last < DAY;
                let due = p.due > 0 && time >= p.due;
                let remediation = p.weak && current - p.last_id >= 2;
                let target = p.stage.min(2);
                let level = e.drill.level;
                let category = if due {
                    0
                } else if p.weak {
                    1
                } else if level == 2 {
                    3
                } else {
                    2
                };
                let turn = (0..10)
                    .find(|n| rotation[(start + n) % 10] == category)
                    .unwrap_or(10);
                let reason = if !fresh {
                    "Review: you've seen this problem before."
                } else if e.drill.starter.is_some() {
                    "Bug hunt: run the starter with F5, then fix it."
                } else if e.drill.kind() == "counterexample" {
                    "Break it: find any input that exposes the bug."
                } else if remediation {
                    "Follow-up after a difficult drill"
                } else if due {
                    "Scheduled review"
                } else if level == 2 {
                    "Combine skills"
                } else if p.last == 0 {
                    "New skill"
                } else {
                    "Same skill, new problem"
                };
                let last_area = self.recent_areas.get(&e.skill.area).copied().unwrap_or(0);
                let repeated_area = last_area > 0 && current - last_area < 2;
                let repeated_format = self.last_format == Some(e.drill.format());
                // Prefer a new problem even over a weak-skill review. In a small focused
                // pool, fall back to the oldest problem rather than repeating the last one.
                let rank = (
                    !fresh,
                    if last > 0 && current - last < 8 {
                        last
                    } else {
                        0
                    },
                    cold_wait || repeated_area,
                    !remediation,
                    (
                        !fresh && p.stage_problems.contains(e.drill.root()),
                        if remediation { 0 } else { api_priority },
                    ),
                    repeated_format,
                    level.abs_diff(target),
                    turn,
                    last,
                    p.last_id,
                    !e.drill.featured(),
                    shuffle(seed, current, &e.drill.id),
                );
                Some((rank, (i, reason, goal)))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, choice)| choice)
    }
}

fn shuffle(seed: u64, turn: i64, id: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    (seed, turn, id).hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scheduler_prefers_a_new_api_then_recalls_it_without_hints() {
        use crate::vocabulary::Mode;
        let items = crate::catalog::load().unwrap();
        let mut stats = vec![Stats::default(); items.len()];
        let mut state = Learning::default();
        let (first, _, goal) = state
            .select(&items, &stats, 2, 100, Some("Filter and transform"), 0)
            .unwrap();
        assert_eq!(goal.mode, Mode::Discover);
        stats[first].shown = 1;
        state.vocabulary.record(2, &goal, &goal.names, true, true);
        let (second, _, next) = state
            .select(&items, &stats, 6, 200, Some("Filter and transform"), 0)
            .unwrap();
        assert_ne!(first, second);
        assert_eq!(next.mode, Mode::Recall);
        assert_eq!(next.names, goal.names);
        let (_, _, free) = state.select(&items, &stats, 4, 300, None, 0).unwrap();
        assert!(!free.required());
    }

    #[test]
    fn prerequisites_and_repeated_exposures_do_not_create_credit() {
        let items = crate::catalog::load().unwrap();
        let mut state = Learning::default();
        let next = items.iter().find(|e| e.drill.id == "csv-columns").unwrap();
        let event = |id| Observation {
            id,
            at: id,
            passed: Some(true),
            independent: true,
            solve_ms: None,
        };
        state.record(&items[0], event(1));
        state.record(&items[0], event(2));
        assert!(!state.unlocked(next));
        state.record(&items[1], event(3));
        assert!(state.unlocked(next));
        let stats = vec![Stats {
            shown: 1,
            last_id: 3,
            ..Stats::default()
        }];
        let choice = state.select(&items[..1], &stats, 3, 4, None, 1).unwrap();
        assert_eq!(choice.0, 0);
        assert!(choice.1.contains("Review"));
    }

    #[test]
    fn old_remixes_are_one_problem_and_do_not_block_a_new_parsing_task() {
        let items = crate::catalog::load().unwrap();
        let mut state = Learning::default();
        let mut stats = vec![Stats::default(); items.len()];
        for (i, slug) in ["headers:size", "headers:reverse", "domains:size"]
            .iter()
            .enumerate()
        {
            let index = items.iter().position(|e| e.drill.id == *slug).unwrap();
            stats[index].shown = 1;
            state.record(
                &items[index],
                Observation {
                    id: i as i64 + 1,
                    at: 100,
                    passed: Some(true),
                    independent: true,
                    solve_ms: None,
                },
            );
        }
        assert_eq!(state.skills["Split structured text"].fresh, 2);
        let (i, _, _) = state
            .select(&items, &stats, 3, 101, Some("Split structured text"), 17)
            .unwrap();
        assert!(!items[i].drill.manual_only());
        assert!(!matches!(items[i].drill.root(), "headers" | "domains"));
    }

    #[test]
    fn automatic_rotation_exhausts_unseen_roots_before_replaying_any() {
        let items = crate::catalog::load().unwrap();
        let mut stats = vec![Stats::default(); items.len()];
        let mut state = Learning::default();
        let count = items.iter().filter(|e| !e.drill.manual_only()).count();
        let mut formats = HashSet::new();
        for turn in 0..count + 15 {
            let (i, _, _) = state
                .select(&items, &stats, turn as i64, 200, None, 17)
                .unwrap();
            let item = &items[i];
            assert!(!item.drill.manual_only());
            if turn < count {
                assert_eq!(stats[i].shown, 0, "{}", item.drill.id);
            }
            if stats[i].shown > 0 {
                assert!(turn as i64 - stats[i].last_id >= 8);
            }
            formats.insert(item.drill.format());
            stats[i].shown += 1;
            stats[i].last_id = turn as i64 + 1;
            state.record(
                item,
                Observation {
                    id: turn as i64 + 1,
                    at: 200,
                    passed: Some(true),
                    independent: true,
                    solve_ms: None,
                },
            );
        }
        assert_eq!(formats.len(), 3);
    }

    #[test]
    fn every_skill_can_recover_and_reach_cold_transfer() {
        let items = crate::catalog::load().unwrap();
        let mut state = Learning::default();
        for skill in items.iter().map(|e| &e.skill.name).collect::<HashSet<_>>() {
            let mut time = 100;
            let pool: Vec<_> = items
                .iter()
                .filter(|e| &e.skill.name == skill && !e.drill.manual_only())
                .collect();
            assert!(pool.len() >= 3, "Too few distinct tasks: {skill}");
            for (index, pass, independent) in [
                (0, false, true),
                (1, true, false),
                (0, true, true),
                (1, true, true),
                (2, true, true),
                (0, true, true),
                (1, true, true),
                (2, true, true),
            ] {
                state.record(
                    pool[index],
                    Observation {
                        id: time,
                        at: time,
                        passed: Some(pass),
                        independent,
                        solve_ms: None,
                    },
                );
                assert!(state.skills[skill].stage < 3);
                time += DAY;
            }
            assert_eq!(state.skills[skill].fresh, 3);
            state.record(
                pool[0],
                Observation {
                    id: time,
                    at: time,
                    passed: Some(true),
                    independent: true,
                    solve_ms: None,
                },
            );
            assert_eq!(state.skills[skill].stage, 3);
        }
    }
}
