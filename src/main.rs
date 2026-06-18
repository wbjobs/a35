use std::time::Duration;
use tower_http::cors::{CorsLayer, Any};
use http::Method;

use stealth_game_server::game::game_state::{create_shared_game_state, SharedGameState};
use stealth_game_server::api::routes::create_router;

#[tokio::main]
async fn main() {
    println!("========================================");
    println!("   潜入类游戏服务端 - NPC AI 系统");
    println!("   基于状态机 + 行为树的战术决策");
    println!("========================================");
    println!();

    let game_state = create_shared_game_state();

    {
        let game = game_state.lock();
        println!("地图大小: {} x {}", game.map.width, game.map.height);
        println!("NPC数量: {}", game.npcs.len());
        println!("巡逻路线: {} 条", game.npcs.len());
        println!();

        for (i, npc) in game.npcs.iter().enumerate() {
            println!("  NPC #{}: {} 位置: ({}, {})",
                i + 1, npc.name, npc.position.x, npc.position.y
            );
        }
    }

    start_game_loop(game_state.clone());

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    let app = create_router(game_state.clone())
        .layer(cors);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
        .await
        .expect("Failed to bind to port 8080");

    println!();
    println!("========================================");
    println!("HTTP 服务器已启动: http://localhost:8080");
    println!("========================================");
    println!();
    println!("可用API接口:");
    println!("  GET  /api/status          - 获取游戏状态");
    println!("  GET  /api/map             - 获取地图信息");
    println!("  POST /api/players         - 创建玩家");
    println!("  GET  /api/players/:id     - 获取玩家信息");
    println!("  POST /api/players/update  - 更新玩家位置和行动");
    println!("  POST /api/players/respawn - 玩家复活");
    println!("  GET  /api/npcs            - 获取所有NPC意图");
    println!("  GET  /api/npcs/:id        - 获取单个NPC意图");
    println!("  GET  /api/npcs/:id/detail - 获取单个NPC详情");
    println!("  POST /api/control/run     - 开始/暂停游戏");
    println!("  POST /api/control/reset   - 重置游戏");
    println!();

    axum::serve(listener, app)
        .await
        .expect("Failed to run server");
}

fn start_game_loop(game_state: SharedGameState) {
    std::thread::spawn(move || {
        println!("游戏主循环已启动...");
        loop {
            {
                let mut game = game_state.lock();
                game.tick();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}
