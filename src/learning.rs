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
    pub credit: usize,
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
    pub fn observe(&mut self, level: usize, fresh: bool, event: Observation) {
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
                self.credit = 2;
            }
            return;
        }
        self.streak += 1;
        if !fresh {
            return;
        }
        self.independent += 1;
        if level == self.stage && self.stage < 3 {
            if self.credit < 2 {
                self.credit += 1;
                if self.credit == 2 && self.stage < 2 {
                    self.stage += 1;
                    self.credit = 0;
                }
            } else if cold {
                self.stage = 3;
            }
        }
        if self.due == 0 || event.at >= self.due {
            if self.due > 0 {
                self.interval = (self.interval + 1).min(INTERVALS.len() - 1);
            }
            self.due = event.at + INTERVALS[self.interval] * DAY;
        }
        if self.stage == 2 && self.credit == 2 {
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
    pub skills: HashMap<String, Progress>,
    pub seen: HashSet<String>,
}

impl Learning {
    pub fn record(&mut self, item: &Exercise, event: Observation) {
        let fresh = self.seen.insert(item.drill.id.clone());
        self.skills
            .entry(item.skill.name.clone())
            .or_default()
            .observe(item.drill.level, fresh, event);
    }

    pub fn unlocked(&self, e: &Exercise) -> bool {
        e.drill
            .prerequisites
            .iter()
            .all(|k| self.skills.get(k).is_some_and(|s| s.independent >= 2))
    }

    pub fn select(
        &self,
        items: &[Exercise],
        stats: &[Stats],
        current: i64,
        time: i64,
        focus: Option<&str>,
        seed: u64,
    ) -> Option<(usize, &'static str)> {
        let rotation = [0, 1, 2, 3, 0, 1, 2, 3, 0, 1];
        let start = current as usize % rotation.len();
        let empty = Progress::default();
        items
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                if let Some(area) = focus {
                    if e.skill.area != area && e.skill.name != area {
                        return None;
                    }
                } else if !self.unlocked(e) {
                    return None;
                }
                let p = self.skills.get(&e.skill.name).unwrap_or(&empty);
                let fresh = stats[i].shown == 0;
                let cold_wait = p.stage == 2 && p.credit == 2 && time - p.last < DAY;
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
                let reason = if cold_wait {
                    "Review while waiting for delayed recall. Return after a day away from this skill."
                } else if !fresh {
                    "Review: no new mastery credit"
                } else if remediation {
                    "Follow-up after a difficult drill"
                } else if due {
                    "Scheduled review"
                } else if level == 2 {
                    "Combine skills"
                } else if p.last == 0 {
                    "New skill"
                } else {
                    "Fresh variation"
                };
                let rank = (
                    stats[i].last_id == current && current > 0,
                    cold_wait || (p.weak && current - p.last_id < 2),
                    level != target,
                    if cold_wait {fresh} else {!fresh},
                    !remediation,
                    turn,
                    p.last_id,
                    stats[i].last_id,
                    e.drill.origin.is_none(),
                    e.drill.id.contains(':'),
                    (i as u64 ^ seed).wrapping_mul(0x9E3779B97F4A7C15),
                );
                Some((rank, (i, reason)))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, choice)| choice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn every_skill_can_recover_and_reach_cold_transfer() {
        let items = crate::catalog::load().unwrap();
        let mut state = Learning::default();
        for skill in items.iter().map(|e| &e.skill.name).collect::<HashSet<_>>() {
            let mut time = 100;
            let mut used = HashSet::new();
            for (level, pass, independent) in [
                (0, false, true),
                (0, true, false),
                (0, true, true),
                (0, true, true),
                (1, true, true),
                (1, true, true),
                (2, true, true),
                (2, true, true),
                (2, true, true),
            ] {
                let e = items
                    .iter()
                    .find(|e| {
                        &e.skill.name == skill && e.drill.level == level && used.insert(&e.drill.id)
                    })
                    .unwrap();
                state.record(
                    e,
                    Observation {
                        id: time,
                        at: time,
                        passed: Some(pass),
                        independent,
                        solve_ms: None,
                    },
                );
                assert!(state.skills[skill].stage < 3);
                time += 1;
            }
            let e = items
                .iter()
                .find(|e| {
                    &e.skill.name == skill && e.drill.level == 2 && !used.contains(&e.drill.id)
                })
                .unwrap();
            time += DAY;
            state.record(
                e,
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
