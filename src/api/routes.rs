use axum::{
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    Json,
    routing::{get, post},
    Router,
};
use uuid::Uuid;

use crate::game::game_state::SharedGameState;
use crate::game::player::PlayerUpdate;
use crate::game::map::{Position, TileType};
use crate::api::types::*;

pub fn create_router(game_state: SharedGameState) -> Router {
    Router::new()
        .route("/api/status", get(get_game_status))
        .route("/api/map", get(get_map_info))
        .route("/api/players", post(create_player))
        .route("/api/players/:id", get(get_player_info))
        .route("/api/players/update", post(update_player))
        .route("/api/players/respawn", post(respawn_player))
        .route("/api/npcs", get(get_all_npcs_intent))
        .route("/api/npcs/:id", get(get_npc_intent))
        .route("/api/npcs/:id/detail", get(get_npc_detail))
        .route("/api/blackboard", get(get_blackboard))
        .route("/api/control/run", post(set_running))
        .route("/api/control/reset", post(reset_game))
        .with_state(game_state)
}

#[axum::debug_handler]
async fn get_game_status(
    State(state): State<SharedGameState>,
) -> impl IntoResponse {
    let game = state.lock();
    let status = game.get_status();
    let response = ApiResponse::success(GameStatusResponse { status });
    (StatusCode::OK, Json(response))
}

#[axum::debug_handler]
async fn get_map_info(
    State(state): State<SharedGameState>,
) -> impl IntoResponse {
    let game = state.lock();

    let mut obstacles = Vec::new();
    for x in 0..game.map.width {
        for y in 0..game.map.height {
            let pos = Position::new(x, y);
            if game.map.get_tile(&pos) == TileType::Obstacle {
                obstacles.push(pos);
            }
        }
    }

    let npcs: Vec<NpcPositionInfo> = game
        .get_all_npcs()
        .iter()
        .map(|n| NpcPositionInfo {
            id: n.id,
            name: n.name.clone(),
            position: n.position,
            state: n.state_name().to_string(),
        })
        .collect();

    let players: Vec<PlayerPositionInfo> = game
        .get_all_players()
        .iter()
        .map(|p| PlayerPositionInfo {
            id: p.id,
            position: p.position,
            is_alive: p.is_alive,
        })
        .collect();

    let response = ApiResponse::success(MapInfoResponse {
        width: game.map.width,
        height: game.map.height,
        obstacles,
        npcs,
        players,
    });

    (StatusCode::OK, Json(response))
}

#[axum::debug_handler]
async fn create_player(
    State(state): State<SharedGameState>,
    Json(request): Json<CreatePlayerRequest>,
) -> impl IntoResponse {
    let mut game = state.lock();
    let player_id = game.add_player(request.start_position);
    let player = game.get_player(player_id).unwrap();

    let response = ApiResponse::success(CreatePlayerResponse {
        player_id,
        start_position: player.position,
    });

    (StatusCode::CREATED, Json(response))
}

#[axum::debug_handler]
async fn get_player_info(
    State(state): State<SharedGameState>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> impl IntoResponse {
    let game = state.lock();

    match game.get_player(id) {
        Some(player) => {
            let response = ApiResponse::success(PlayerInfoResponse {
                player_id: player.id,
                position: player.position,
                movement_mode: player.movement_mode,
                is_alive: player.is_alive,
                detected: player.detected,
            });
            (StatusCode::OK, Json(response))
        }
        None => {
            let response: ApiResponse<PlayerInfoResponse> =
                ApiResponse::error(format!("Player {} not found", id));
            (StatusCode::NOT_FOUND, Json(response))
        }
    }
}

#[axum::debug_handler]
async fn update_player(
    State(state): State<SharedGameState>,
    Json(request): Json<PlayerUpdateRequest>,
) -> impl IntoResponse {
    let mut game = state.lock();

    let update = PlayerUpdate {
        player_id: request.player_id,
        position: request.position,
        movement_mode: request.movement_mode,
    };

    match game.update_player(update) {
        Ok(()) => {
            let player = game.get_player(request.player_id).unwrap();
            let response = ApiResponse::success(PlayerUpdateResponse {
                player_id: player.id,
                position: player.position,
                movement_mode: player.movement_mode,
                is_alive: player.is_alive,
                detected: player.detected,
            });
            (StatusCode::OK, Json(response))
        }
        Err(e) => {
            let response: ApiResponse<PlayerUpdateResponse> = ApiResponse::error(e);
            (StatusCode::BAD_REQUEST, Json(response))
        }
    }
}

#[axum::debug_handler]
async fn respawn_player(
    State(state): State<SharedGameState>,
    Json(request): Json<RespawnPlayerRequest>,
) -> impl IntoResponse {
    let mut game = state.lock();

    match game.respawn_player(request.player_id, request.position) {
        Ok(()) => {
            let player = game.get_player(request.player_id).unwrap();
            let response = ApiResponse::success(PlayerInfoResponse {
                player_id: player.id,
                position: player.position,
                movement_mode: player.movement_mode,
                is_alive: player.is_alive,
                detected: player.detected,
            });
            (StatusCode::OK, Json(response))
        }
        Err(e) => {
            let response: ApiResponse<PlayerInfoResponse> = ApiResponse::error(e);
            (StatusCode::NOT_FOUND, Json(response))
        }
    }
}

#[axum::debug_handler]
async fn get_all_npcs_intent(
    State(state): State<SharedGameState>,
) -> impl IntoResponse {
    let game = state.lock();
    let npcs = game.get_all_npc_info();
    let response = ApiResponse::success(AllNpcsIntentResponse { npcs });
    (StatusCode::OK, Json(response))
}

#[axum::debug_handler]
async fn get_npc_intent(
    State(state): State<SharedGameState>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> impl IntoResponse {
    let game = state.lock();

    match game.get_npc(id) {
        Some(npc) => {
            let intent = npc.get_intent().cloned();
            let response = ApiResponse::success(NpcIntentResponse {
                npc_id: npc.id,
                npc_name: npc.name.clone(),
                position: npc.position,
                state: npc.state_name().to_string(),
                suspicious_level: npc.suspicious_level(),
                intent,
            });
            (StatusCode::OK, Json(response))
        }
        None => {
            let response: ApiResponse<NpcIntentResponse> =
                ApiResponse::error(format!("NPC {} not found", id));
            (StatusCode::NOT_FOUND, Json(response))
        }
    }
}

#[axum::debug_handler]
async fn get_npc_detail(
    State(state): State<SharedGameState>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> impl IntoResponse {
    let game = state.lock();

    match game.get_npc(id) {
        Some(npc) => {
            let response = ApiResponse::success(NpcDetailResponse {
                id: npc.id,
                name: npc.name.clone(),
                position: npc.position,
                state: npc.state_name().to_string(),
                suspicious_level: npc.suspicious_level(),
                view_distance: npc.view_distance,
                hearing_range: npc.hearing_range,
                patrol_route: npc.patrol_route.waypoints.clone(),
                intent: npc.get_intent().cloned(),
            });
            (StatusCode::OK, Json(response))
        }
        None => {
            let response: ApiResponse<NpcDetailResponse> =
                ApiResponse::error(format!("NPC {} not found", id));
            (StatusCode::NOT_FOUND, Json(response))
        }
    }
}

#[axum::debug_handler]
async fn get_blackboard(
    State(state): State<SharedGameState>,
) -> impl IntoResponse {
    let game = state.lock();
    let points: Vec<SuspiciousPointInfo> = game
        .get_suspicious_points()
        .into_iter()
        .map(|p| SuspiciousPointInfo {
            id: p.id,
            position: p.position,
            discovered_by: p.discovered_by,
            discovered_at: p.discovered_at,
            ttl_secs: p.ttl_secs,
            intensity: p.intensity,
        })
        .collect();

    let response = ApiResponse::success(BlackboardResponse {
        points,
        total_count: game.blackboard.point_count(),
    });
    (StatusCode::OK, Json(response))
}

#[axum::debug_handler]
async fn set_running(
    State(state): State<SharedGameState>,
    Json(request): Json<ControlRequest>,
) -> impl IntoResponse {
    let mut game = state.lock();
    game.set_running(request.running);

    let status = game.get_status();
    let response = ApiResponse::success(GameStatusResponse { status });
    (StatusCode::OK, Json(response))
}

#[axum::debug_handler]
async fn reset_game(
    State(state): State<SharedGameState>,
    Json(_request): Json<ResetRequest>,
) -> impl IntoResponse {
    let mut game = state.lock();
    game.reset_game();

    let status = game.get_status();
    let response = ApiResponse::success(GameStatusResponse { status });
    (StatusCode::OK, Json(response))
}
