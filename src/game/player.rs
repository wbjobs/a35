use serde::{Deserialize, Serialize};
use uuid::Uuid;
use chrono::{DateTime, Utc};

use crate::game::map::Position;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MovementMode {
    Walk,
    Run,
    Crouch,
}

impl MovementMode {
    pub fn speed_multiplier(&self) -> f32 {
        match self {
            MovementMode::Walk => 1.0,
            MovementMode::Run => 2.0,
            MovementMode::Crouch => 0.5,
        }
    }

    pub fn detection_multiplier(&self) -> f32 {
        match self {
            MovementMode::Walk => 1.0,
            MovementMode::Run => 2.0,
            MovementMode::Crouch => 0.3,
        }
    }

    pub fn noise_level(&self) -> f32 {
        match self {
            MovementMode::Walk => 0.3,
            MovementMode::Run => 1.0,
            MovementMode::Crouch => 0.1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: Uuid,
    pub position: Position,
    pub movement_mode: MovementMode,
    pub last_update: DateTime<Utc>,
    pub is_alive: bool,
    pub detected: bool,
}

impl Player {
    pub fn new(id: Uuid, position: Position) -> Self {
        Self {
            id,
            position,
            movement_mode: MovementMode::Walk,
            last_update: Utc::now(),
            is_alive: true,
            detected: false,
        }
    }

    pub fn update_position(&mut self, new_position: Position, mode: MovementMode) {
        self.position = new_position;
        self.movement_mode = mode;
        self.last_update = Utc::now();
    }

    pub fn detection_radius_factor(&self) -> f32 {
        self.movement_mode.detection_multiplier()
    }

    pub fn can_be_detected_by(&self, npc_pos: &Position, view_distance: i32) -> bool {
        let distance = self.position.distance_to(npc_pos);
        let effective_distance = view_distance as f32 * self.detection_radius_factor();
        distance <= effective_distance
    }

    pub fn noise_radius(&self) -> f32 {
        5.0 * self.movement_mode.noise_level()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerUpdate {
    pub player_id: Uuid,
    pub position: Position,
    pub movement_mode: MovementMode,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_movement_mode_multipliers() {
        assert_eq!(MovementMode::Walk.speed_multiplier(), 1.0);
        assert_eq!(MovementMode::Run.speed_multiplier(), 2.0);
        assert_eq!(MovementMode::Crouch.speed_multiplier(), 0.5);
        
        assert_eq!(MovementMode::Walk.detection_multiplier(), 1.0);
        assert_eq!(MovementMode::Run.detection_multiplier(), 2.0);
        assert_eq!(MovementMode::Crouch.detection_multiplier(), 0.3);
    }

    #[test]
    fn test_player_creation() {
        let id = Uuid::new_v4();
        let pos = Position::new(5, 5);
        let player = Player::new(id, pos);
        
        assert_eq!(player.id, id);
        assert_eq!(player.position, pos);
        assert_eq!(player.movement_mode, MovementMode::Walk);
        assert!(player.is_alive);
    }

    #[test]
    fn test_player_update() {
        let id = Uuid::new_v4();
        let pos = Position::new(5, 5);
        let mut player = Player::new(id, pos);
        
        let new_pos = Position::new(10, 10);
        player.update_position(new_pos, MovementMode::Crouch);
        
        assert_eq!(player.position, new_pos);
        assert_eq!(player.movement_mode, MovementMode::Crouch);
    }
}
