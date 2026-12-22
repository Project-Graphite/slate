use super::pdh::Query;
use super::sensors::cards::Cards;
use serde_json::{Value, json};
use std::collections::HashMap;

const SHOWN: usize = 12;

#[derive(Default)]
pub struct Graphics {
    cards: Cards,
    query: Option<Query>,
}

impl Graphics {
    pub fn read(&mut self) -> Option<Value> {
        let cards = self.cards.read();
        let mut state = cards.first().map_or_else(
            || json!({}),
            |card| {
                json!({
                    "name": card.name,
                    "clock": card.mhz,
                    "clockMax": card.mhz_max,
                    "memoryClock": card.memory_mhz,
                    "memoryClockMax": card.memory_mhz_max,
                    "fans": card.fans,
                    "rpm": card.rpm,
                    "watts": card.watts,
                    "limit": card.limit,
                    "encoder": card.encoder,
                    "decoder": card.decoder,
                    "encoding": card.encoding,
                    "fps": card.fps,
                    "vram": card.total.zip(card.used).map(|(total, used)| json!({"total": total, "used": used})),
                })
            },
        );
        state["cards"] = json!(cards);
        if self.query.is_none() {
            self.query = Query::open(&[
                r"\GPU Process Memory(*)\Local Usage",
                r"\GPU Engine(*)\Utilization Percentage",
            ]);
        }
        let query = self.query.as_mut()?;
        if !query.collect() {
            return None;
        }
        let names = super::processes::names();
        let mut programs = Vec::<(&String, u64, f64)>::new();
        for (id, memory, load) in users(&query.values(0), &query.values(1)) {
            let Some(name) = names.get(&id) else {
                continue;
            };
            match programs.iter_mut().find(|program| program.0 == name) {
                Some(program) => {
                    program.1 += memory;
                    program.2 += load;
                }
                None => programs.push((name, memory, load)),
            }
        }
        programs.sort_by_key(|program| std::cmp::Reverse(program.1));
        state["processes"] = programs
            .into_iter()
            .take(SHOWN)
            .map(|(name, memory, load)| {
                json!({"name": name, "mb": memory / 1_048_576, "load": load.min(100.).round() as u32})
            })
            .collect();
        Some(state)
    }
}

fn users(memory: &[(String, f64)], engines: &[(String, f64)]) -> Vec<(u32, u64, f64)> {
    let process = |name: &str| {
        name.strip_prefix("pid_")?
            .split('_')
            .next()?
            .parse::<u32>()
            .ok()
    };
    let mut users = HashMap::<u32, (u64, HashMap<&str, f64>)>::new();
    for (name, bytes) in memory {
        if let Some(id) = process(name) {
            users.entry(id).or_default().0 += *bytes as u64;
        }
    }
    for (name, load) in engines {
        if let (Some(id), Some((_, engine))) = (process(name), name.split_once("engtype_")) {
            *users.entry(id).or_default().1.entry(engine).or_default() += load;
        }
    }
    let mut users = users
        .into_iter()
        .map(|(id, (memory, engines))| (id, memory, engines.into_values().fold(0., f64::max)))
        .filter(|(_, memory, load)| *memory >= 1_048_576 || *load >= 0.5)
        .collect::<Vec<_>>();
    users.sort_by_key(|user| user.0);
    users
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_and_memory_are_summed_per_process() {
        let memory = [
            ("pid_7_luid_0_phys_0".to_owned(), 2_097_152.),
            ("pid_9_luid_0_phys_0".to_owned(), 0.),
        ];
        let engines = [
            ("pid_7_luid_0_eng_0_engtype_3D".to_owned(), 10.),
            ("pid_7_luid_0_eng_1_engtype_3D".to_owned(), 5.),
            ("pid_7_luid_0_eng_2_engtype_Copy".to_owned(), 8.),
        ];
        assert_eq!(users(&memory, &engines), [(7, 2_097_152, 15.)]);
    }

    #[test]
    #[ignore]
    fn show_the_live_graphics_of_this_pc() {
        println!("{:?}", Graphics::default().read());
    }
}
