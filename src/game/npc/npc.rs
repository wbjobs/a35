use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::game::map::{GridMap, Position, PatrolRoute};
use crate::game::player::Player;
use crate::game::quadtree::{Entity, Quadtree};
use crate::game::npc::state_machine::{StateMachine, NpcState};
use crate::game::npc::behavior_tree::{
    BehaviorContext, BehaviorNode, BehaviorType, create_full_behavior_tree,
};
use crate::game::pathfinding_pool::{PathResult, PathfindingThreadPool};
use crate::game::blackboard::SharedBlackboard;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcIntent {
    pub behavior: BehaviorType,
    pub description: String,
    pub target_position: Option<Position>,
    pub current_path: Vec<Position>,
    pub is_flanker: bool,
    pub flank_partner: Option<Uuid>,
    pub near_suspicious_point: bool,
    pub blackboard_reports_count: usize,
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
    pending_path_request: Option<Uuid>,
    path_cache: HashMap<String, Vec<Position>>,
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
            pending_path_request: None,
            path_cache: HashMap::new(),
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

    fn query_nearby_players<'a>(
        &self,
        player_ids: &[Entity],
        all_players: &'a HashMap<Uuid, Player>,
        map: &GridMap,
    ) -> Vec<&'a Player> {
        player_ids
            .iter()
            .filter_map(|e| all_players.get(&e.id))
            .filter(|p| {
                let dist = self.position.distance_to(&p.position);
                dist <= (self.view_distance as f32 + 5.0) || dist <= self.hearing_range + 5.0
            })
            .filter(|p| self.can_see_player(p, map) || self.can_hear_player(p))
            .collect()
    }

    pub fn update_with_quadtree(
        &mut self,
        delta_time: f32,
        map: &GridMap,
        quadtree: &Quadtree,
        all_players: &HashMap<Uuid, Player>,
        all_npcs: &[(Uuid, Position)],
        pathfinding_pool: &PathfindingThreadPool,
        blackboard: &mut SharedBlackboard,
        tick_count: u64,
    ) {
        let nearby_entities = quadtree.query_nearby(&self.position, self.view_distance + 5);
        let nearby_players: Vec<Player> = self
            .query_nearby_players(&nearby_entities, all_players, map)
            .into_iter()
            .cloned()
            .collect();

        let mut saw_player = false;
        for player in &nearby_players {
            let detection = self.detection_amount(player, map);
            if detection > 0.0 {
                self.state_machine
                    .update_suspicion(detection * delta_time, player.position);
                if self.can_see_player(player, map) {
                    saw_player = true;
                    blackboard.report_suspicious(
                        player.position,
                        self.id,
                        tick_count,
                        detection * delta_time,
                    );
                }
            }
        }

        let nearby_suspicious = blackboard.get_nearby_suspicious(&self.position, tick_count);
        self.state_machine
            .set_near_suspicious_point(!nearby_suspicious.is_empty());

        if nearby_suspicious.is_empty() {
            let bb_intensity: f32 = nearby_suspicious
                .iter()
                .map(|p| p.decayed_intensity(tick_count, 10.0))
                .sum();
            if bb_intensity > 20.0 {
                self.state_machine
                    .update_suspicion(bb_intensity * delta_time * 0.3, self.position);
            }
        }

        self.state_machine.decay_suspicion(delta_time);

        if !saw_player {
            if let Some(last_pos) = self.state_machine.last_known_player_position() {
                let fake_player = Player::new(Uuid::new_v4(), last_pos);
                self.state_machine
                    .evaluate_state(&self.position, &[fake_player]);
            }
        } else {
            self.state_machine
                .evaluate_state(&self.position, &nearby_players);
        }

        if let Some(result) = pathfinding_pool.get_and_clear_result(&self.id) {
            self.handle_path_result(result);
        }

        let can_move = match self.state_machine.current_state() {
            NpcState::Cautious => {
                self.last_move_time.elapsed().as_secs_f32() >= (self.move_cooldown / self.speed) * 2.0
            }
            _ => {
                self.last_move_time.elapsed().as_secs_f32() >= self.move_cooldown / self.speed
            }
        };

        if can_move {
            let mut context =
                self.create_behavior_context(map, &nearby_players, all_npcs, tick_count);
            self.apply_path_cache_to_context(&mut context);

            context.set_blackboard_data(&nearby_suspicious, 10.0);

            let _status = self.behavior_tree.tick(&mut context);

            self.position = context.npc_position;
            self.last_move_time = std::time::Instant::now();

            self.collect_path_cache_from_context(&context);

            let requests = context.take_path_requests();
            for req in requests {
                self.pending_path_request = Some(req.request_id);
                pathfinding_pool.submit_request(req);
            }

            self.current_intent = Some(NpcIntent {
                behavior: self.behavior_tree.get_type(),
                description: self.behavior_tree.get_type().description().to_string(),
                target_position: self.state_machine.last_known_player_position(),
                current_path: context.current_path,
                is_flanker: context.is_flanker,
                flank_partner: context.flank_partner,
                near_suspicious_point: context.near_suspicious_point,
                blackboard_reports_count: context.blackboard_reports.len(),
            });
        }
    }

    fn handle_path_result(&mut self, result: PathResult) {
        self.pending_path_request = None;
        if let Some(path) = result.path {
            if !path.is_empty() {
                let key = match &path[..] {
                    [start, rest @ ..] if !rest.is_empty() => {
                        BehaviorContext::cache_key_normal(start, rest.last().unwrap())
                    }
                    _ => return,
                };
                if self.path_cache.len() > 32 {
                    if let Some(old_key) = self.path_cache.keys().next().cloned() {
                        self.path_cache.remove(&old_key);
                    }
                }
                self.path_cache.insert(key, path);
            }
        }
    }

    fn apply_path_cache_to_context(&self, context: &mut BehaviorContext) {
        for (k, v) in &self.path_cache {
            context.store_cached_path(k.clone(), v.clone());
        }
    }

    fn collect_path_cache_from_context(&mut self, context: &BehaviorContext) {
        for (k, v) in &context.cached_paths {
            if !self.path_cache.contains_key(k) {
                if self.path_cache.len() > 32 {
                    if let Some(old_key) = self.path_cache.keys().next().cloned() {
                        self.path_cache.remove(&old_key);
                    }
                }
                self.path_cache.insert(k.clone(), v.clone());
            }
        }
    }

    fn create_behavior_context(
        &self,
        map: &GridMap,
        players: &[Player],
        all_npcs: &[(Uuid, Position)],
        _tick_count: u64,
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
                if let Some(player) = players.iter().find(|p| p.is_alive && p.position == last_pos)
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
