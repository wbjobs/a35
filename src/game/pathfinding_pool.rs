use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game::map::{GridMap, Position};
use crate::game::pathfinding::{find_path, find_flank_path};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum PathRequestType {
    Normal {
        start: Position,
        goal: Position,
    },
    Flank {
        npc_pos: Position,
        player_pos: Position,
        flanker_pos: Position,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathRequest {
    pub request_id: Uuid,
    pub npc_id: Uuid,
    pub request_type: PathRequestType,
    pub timestamp: u64,
}

impl PathRequest {
    pub fn new_normal(npc_id: Uuid, start: Position, goal: Position, timestamp: u64) -> Self {
        Self {
            request_id: Uuid::new_v4(),
            npc_id,
            request_type: PathRequestType::Normal { start, goal },
            timestamp,
        }
    }

    pub fn new_flank(
        npc_id: Uuid,
        npc_pos: Position,
        player_pos: Position,
        flanker_pos: Position,
        timestamp: u64,
    ) -> Self {
        Self {
            request_id: Uuid::new_v4(),
            npc_id,
            request_type: PathRequestType::Flank {
                npc_pos,
                player_pos,
                flanker_pos,
            },
            timestamp,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathResult {
    pub request_id: Uuid,
    pub npc_id: Uuid,
    pub path: Option<Vec<Position>>,
    pub timestamp: u64,
}

pub type SharedPathResultCache = Arc<Mutex<HashMap<Uuid, PathResult>>>;
pub type SharedMap = Arc<Mutex<GridMap>>;

pub struct PathfindingThreadPool {
    _worker_handles: Vec<JoinHandle<()>>,
    request_sender: Sender<PathRequest>,
    result_cache: SharedPathResultCache,
}

impl PathfindingThreadPool {
    pub fn new(num_workers: usize, map: SharedMap) -> Self {
        let mut worker_handles = Vec::with_capacity(num_workers);
        let (request_sender, request_receiver) = channel::<PathRequest>();
        let result_cache: SharedPathResultCache = Arc::new(Mutex::new(HashMap::new()));

        let shared_rx = Arc::new(Mutex::new(request_receiver));

        for i in 0..num_workers {
            let map_clone = Arc::clone(&map);
            let cache_clone = Arc::clone(&result_cache);
            let shared_rx_clone = Arc::clone(&shared_rx);

            let handle = thread::spawn(move || {
                println!("[寻路工作线程 #{}] 已启动", i);
                loop {
                    let request = {
                        let rx = shared_rx_clone.lock();
                        match rx.recv() {
                            Ok(req) => req,
                            Err(_) => break,
                        }
                    };

                    let map = map_clone.lock();
                    let path = match &request.request_type {
                        PathRequestType::Normal { start, goal } => find_path(&map, start, goal),
                        PathRequestType::Flank {
                            npc_pos,
                            player_pos,
                            flanker_pos,
                        } => find_flank_path(&map, npc_pos, player_pos, flanker_pos),
                    };

                    let result = PathResult {
                        request_id: request.request_id,
                        npc_id: request.npc_id,
                        path,
                        timestamp: request.timestamp,
                    };

                    let mut cache = cache_clone.lock();
                    cache.insert(request.npc_id, result);
                }
                println!("[寻路工作线程 #{}] 已退出", i);
            });

            worker_handles.push(handle);
        }

        Self {
            _worker_handles: worker_handles,
            request_sender,
            result_cache,
        }
    }

    pub fn submit_request(&self, request: PathRequest) {
        if let Err(e) = self.request_sender.send(request) {
            eprintln!("[寻路线程池] 发送请求失败: {}", e);
        }
    }

    pub fn get_result(&self, npc_id: &Uuid) -> Option<PathResult> {
        let cache = self.result_cache.lock();
        cache.get(npc_id).cloned()
    }

    pub fn get_and_clear_result(&self, npc_id: &Uuid) -> Option<PathResult> {
        let mut cache = self.result_cache.lock();
        cache.remove(npc_id)
    }

    pub fn has_pending_result(&self, npc_id: &Uuid) -> bool {
        let cache = self.result_cache.lock();
        cache.contains_key(npc_id)
    }

    pub fn clear_all_results(&self) {
        let mut cache = self.result_cache.lock();
        cache.clear();
    }
}

pub type SharedPathfindingThreadPool = Arc<PathfindingThreadPool>;

pub fn create_pathfinding_thread_pool(num_workers: usize, map: SharedMap) -> SharedPathfindingThreadPool {
    Arc::new(PathfindingThreadPool::new(num_workers, map))
}
