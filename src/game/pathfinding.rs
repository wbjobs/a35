use std::collections::{BinaryHeap, HashMap};
use std::cmp::Ordering;

use crate::game::map::{GridMap, Position};

#[derive(Copy, Clone, PartialEq)]
struct Node {
    position: Position,
    g_cost: f32,
    f_cost: f32,
}

impl Eq for Node {}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_cost
            .partial_cmp(&self.f_cost)
            .unwrap_or(Ordering::Equal)
    }
}

pub fn find_path(
    map: &GridMap,
    start: &Position,
    goal: &Position,
) -> Option<Vec<Position>> {
    if !map.is_walkable(start) || !map.is_walkable(goal) {
        return None;
    }

    if start == goal {
        return Some(vec![*start]);
    }

    let mut open_set = BinaryHeap::new();
    let mut came_from: HashMap<Position, Position> = HashMap::new();
    let mut g_score: HashMap<Position, f32> = HashMap::new();

    let start_node = Node {
        position: *start,
        g_cost: 0.0,
        f_cost: heuristic(start, goal),
    };

    open_set.push(start_node);
    g_score.insert(*start, 0.0);

    while let Some(current) = open_set.pop() {
        if current.position == *goal {
            return Some(reconstruct_path(&came_from, current.position));
        }

        if current.g_cost > *g_score.get(&current.position).unwrap_or(&f32::INFINITY) {
            continue;
        }

        for neighbor in current.position.neighbors() {
            if !map.is_walkable(&neighbor) {
                continue;
            }

            let tentative_g = current.g_cost + 1.0;

            if tentative_g < *g_score.get(&neighbor).unwrap_or(&f32::INFINITY) {
                came_from.insert(neighbor, current.position);
                g_score.insert(neighbor, tentative_g);

                let f_cost = tentative_g + heuristic(&neighbor, goal);
                open_set.push(Node {
                    position: neighbor,
                    g_cost: tentative_g,
                    f_cost,
                });
            }
        }
    }

    None
}

pub fn find_flank_path(
    map: &GridMap,
    npc_pos: &Position,
    player_pos: &Position,
    flanker_pos: &Position,
) -> Option<Vec<Position>> {
    let flank_target = calculate_flank_position(player_pos, flanker_pos, map);
    
    find_path(map, npc_pos, &flank_target)
}

fn calculate_flank_position(
    player_pos: &Position,
    other_npc_pos: &Position,
    map: &GridMap,
) -> Position {
    let dx = player_pos.x - other_npc_pos.x;
    let dy = player_pos.y - other_npc_pos.y;
    
    let target_x = player_pos.x - dx;
    let target_y = player_pos.y - dy;
    
    let search_radius = 8;
    for offset in 0..search_radius {
        for angle in 0..8 {
            let rad = (angle as f32) * std::f32::consts::PI / 4.0;
            let check_x = target_x + (offset as f32 * rad.cos()).round() as i32;
            let check_y = target_y + (offset as f32 * rad.sin()).round() as i32;
            
            let pos = Position::new(check_x, check_y);
            if map.is_walkable(&pos) {
                return pos;
            }
        }
    }
    
    let fallback_positions = [
        Position::new(player_pos.x + 3, player_pos.y),
        Position::new(player_pos.x - 3, player_pos.y),
        Position::new(player_pos.x, player_pos.y + 3),
        Position::new(player_pos.x, player_pos.y - 3),
        Position::new(player_pos.x + 2, player_pos.y + 2),
        Position::new(player_pos.x - 2, player_pos.y - 2),
    ];
    
    for pos in &fallback_positions {
        if map.is_walkable(pos) {
            return *pos;
        }
    }
    
    *player_pos
}

fn heuristic(a: &Position, b: &Position) -> f32 {
    a.distance_to(b)
}

fn reconstruct_path(came_from: &HashMap<Position, Position>, mut current: Position) -> Vec<Position> {
    let mut path = vec![current];
    while let Some(&prev) = came_from.get(&current) {
        path.push(prev);
        current = prev;
    }
    path.reverse();
    path
}

pub fn get_next_step(path: &[Position], current: &Position) -> Option<Position> {
    if path.len() < 2 {
        return None;
    }
    
    for (i, pos) in path.iter().enumerate() {
        if pos == current && i + 1 < path.len() {
            return Some(path[i + 1]);
        }
    }
    
    path.get(1).copied()
}

pub fn find_path_avoiding_positions(
    map: &GridMap,
    start: &Position,
    goal: &Position,
    avoid: &[Position],
) -> Option<Vec<Position>> {
    if !map.is_walkable(start) || !map.is_walkable(goal) {
        return None;
    }

    if start == goal {
        return Some(vec![*start]);
    }

    let mut open_set = BinaryHeap::new();
    let mut came_from: HashMap<Position, Position> = HashMap::new();
    let mut g_score: HashMap<Position, f32> = HashMap::new();

    let start_node = Node {
        position: *start,
        g_cost: 0.0,
        f_cost: heuristic(start, goal),
    };

    open_set.push(start_node);
    g_score.insert(*start, 0.0);

    while let Some(current) = open_set.pop() {
        if current.position == *goal {
            return Some(reconstruct_path(&came_from, current.position));
        }

        if current.g_cost > *g_score.get(&current.position).unwrap_or(&f32::INFINITY) {
            continue;
        }

        for neighbor in current.position.neighbors() {
            if !map.is_walkable(&neighbor) {
                continue;
            }
            
            if avoid.contains(&neighbor) && neighbor != *goal {
                continue;
            }

            let tentative_g = current.g_cost + 1.0;

            if tentative_g < *g_score.get(&neighbor).unwrap_or(&f32::INFINITY) {
                came_from.insert(neighbor, current.position);
                g_score.insert(neighbor, tentative_g);

                let f_cost = tentative_g + heuristic(&neighbor, goal);
                open_set.push(Node {
                    position: neighbor,
                    g_cost: tentative_g,
                    f_cost,
                });
            }
        }
    }

    None
}
