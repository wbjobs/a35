use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game::map::Position;
use crate::game::player::MovementMode;
use crate::game::npc::{NpcInfo, NpcIntent};
use crate::game::game_state::GameStatus;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn error(message: String) -> Self {
        Self {
            success: false,
            data: None,
            error: Some(message),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePlayerRequest {
    pub start_position: Option<Position>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePlayerResponse {
    pub player_id: Uuid,
    pub start_position: Position,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerUpdateRequest {
    pub player_id: Uuid,
    pub position: Position,
    pub movement_mode: MovementMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerUpdateResponse {
    pub player_id: Uuid,
    pub position: Position,
    pub movement_mode: MovementMode,
    pub is_alive: bool,
    pub detected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerInfoResponse {
    pub player_id: Uuid,
    pub position: Position,
    pub movement_mode: MovementMode,
    pub is_alive: bool,
    pub detected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcIntentResponse {
    pub npc_id: Uuid,
    pub npc_name: String,
    pub position: Position,
    pub state: String,
    pub suspicious_level: f32,
    pub intent: Option<NpcIntent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AllNpcsIntentResponse {
    pub npcs: Vec<NpcInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameStatusResponse {
    pub status: GameStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlRequest {
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResetRequest {
    pub reset_players: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RespawnPlayerRequest {
    pub player_id: Uuid,
    pub position: Option<Position>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapInfoResponse {
    pub width: i32,
    pub height: i32,
    pub obstacles: Vec<Position>,
    pub npcs: Vec<NpcPositionInfo>,
    pub players: Vec<PlayerPositionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcPositionInfo {
    pub id: Uuid,
    pub name: String,
    pub position: Position,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerPositionInfo {
    pub id: Uuid,
    pub position: Position,
    pub is_alive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcDetailResponse {
    pub id: Uuid,
    pub name: String,
    pub position: Position,
    pub state: String,
    pub suspicious_level: f32,
    pub view_distance: i32,
    pub hearing_range: f32,
    pub patrol_route: Vec<Position>,
    pub intent: Option<NpcIntent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuspiciousPointInfo {
    pub id: Uuid,
    pub position: Position,
    pub discovered_by: Uuid,
    pub discovered_at: u64,
    pub ttl_secs: u64,
    pub intensity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlackboardResponse {
    pub points: Vec<SuspiciousPointInfo>,
    pub total_count: usize,
}
