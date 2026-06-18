use std::collections::HashMap;
use std::sync::Arc;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game::map::{GridMap, Position, create_default_map, create_default_patrol_routes};
use crate::game::player::{Player, PlayerUpdate, MovementMode};
use crate::game::npc::{Npc, NpcInfo};
use crate::game::quadtree::{Entity, Quadtree, create_quadtree_for_map};
use crate::game::pathfinding_pool::PathfindingThreadPool;
use crate::game::blackboard::{SharedBlackboard, SuspiciousPoint};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameStatus {
    pub map_width: i32,
    pub map_height: i32,
    pub player_count: usize,
    pub npc_count: usize,
    pub tick_count: u64,
    pub running: bool,
    pub suspicious_points_count: usize,
}

pub struct GameState {
    pub map: GridMap,
    pub players: HashMap<Uuid, Player>,
    pub npcs: Vec<Npc>,
    pub tick_count: u64,
    pub running: bool,
    last_tick_time: std::time::Instant,
    tick_rate: f32,
    player_quadtree: Quadtree,
    pub blackboard: SharedBlackboard,
}

impl GameState {
    pub fn new() -> Self {
        let map = create_default_map();
        let patrol_routes = create_default_patrol_routes();
        let mut npcs = Vec::new();

        let npc_names = ["Alpha", "Bravo", "Charlie", "Delta", "Echo"];

        for (i, (name, route)) in npc_names.iter().zip(patrol_routes.into_iter()).enumerate() {
            let start_pos = route.waypoints[0];
            let npc = Npc::new(
                Uuid::new_v4(),
                format!("守卫#{} - {}", i + 1, name),
                start_pos,
                route,
                &map,
            );
            npcs.push(npc);
        }

        let player_quadtree = create_quadtree_for_map(map.width, map.height);
        let blackboard = SharedBlackboard::new(10.0);

        Self {
            map,
            players: HashMap::new(),
            npcs,
            tick_count: 0,
            running: true,
            last_tick_time: std::time::Instant::now(),
            tick_rate: 10.0,
            player_quadtree,
            blackboard,
        }
    }

    fn rebuild_quadtree(&mut self) {
        let entities: Vec<Entity> = self
            .players
            .values()
            .filter(|p| p.is_alive)
            .map(|p| Entity::new(p.id, p.position))
            .collect();
        self.player_quadtree.rebuild_from_entities(&entities);
    }

    pub fn add_player(&mut self, start_position: Option<Position>) -> Uuid {
        let player_id = Uuid::new_v4();
        let pos = start_position.unwrap_or_else(|| Position::new(15, 10));
        let player = Player::new(player_id, pos);
        self.players.insert(player_id, player);
        self.rebuild_quadtree();
        player_id
    }

    pub fn remove_player(&mut self, player_id: Uuid) {
        self.players.remove(&player_id);
        self.rebuild_quadtree();
    }

    pub fn update_player(&mut self, update: PlayerUpdate) -> Result<(), String> {
        let player = self
            .players
            .get_mut(&update.player_id)
            .ok_or_else(|| format!("Player {} not found", update.player_id))?;

        if !self.map.is_walkable(&update.position) {
            return Err(format!("Position {:?} is not walkable", update.position));
        }

        player.update_position(update.position, update.movement_mode);
        self.rebuild_quadtree();
        Ok(())
    }

    pub fn get_player(&self, player_id: Uuid) -> Option<&Player> {
        self.players.get(&player_id)
    }

    pub fn get_all_players(&self) -> Vec<&Player> {
        self.players.values().collect()
    }

    pub fn get_npc(&self, npc_id: Uuid) -> Option<&Npc> {
        self.npcs.iter().find(|n| n.id == npc_id)
    }

    pub fn get_all_npcs(&self) -> &[Npc] {
        &self.npcs
    }

    pub fn get_npc_info(&self, npc_id: Uuid) -> Option<NpcInfo> {
        self.get_npc(npc_id).map(NpcInfo::from)
    }

    pub fn get_all_npc_info(&self) -> Vec<NpcInfo> {
        self.npcs.iter().map(NpcInfo::from).collect()
    }

    pub fn get_suspicious_points(&self) -> Vec<&SuspiciousPoint> {
        self.blackboard.get_all_points().iter().collect()
    }

    pub fn tick(&mut self, pathfinding_pool: &PathfindingThreadPool) {
        if !self.running {
            return;
        }

        let delta_time = self.last_tick_time.elapsed().as_secs_f32();
        let tick_interval = 1.0 / self.tick_rate;

        if delta_time < tick_interval {
            return;
        }

        self.last_tick_time = std::time::Instant::now();
        self.tick_count += 1;

        self.blackboard.expire_old_entries(self.tick_count);

        let npc_positions: Vec<(Uuid, Position)> = self
            .npcs
            .iter()
            .map(|n| (n.id, n.position))
            .collect();

        let tick_count = self.tick_count;
        for npc in &mut self.npcs {
            npc.update_with_quadtree(
                delta_time,
                &self.map,
                &self.player_quadtree,
                &self.players,
                &npc_positions,
                pathfinding_pool,
                &mut self.blackboard,
                tick_count,
            );
        }

        self.check_captures();
    }

    fn check_captures(&mut self) {
        let npc_positions: Vec<Position> = self.npcs.iter().map(|n| n.position).collect();

        let mut captured = false;
        for player in self.players.values_mut() {
            if !player.is_alive {
                continue;
            }

            for npc_pos in &npc_positions {
                if player.position.distance_to(npc_pos) < 1.5 {
                    player.is_alive = false;
                    player.detected = true;
                    captured = true;
                    break;
                }
            }
        }

        if captured {
            self.rebuild_quadtree();
        }
    }

    pub fn get_status(&self) -> GameStatus {
        GameStatus {
            map_width: self.map.width,
            map_height: self.map.height,
            player_count: self.players.len(),
            npc_count: self.npcs.len(),
            tick_count: self.tick_count,
            running: self.running,
            suspicious_points_count: self.blackboard.point_count(),
        }
    }

    pub fn set_running(&mut self, running: bool) {
        self.running = running;
    }

    pub fn reset_game(&mut self) {
        self.players.clear();
        self.tick_count = 0;
        self.running = true;
        self.blackboard.clear();
        self.rebuild_quadtree();

        for npc in &mut self.npcs {
            if let Some(start_pos) = npc.patrol_route.waypoints.first() {
                npc.position = *start_pos;
            }
            npc.state_machine = Default::default();
            npc.reset_behavior_tree();
            npc.current_intent = None;
            npc.patrol_route.current_index = 0;
            npc.last_move_time = std::time::Instant::now();
        }
    }

    pub fn respawn_player(&mut self, player_id: Uuid, position: Option<Position>) -> Result<(), String> {
        let player = self
            .players
            .get_mut(&player_id)
            .ok_or_else(|| format!("Player {} not found", player_id))?;

        player.is_alive = true;
        player.detected = false;
        player.position = position.unwrap_or_else(|| Position::new(15, 10));
        player.movement_mode = MovementMode::Walk;
        player.last_update = chrono::Utc::now();

        self.rebuild_quadtree();
        Ok(())
    }
}

pub type SharedGameState = Arc<Mutex<GameState>>;

pub fn create_shared_game_state() -> SharedGameState {
    Arc::new(Mutex::new(GameState::new()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::pathfinding_pool::PathfindingThreadPool;
    use std::sync::Arc;

    fn create_test_pool(map: &GridMap) -> PathfindingThreadPool {
        let shared_map = Arc::new(Mutex::new(map.clone()));
        PathfindingThreadPool::new(1, shared_map)
    }

    #[test]
    fn test_game_state_creation() {
        let state = GameState::new();
        assert!(state.running);
        assert_eq!(state.npcs.len(), 5);
        assert_eq!(state.players.len(), 0);
    }

    #[test]
    fn test_add_and_remove_player() {
        let mut state = GameState::new();
        let player_id = state.add_player(None);

        assert_eq!(state.players.len(), 1);
        assert!(state.get_player(player_id).is_some());

        state.remove_player(player_id);
        assert_eq!(state.players.len(), 0);
    }

    #[test]
    fn test_player_update() {
        let mut state = GameState::new();
        let player_id = state.add_player(None);

        let new_pos = Position::new(10, 10);
        let update = PlayerUpdate {
            player_id,
            position: new_pos,
            movement_mode: MovementMode::Crouch,
        };

        assert!(state.update_player(update).is_ok());

        let player = state.get_player(player_id).unwrap();
        assert_eq!(player.position, new_pos);
        assert_eq!(player.movement_mode, MovementMode::Crouch);
    }

    #[test]
    fn test_game_tick() {
        let mut state = GameState::new();
        let pool = create_test_pool(&state.map);
        let initial_tick = state.tick_count;

        state.last_tick_time = std::time::Instant::now() - std::time::Duration::from_secs_f32(0.2);
        state.tick(&pool);

        assert_eq!(state.tick_count, initial_tick + 1);
    }

    #[test]
    fn test_get_npc_info() {
        let state = GameState::new();
        let npc = state.npcs.first().unwrap();
        let info = state.get_npc_info(npc.id).unwrap();

        assert_eq!(info.id, npc.id);
        assert_eq!(info.name, npc.name);
        assert_eq!(info.position, npc.position);
    }

    #[test]
    fn test_blackboard_integration() {
        let mut state = GameState::new();
        let npc_id = state.npcs[0].id;

        state.blackboard.report_suspicious(
            Position::new(10, 10),
            npc_id,
            0,
            80.0,
        );

        assert_eq!(state.blackboard.point_count(), 1);
        assert!(state.blackboard.has_nearby_suspicious(&Position::new(11, 11), 0));

        state.blackboard.expire_old_entries(600);
        assert_eq!(state.blackboard.point_count(), 0);
    }
}
