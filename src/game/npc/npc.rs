use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game::map::{GridMap, Position, PatrolRoute};
use crate::game::player::Player;
use crate::game::npc::state_machine::{StateMachine, NpcState};
use crate::game::npc::behavior_tree::{
    BehaviorContext, BehaviorNode, BehaviorType, create_full_behavior_tree,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcIntent {
    pub behavior: BehaviorType,
    pub description: String,
    pub target_position: Option<Position>,
    pub current_path: Vec<Position>,
    pub is_flanker: bool,
    pub flank_partner: Option<Uuid>,
}

pub struct Npc {
    pub id: Uuid,
    pub name: String,
    pub position: Position,
    pub view_distance: i32,
    pub hearing_range: f32,
    pub state_machine: StateMachine,
    pub patrol_route: PatrolRoute,
    behavior_tree: Box<dyn BehaviorNode + Send + Sync>,
    pub current_intent: Option<NpcIntent>,
    pub speed: f32,
    pub move_cooldown: f32,
    pub last_move_time: std::time::Instant,
}

impl Npc {
    pub fn new(
        id: Uuid,
        name: String,
        position: Position,
        patrol_route: PatrolRoute,
        _map: &GridMap,
    ) -> Self {
        let waypoints = patrol_route.waypoints.clone();
        let behavior_tree = create_full_behavior_tree(waypoints);

        Self {
            id,
            name,
            position,
            view_distance: 8,
            hearing_range: 5.0,
            state_machine: StateMachine::new(),
            patrol_route,
            behavior_tree,
            current_intent: None,
            speed: 1.0,
            move_cooldown: 0.5,
            last_move_time: std::time::Instant::now(),
        }
    }

    pub fn can_see_player(&self, player: &Player, map: &GridMap) -> bool {
        if !player.is_alive {
            return false;
        }

        if !player.can_be_detected_by(&self.position, self.view_distance) {
            return false;
        }

        map.line_of_sight(&self.position, &player.position, self.view_distance)
    }

    pub fn can_hear_player(&self, player: &Player) -> bool {
        if !player.is_alive {
            return false;
        }

        let noise_radius = player.noise_radius();
        let distance = self.position.distance_to(&player.position);
        distance <= noise_radius + self.hearing_range
    }

    pub fn detection_amount(&self, player: &Player, map: &GridMap) -> f32 {
        if self.can_see_player(player, map) {
            let distance = self.position.distance_to(&player.position);
            let max_distance = self.view_distance as f32 * player.detection_radius_factor();
            let visibility = 1.0 - (distance / max_distance).min(1.0);
            30.0 * visibility + 20.0
        } else if self.can_hear_player(player) {
            15.0
        } else {
            0.0
        }
    }

    pub fn update(
        &mut self,
        delta_time: f32,
        map: &GridMap,
        players: &[Player],
        all_npcs: &[(Uuid, Position)],
    ) {
        for player in players {
            let detection = self.detection_amount(player, map);
            if detection > 0.0 {
                self.state_machine.update_suspicion(detection * delta_time, player.position);
            }
        }

        self.state_machine.decay_suspicion(delta_time);

        let has_visible_player = players
            .iter()
            .any(|p| p.is_alive && self.can_see_player(p, map));

        if !has_visible_player {
            if let Some(last_pos) = self.state_machine.last_known_player_position() {
                let fake_player = Player::new(Uuid::new_v4(), last_pos);
                self.state_machine.evaluate_state(&self.position, &[fake_player]);
            }
        } else {
            self.state_machine.evaluate_state(&self.position, players);
        }

        let can_move = self.last_move_time.elapsed().as_secs_f32() >= self.move_cooldown / self.speed;

        if can_move {
            let mut context = self.create_behavior_context(map, players, all_npcs);

            let _status = self.behavior_tree.tick(&mut context);

            self.position = context.npc_position;
            self.last_move_time = std::time::Instant::now();

            self.current_intent = Some(NpcIntent {
                behavior: self.behavior_tree.get_type(),
                description: self.behavior_tree.get_type().description().to_string(),
                target_position: self.state_machine.last_known_player_position(),
                current_path: context.current_path,
                is_flanker: context.is_flanker,
                flank_partner: context.flank_partner,
            });
        }
    }

    fn create_behavior_context(
        &self,
        map: &GridMap,
        players: &[Player],
        all_npcs: &[(Uuid, Position)],
    ) -> BehaviorContext {
        let mut context = BehaviorContext::new(self.id, self.position, map.clone());

        context.players = players.to_vec();

        let nearby_npcs: Vec<(Uuid, Position)> = all_npcs
            .iter()
            .filter(|(id, pos)| *id != self.id && self.position.distance_to(pos) < 15.0)
            .cloned()
            .collect();
        context.nearby_npcs = nearby_npcs;

        if self.state_machine.is_in_combat() {
            if let Some(last_pos) = self.state_machine.last_known_player_position() {
                if let Some(player) = players
                    .iter()
                    .find(|p| p.is_alive && p.position == last_pos)
                {
                    context.target_player = Some(player.id);
                } else {
                    let closest_player = players
                        .iter()
                        .filter(|p| p.is_alive)
                        .min_by(|a, b| {
                            a.position
                                .distance_to(&self.position)
                                .partial_cmp(&b.position.distance_to(&self.position))
                                .unwrap_or(std::cmp::Ordering::Equal)
                        });

                    if let Some(player) = closest_player {
                        context.target_player = Some(player.id);
                    }
                }
            }
        }

        context
    }

    pub fn current_state(&self) -> NpcState {
        self.state_machine.current_state()
    }

    pub fn state_name(&self) -> &'static str {
        self.state_machine.state_name()
    }

    pub fn get_intent(&self) -> Option<&NpcIntent> {
        self.current_intent.as_ref()
    }

    pub fn suspicious_level(&self) -> f32 {
        self.state_machine.suspicious_level()
    }

    pub fn reset_behavior_tree(&mut self) {
        self.behavior_tree.reset();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcInfo {
    pub id: Uuid,
    pub name: String,
    pub position: Position,
    pub state: String,
    pub suspicious_level: f32,
    pub intent: Option<NpcIntent>,
}

impl From<&Npc> for NpcInfo {
    fn from(npc: &Npc) -> Self {
        Self {
            id: npc.id,
            name: npc.name.clone(),
            position: npc.position,
            state: npc.state_name().to_string(),
            suspicious_level: npc.suspicious_level(),
            intent: npc.get_intent().cloned(),
        }
    }
}
