use std::sync::atomic::{AtomicBool, Ordering};

use honse_memory::{PlannerBasics, SkillTip};

use crate::compat::Sdk;

const VERSION: u8 = 1;

const FAST_LEARNER_SKILL_ID: i32 = 201432;

const MAX_OBTAINED: usize = 63;
const MAX_CANDIDATES: usize = 127;

static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub skill_id: i32,
    pub hint_level: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlannerExport {
    pub card_id: i32,
    pub speed: i32,
    pub stamina: i32,
    pub power: i32,
    pub guts: i32,
    pub wiz: i32,
    pub aptitudes: [i32; 10],
    pub strategy: i32,
    pub mood: i32,
    pub budget: i32,
    pub fast_learner: bool,
    pub obtained_skills: Vec<i32>,
    pub candidate_skills: Vec<Candidate>,
}

impl PlannerExport {
    #[must_use]
    pub fn encode(&self) -> String {
        let mut bits = BitWriter::default();

        bits.write(u32::from(VERSION), 8);
        bits.write(clamp(self.card_id, 0, 0x000F_FFFF), 20);

        for stat in [self.speed, self.stamina, self.power, self.guts, self.wiz] {
            bits.write(clamp(stat, 0, 2047), 11);
        }
        for apt in self.aptitudes {
            bits.write(clamp(apt, 0, 9), 4);
        }

        bits.write(
            if (1..=5).contains(&self.strategy) {
                self.strategy as u32
            } else {
                1
            },
            3,
        );
        let mood = self.mood + 2;
        bits.write(if (0..=4).contains(&mood) { mood as u32 } else { 4 }, 3);

        bits.write(clamp(self.budget, 0, 65535), 16);
        bits.write(u32::from(self.fast_learner), 1);

        let obtained = &self.obtained_skills[..self.obtained_skills.len().min(MAX_OBTAINED)];
        bits.write(obtained.len() as u32, 6);
        for &skill_id in obtained {
            bits.write(clamp(skill_id, 0, 0x000F_FFFF), 20);
        }

        let candidates = &self.candidate_skills[..self.candidate_skills.len().min(MAX_CANDIDATES)];
        bits.write(candidates.len() as u32, 7);
        for candidate in candidates {
            bits.write(clamp(candidate.skill_id, 0, 0x000F_FFFF), 20);
            bits.write(u32::from(candidate.hint_level.min(5)), 3);
        }

        bits.finish()
    }

    #[must_use]
    pub fn url(&self, base: &str) -> String {
        format!("{}?planner={}", base.trim_end_matches('?'), self.encode())
    }
}

#[must_use]
pub fn from_career(basics: &PlannerBasics, obtained_skills: Vec<i32>, tips: &[SkillTip]) -> PlannerExport {
    let apt = &basics.aptitudes;
    let aptitudes = [
        apt.dist_short,
        apt.dist_mile,
        apt.dist_middle,
        apt.dist_long,
        apt.ground_turf,
        apt.ground_dirt,
        apt.style_nige,
        apt.style_senko,
        apt.style_sashi,
        apt.style_oikomi,
    ];

    PlannerExport {
        card_id: basics.card_id,
        speed: basics.speed,
        stamina: basics.stamina,
        power: basics.power,
        guts: basics.guts,
        wiz: basics.wiz,
        aptitudes,
        strategy: strategy_from_aptitudes(apt),
        mood: mood_from_motivation(basics.motivation),
        budget: basics.skill_point,
        fast_learner: obtained_skills.contains(&FAST_LEARNER_SKILL_ID),
        candidate_skills: crate::gametora_data::hinted_skills(tips)
            .into_iter()
            .map(|(skill_id, hint_level)| Candidate { skill_id, hint_level })
            .collect(),
        obtained_skills,
    }
}

fn mood_from_motivation(motivation: i32) -> i32 {
    if (1..=5).contains(&motivation) {
        motivation - 3
    } else {
        0
    }
}

fn strategy_from_aptitudes(apt: &honse_memory::Aptitudes) -> i32 {
    let styles = [
        (1, apt.style_nige),
        (2, apt.style_senko),
        (3, apt.style_sashi),
        (4, apt.style_oikomi),
    ];
    styles
        .iter()
        .max_by_key(|(id, grade)| (*grade, -id))
        .map_or(1, |(id, _)| *id)
}

pub fn request() {
    if RUNNING.swap(true, Ordering::AcqRel) {
        hlog_info!(target: "training-tracker", "Skill planner export already running");
        return;
    }
    if !Sdk::get().schedule_on_main_thread(export_cb) {
        RUNNING.store(false, Ordering::Release);
        hlog_warn!(target: "training-tracker", "Skill planner: could not reach the main thread");
    }
}

extern "C" fn export_cb() {
    let chara = honse_memory::get_skills_chara_ptr();
    let basics = honse_memory::read_planner_basics();
    let skills = chara.map(honse_memory::read_acquired_skill_ids).unwrap_or_default();
    let tips = honse_memory::read_skill_tips();

    std::thread::spawn(move || {
        finish(basics.as_ref(), skills, tips.as_deref());
        RUNNING.store(false, Ordering::Release);
    });
}

fn finish(basics: Option<&PlannerBasics>, skills: Vec<i32>, tips: Option<&[SkillTip]>) {
    let sdk = Sdk::get();
    let Some(basics) = basics else {
        hlog_warn!(target: "training-tracker", "Skill planner: no career to export");
        sdk.show_notification("Skill planner: no career loaded");
        return;
    };

    let export = from_career(basics, skills, tips.unwrap_or_default());
    let hints_lost = match tips {
        None => {
            hlog_warn!(target: "training-tracker", "Skill planner: hint list unreadable");
            true
        }
        Some(tips) if !tips.is_empty() && export.candidate_skills.is_empty() => {
            hlog_warn!(
                target: "training-tracker",
                "Skill planner: {} hint(s) read but none matched the skill catalogue (gametora data available: {})",
                tips.len(),
                crate::gametora_data::is_available()
            );
            true
        }
        Some(_) => false,
    };
    let url = export.url(&crate::config::read(|file| file.settings.skill_planner_url.clone()));

    let copied = honse_services::shell::copy_text(&url);
    let opened = honse_services::shell::open_url(&url);
    hlog_info!(
        target: "training-tracker",
        "Skill planner: {} obtained, {} hinted, {} SP (copied={copied}, opened={opened})",
        export.obtained_skills.len(),
        export.candidate_skills.len(),
        export.budget
    );

    sdk.show_notification(match (opened, copied, hints_lost) {
        (true, _, false) => "Skill planner opened in your browser",
        (true, _, true) => "Skill planner opened — hint discounts are missing",
        (false, true, _) => "Skill planner link copied — paste it in your browser",
        (false, false, _) => "Skill planner: could not open or copy the link",
    });
}

fn clamp(value: i32, low: i32, high: i32) -> u32 {
    value.clamp(low, high) as u32
}

#[derive(Default)]
struct BitWriter {
    bits: Vec<u8>,
}

impl BitWriter {
    fn write(&mut self, value: u32, bit_length: u32) {
        for i in (0..bit_length).rev() {
            self.bits.push(((value >> i) & 1) as u8);
        }
    }

    fn finish(mut self) -> String {
        const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        while !self.bits.len().is_multiple_of(6) {
            self.bits.push(0);
        }
        self.bits
            .chunks(6)
            .map(|chunk| {
                let index = chunk.iter().fold(0usize, |acc, &bit| (acc << 1) | bit as usize);
                ALPHABET[index] as char
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use honse_memory::Aptitudes;

    fn session() -> PlannerExport {
        PlannerExport {
            card_id: 100_601,
            speed: 1200,
            stamina: 800,
            power: 600,
            guts: 400,
            wiz: 900,
            aptitudes: [3, 7, 8, 5, 8, 4, 7, 6, 5, 3],
            strategy: 3,
            mood: 2,
            budget: 1500,
            fast_learner: true,
            obtained_skills: vec![201_432, 200_061],
            candidate_skills: vec![
                Candidate {
                    skill_id: 200_062,
                    hint_level: 3,
                },
                Candidate {
                    skill_id: 200_064,
                    hint_level: 5,
                },
                Candidate {
                    skill_id: 201_431,
                    hint_level: 0,
                },
            ],
        }
    }

    #[test]
    fn matches_the_typescript_encoder() {
        let minimal = PlannerExport {
            card_id: 1,
            strategy: 1,
            ..PlannerExport::default()
        };
        assert_eq!(minimal.encode(), "AQAAEAAAAAAAAAAAAAAABQAAAAA");
        assert_eq!(session().encode(), "ARiPmWDIEsGQcIbwsI7KbgLuQjEtgw19BmGvzMNgKYlrg");
    }

    #[test]
    fn the_url_carries_the_code_on_the_param_the_planner_reads() {
        let url = session().url("https://torena-sim.pages.dev/skill-planner");
        assert_eq!(
            url,
            format!(
                "https://torena-sim.pages.dev/skill-planner?planner={}",
                session().encode()
            )
        );
    }

    #[test]
    fn oversized_values_are_clamped_not_wrapped() {
        let wild = PlannerExport {
            card_id: 1,
            speed: 9999,
            aptitudes: [99; 10],
            budget: 999_999,
            strategy: 42,
            mood: 17,
            ..PlannerExport::default()
        };
        assert_eq!(wild.encode().len(), 27);
    }

    #[test]
    fn only_the_first_63_obtained_and_127_candidates_are_encoded() {
        let mut export = PlannerExport {
            card_id: 1,
            strategy: 1,
            obtained_skills: vec![200_011; 70],
            ..PlannerExport::default()
        };
        export.candidate_skills = vec![
            Candidate {
                skill_id: 200_011,
                hint_level: 1,
            };
            200
        ];
        assert_eq!(export.encode().len(), 724);
    }

    #[test]
    fn motivation_maps_onto_the_planner_mood_range() {
        assert_eq!(mood_from_motivation(1), -2);
        assert_eq!(mood_from_motivation(3), 0);
        assert_eq!(mood_from_motivation(5), 2);
        assert_eq!(mood_from_motivation(0), 0);
        assert_eq!(mood_from_motivation(9), 0);
    }

    #[test]
    fn strategy_follows_the_best_style_aptitude() {
        let apt = Aptitudes {
            style_sashi: 7,
            style_nige: 5,
            ..Aptitudes::default()
        };
        assert_eq!(strategy_from_aptitudes(&apt), 3);

        let flat = Aptitudes::default();
        assert_eq!(strategy_from_aptitudes(&flat), 1);
    }
}
