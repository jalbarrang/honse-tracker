use crate::domain::{FragmentToken, GoddessColor, TrainingType};
use crate::mapper::MasterData;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

pub const SPIRIT_FRAGMENT_MAX: u8 = 8;
pub const SPIRIT_LEVEL2_INDEX_MAX: u8 = 12;
pub const SPIRIT_LEVEL3_INDEX_MAX: u8 = 14;
pub const VENUS_SPIRIT_INDEX: u8 = 14;
pub const SLOT_TOTAL: usize = 15;

pub const VENUS_CHARA_RED: u32 = 9040;
pub const VENUS_CHARA_BLUE: u32 = 9041;
pub const VENUS_CHARA_YELLOW: u32 = 9042;

pub fn goddess_color(chara_id: u32) -> Option<GoddessColor> {
    match chara_id {
        VENUS_CHARA_RED => Some(GoddessColor::Red),
        VENUS_CHARA_BLUE => Some(GoddessColor::Blue),
        VENUS_CHARA_YELLOW => Some(GoddessColor::Yellow),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpiritSlot {
    pub spirit_num: u8,
    pub spirit_id: u32,
    pub effect_group_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SlotKind {
    pub color: GoddessColor,
    pub training: Option<TrainingType>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct TreeSnapshot {
    slots: [Option<SpiritSlot>; SLOT_TOTAL],
}

impl TreeSnapshot {
    pub fn from_packet(slots: &[SpiritSlot]) -> TreeSnapshot {
        let mut tree = TreeSnapshot::default();
        for slot in slots {
            if (slot.spirit_num as usize) < SLOT_TOTAL {
                tree.slots[slot.spirit_num as usize] = Some(*slot);
            }
        }
        tree
    }

    pub fn slot(&self, spirit_num: u8) -> Option<SpiritSlot> {
        self.slots.get(spirit_num as usize).copied().flatten()
    }

    #[must_use]
    pub fn resolved(&self, masters: &MasterData) -> [Option<SlotKind>; SLOT_TOTAL] {
        std::array::from_fn(|index| {
            let slot = self.slots.get(index).copied().flatten()?;
            if index == VENUS_SPIRIT_INDEX as usize {
                return goddess_color(slot.spirit_id).map(|color| SlotKind { color, training: None });
            }
            masters.resolve_display(&slot)
        })
    }

    pub fn fragment_slots(&self) -> Vec<SpiritSlot> {
        self.slots[..SPIRIT_FRAGMENT_MAX as usize]
            .iter()
            .copied()
            .flatten()
            .collect()
    }

    pub fn is_ready_to_absorb(&self) -> bool {
        self.slots[VENUS_SPIRIT_INDEX as usize].is_some()
    }

    pub fn burst_color(&self) -> Option<GoddessColor> {
        self.slots[VENUS_SPIRIT_INDEX as usize].and_then(|slot| goddess_color(slot.spirit_id))
    }

    pub fn next_slot_index(&self) -> usize {
        self.fragment_slots().len()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TreeNode {
    pub color: GoddessColor,
    pub training: TrainingType,
    pub stat_bonus: u8,
    pub backing: Vec<FragmentToken>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PredictedTree {
    pub layer2: [Option<TreeNode>; 4],
    pub layer3: [Option<TreeNode>; 2],
    pub top: Option<TreeNode>,
    pub goddess: Option<TreeNode>,
}

impl PredictedTree {
    pub fn is_complete(&self) -> bool {
        self.goddess.is_some()
    }

    #[must_use]
    pub fn slot(&self, index: usize) -> Option<SlotKind> {
        let node = match index {
            8..=11 => self.layer2[index - 8].as_ref(),
            12..=13 => self.layer3[index - 12].as_ref(),
            index if index == VENUS_SPIRIT_INDEX as usize => self.goddess.as_ref(),
            _ => None,
        }?;
        Some(SlotKind {
            color: node.color,
            training: Some(node.training),
        })
    }

    pub fn burst_color(&self) -> Option<GoddessColor> {
        self.goddess.as_ref().map(|node| node.color)
    }
}

pub fn predict(bottom: &[FragmentToken], rng: &mut impl Rng) -> PredictedTree {
    let mut coin = || rng.random_bool(0.8);
    predict_with(bottom, &mut coin)
}

pub fn predict_with(bottom: &[FragmentToken], coin: &mut dyn FnMut() -> bool) -> PredictedTree {
    let fragments: Vec<FragmentToken> = bottom.iter().take(SPIRIT_FRAGMENT_MAX as usize).cloned().collect();
    let mut tree = PredictedTree::default();

    for (index, pair) in fragments.chunks(2).enumerate() {
        if pair.len() < 2 {
            break;
        }
        tree.layer2[index] = Some(merge_pair(&pair[0], &pair[1], coin));
    }
    if let (Some(left), Some(right)) = (&tree.layer2[0], &tree.layer2[1]) {
        tree.layer3[0] = Some(merge_nodes(left, right, coin));
    }
    if let (Some(left), Some(right)) = (&tree.layer2[2], &tree.layer2[3]) {
        tree.layer3[1] = Some(merge_nodes(left, right, coin));
    }
    if let (Some(left), Some(right)) = (&tree.layer3[0], &tree.layer3[1]) {
        tree.top = Some(merge_nodes(left, right, coin));
        tree.goddess = Some(pk_top(left, right, coin));
    }
    tree
}

fn merge_pair(left: &FragmentToken, right: &FragmentToken, coin: &mut dyn FnMut() -> bool) -> TreeNode {
    TreeNode {
        color: left.color,
        training: if coin() { left.training } else { right.training },
        stat_bonus: if left.color == right.color { 2 } else { 3 },
        backing: vec![left.clone(), right.clone()],
    }
}

fn merge_nodes(left: &TreeNode, right: &TreeNode, coin: &mut dyn FnMut() -> bool) -> TreeNode {
    let mut backing = left.backing.clone();
    backing.extend_from_slice(&right.backing);
    TreeNode {
        color: left.color,
        training: if coin() { left.training } else { right.training },
        stat_bonus: if left.color == right.color { 2 } else { 3 },
        backing,
    }
}

fn pk_top(left: &TreeNode, right: &TreeNode, coin: &mut dyn FnMut() -> bool) -> TreeNode {
    let left_count = left.backing.iter().filter(|f| f.color == left.color).count();
    let right_count = right.backing.iter().filter(|f| f.color == right.color).count();
    let color = match left_count.cmp(&right_count) {
        Ordering::Greater => left.color,
        Ordering::Less => right.color,
        Ordering::Equal => {
            if coin() {
                left.color
            } else {
                right.color
            }
        }
    };
    let mut backing = left.backing.clone();
    backing.extend_from_slice(&right.backing);
    TreeNode {
        color,
        training: if coin() { left.training } else { right.training },
        stat_bonus: if left.color == right.color { 2 } else { 3 },
        backing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{FragmentSource, GoddessColor, TrainingType};

    fn token(color: GoddessColor, training: TrainingType) -> FragmentToken {
        FragmentToken {
            color,
            training,
            source: FragmentSource::Training,
            turn: 1,
        }
    }

    fn full_row(colors: [GoddessColor; 8]) -> Vec<FragmentToken> {
        colors.map(|c| token(c, TrainingType::Speed)).to_vec()
    }

    #[test]
    fn layer2_color_follows_the_left_fragment() {
        let row = vec![
            token(GoddessColor::Red, TrainingType::Speed),
            token(GoddessColor::Blue, TrainingType::Stamina),
        ];
        let tree = predict_with(&row, &mut || true);
        assert_eq!(tree.layer2[0].as_ref().unwrap().color, GoddessColor::Red);
        assert_eq!(tree.layer2[0].as_ref().unwrap().stat_bonus, 3);
    }

    #[test]
    fn matching_colors_grant_bonus_2() {
        let row = vec![
            token(GoddessColor::Red, TrainingType::Speed),
            token(GoddessColor::Red, TrainingType::Stamina),
        ];
        let tree = predict_with(&row, &mut || true);
        assert_eq!(tree.layer2[0].as_ref().unwrap().color, GoddessColor::Red);
        assert_eq!(tree.layer2[0].as_ref().unwrap().stat_bonus, 2);
    }

    #[test]
    fn training_inheritance_follows_the_coin() {
        let row = vec![
            token(GoddessColor::Red, TrainingType::Speed),
            token(GoddessColor::Blue, TrainingType::Stamina),
        ];

        let left_wins = predict_with(&row, &mut || true);
        assert_eq!(left_wins.layer2[0].as_ref().unwrap().training, TrainingType::Speed);

        let right_wins = predict_with(&row, &mut || false);
        assert_eq!(right_wins.layer2[0].as_ref().unwrap().training, TrainingType::Stamina);
    }

    #[test]
    fn partial_rows_merge_only_complete_pairs() {
        let row = full_row([GoddessColor::Blue; 8])[..5].to_vec();
        let tree = predict_with(&row, &mut || true);
        assert!(tree.layer2[0].is_some());
        assert!(tree.layer2[1].is_some());
        assert!(tree.layer2[2].is_none());
        assert!(tree.layer3[0].is_some());
        assert!(tree.layer3[1].is_none());
        assert!(tree.top.is_none());
        assert!(!tree.is_complete());
    }

    #[test]
    fn absorb_pk_favors_more_same_color_backing() {
        let mut row = full_row([
            GoddessColor::Red,
            GoddessColor::Red,
            GoddessColor::Red,
            GoddessColor::Blue,
            GoddessColor::Yellow,
            GoddessColor::Yellow,
            GoddessColor::Yellow,
            GoddessColor::Yellow,
        ]);
        row[1].training = TrainingType::Stamina;
        let tree = predict_with(&row, &mut || true);
        assert_eq!(tree.burst_color(), Some(GoddessColor::Yellow));
        assert!(tree.is_complete());
    }

    #[test]
    fn absorb_pk_tie_breaks_with_the_coin() {
        let row = full_row([
            GoddessColor::Red,
            GoddessColor::Red,
            GoddessColor::Red,
            GoddessColor::Red,
            GoddessColor::Yellow,
            GoddessColor::Yellow,
            GoddessColor::Yellow,
            GoddessColor::Yellow,
        ]);

        let left_wins = predict_with(&row, &mut || true);
        assert_eq!(left_wins.burst_color(), Some(GoddessColor::Red));

        let right_wins = predict_with(&row, &mut || false);
        assert_eq!(right_wins.burst_color(), Some(GoddessColor::Yellow));
    }

    #[test]
    fn observed_packet_slots_index_by_number() {
        let slots = vec![
            SpiritSlot {
                spirit_num: 2,
                spirit_id: 501,
                effect_group_id: 10,
            },
            SpiritSlot {
                spirit_num: 8,
                spirit_id: 502,
                effect_group_id: 11,
            },
            SpiritSlot {
                spirit_num: VENUS_SPIRIT_INDEX,
                spirit_id: VENUS_CHARA_YELLOW,
                effect_group_id: 12,
            },
        ];
        let tree = TreeSnapshot::from_packet(&slots);
        assert_eq!(tree.fragment_slots().len(), 1);
        assert_eq!(tree.next_slot_index(), 1);
        assert_eq!(tree.slot(8).unwrap().spirit_id, 502);
        assert!(tree.is_ready_to_absorb());
        assert_eq!(tree.burst_color(), Some(GoddessColor::Yellow));
    }

    #[test]
    fn a_full_pyramid_reads_as_a_captured_run_laid_it_out() {
        let slots: Vec<SpiritSlot> = (0..VENUS_SPIRIT_INDEX)
            .map(|num| SpiritSlot {
                spirit_num: num,
                spirit_id: 501,
                effect_group_id: 10,
            })
            .collect();
        let tree = TreeSnapshot::from_packet(&slots);
        assert_eq!(tree.fragment_slots().len(), 8, "the bottom row alone is fragments");
        assert_eq!(tree.next_slot_index(), 8);
        assert!(tree.slot(8).is_some(), "layer 2 starts at 8");
        assert!(tree.slot(13).is_some(), "the last merge node is 13");
        assert!(!tree.is_ready_to_absorb(), "no goddess has appeared yet");
        assert_eq!(tree.burst_color(), None);

        let mut with_goddess = slots;
        with_goddess.push(SpiritSlot {
            spirit_num: VENUS_SPIRIT_INDEX,
            spirit_id: VENUS_CHARA_BLUE,
            effect_group_id: 0,
        });
        let ready = TreeSnapshot::from_packet(&with_goddess);
        assert!(ready.is_ready_to_absorb());
        assert_eq!(ready.burst_color(), Some(GoddessColor::Blue));
    }

    #[test]
    fn the_eighth_bottom_fragment_is_a_fragment() {
        let slots: Vec<SpiritSlot> = (0..8)
            .map(|num| SpiritSlot {
                spirit_num: num,
                spirit_id: 501,
                effect_group_id: 10,
            })
            .collect();
        let tree = TreeSnapshot::from_packet(&slots);
        assert_eq!(tree.fragment_slots().len(), 8);
        assert_eq!(tree.next_slot_index(), 8);
        assert!(tree.slot(7).is_some());
    }

    #[test]
    fn observed_slots_resolve_to_colour_and_training() {
        let masters = MasterData {
            spirit_color: std::collections::HashMap::from([(501, VENUS_CHARA_RED)]),
            effect_attribute: std::collections::HashMap::from([(10, TrainingType::Speed)]),
        };
        let packet = [
            SpiritSlot {
                spirit_num: 0,
                spirit_id: 501,
                effect_group_id: 10,
            },
            SpiritSlot {
                spirit_num: VENUS_SPIRIT_INDEX,
                spirit_id: VENUS_CHARA_YELLOW,
                effect_group_id: 0,
            },
        ];
        let resolved = TreeSnapshot::from_packet(&packet).resolved(&masters);
        assert_eq!(
            resolved[0],
            Some(SlotKind {
                color: GoddessColor::Red,
                training: Some(TrainingType::Speed),
            })
        );
        assert_eq!(
            resolved[VENUS_SPIRIT_INDEX as usize],
            Some(SlotKind {
                color: GoddessColor::Yellow,
                training: None,
            }),
            "the goddess slot carries a goddess, not a fragment"
        );
        assert_eq!(resolved[7], None);
    }

    #[test]
    fn a_fragment_keeps_its_colour_without_a_training_tag() {
        let masters = MasterData {
            spirit_color: std::collections::HashMap::from([(501, VENUS_CHARA_RED)]),
            effect_attribute: std::collections::HashMap::new(),
        };
        let packet = [SpiritSlot {
            spirit_num: 2,
            spirit_id: 501,
            effect_group_id: 10,
        }];
        let resolved = TreeSnapshot::from_packet(&packet).resolved(&masters);
        assert_eq!(
            resolved[2],
            Some(SlotKind {
                color: GoddessColor::Red,
                training: None,
            }),
            "the colour is the game's own fact; the tag is not"
        );
    }

    #[test]
    fn a_slot_no_master_row_explains_stays_empty() {
        let packet = [SpiritSlot {
            spirit_num: 3,
            spirit_id: 999_999,
            effect_group_id: 10,
        }];
        let resolved = TreeSnapshot::from_packet(&packet).resolved(&MasterData::default());
        assert_eq!(resolved[3], None);
    }

    #[test]
    fn predictions_land_on_the_rows_they_belong_to() {
        let node = |color: GoddessColor| TreeNode {
            color,
            training: TrainingType::Power,
            stat_bonus: 2,
            backing: Vec::new(),
        };
        let predicted = PredictedTree {
            layer2: [Some(node(GoddessColor::Blue)), None, None, None],
            layer3: [None, Some(node(GoddessColor::Red))],
            top: Some(node(GoddessColor::Yellow)),
            goddess: Some(node(GoddessColor::Blue)),
        };
        assert_eq!(predicted.slot(8).map(|slot| slot.color), Some(GoddessColor::Blue));
        assert_eq!(predicted.slot(9), None);
        assert_eq!(predicted.slot(13).map(|slot| slot.color), Some(GoddessColor::Red));
        assert_eq!(
            predicted.slot(VENUS_SPIRIT_INDEX as usize).map(|slot| slot.color),
            Some(GoddessColor::Blue),
            "the goddess slot predicts the burst colour, not the top node's"
        );
        for index in 0..8 {
            assert_eq!(predicted.slot(index), None, "slot {index} is observed, never predicted");
        }
    }

    #[test]
    fn goddess_chara_ids_map_to_colors() {
        assert_eq!(goddess_color(VENUS_CHARA_RED), Some(GoddessColor::Red));
        assert_eq!(goddess_color(VENUS_CHARA_BLUE), Some(GoddessColor::Blue));
        assert_eq!(goddess_color(VENUS_CHARA_YELLOW), Some(GoddessColor::Yellow));
        assert_eq!(goddess_color(0), None);
    }
}
