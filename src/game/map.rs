use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

impl Position {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub fn distance_to(&self, other: &Position) -> f32 {
        let dx = (self.x - other.x) as f32;
        let dy = (self.y - other.y) as f32;
        (dx * dx + dy * dy).sqrt()
    }

    pub fn manhattan_distance(&self, other: &Position) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs()
    }

    pub fn neighbors(&self) -> Vec<Position> {
        vec![
            Position::new(self.x + 1, self.y),
            Position::new(self.x - 1, self.y),
            Position::new(self.x, self.y + 1),
            Position::new(self.x, self.y - 1),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileType {
    Floor,
    Wall,
    Obstacle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GridMap {
    pub width: i32,
    pub height: i32,
    tiles: Vec<TileType>,
}

impl GridMap {
    pub fn new(width: i32, height: i32) -> Self {
        let tiles = vec![TileType::Floor; (width * height) as usize];
        Self {
            width,
            height,
            tiles,
        }
    }

    pub fn with_obstacles(width: i32, height: i32, obstacles: &[Position]) -> Self {
        let mut map = Self::new(width, height);
        for pos in obstacles {
            map.set_tile(pos, TileType::Obstacle);
        }
        map
    }

    fn index(&self, pos: &Position) -> Option<usize> {
        if pos.x >= 0 && pos.x < self.width && pos.y >= 0 && pos.y < self.height {
            Some((pos.y * self.width + pos.x) as usize)
        } else {
            None
        }
    }

    pub fn get_tile(&self, pos: &Position) -> TileType {
        self.index(pos)
            .map(|i| self.tiles[i])
            .unwrap_or(TileType::Wall)
    }

    pub fn set_tile(&mut self, pos: &Position, tile: TileType) {
        if let Some(i) = self.index(pos) {
            self.tiles[i] = tile;
        }
    }

    pub fn is_walkable(&self, pos: &Position) -> bool {
        matches!(self.get_tile(pos), TileType::Floor)
    }

    pub fn line_of_sight(&self, from: &Position, to: &Position, max_distance: i32) -> bool {
        if from.manhattan_distance(to) > max_distance {
            return false;
        }

        let dx = (to.x - from.x).abs();
        let dy = (to.y - from.y).abs();
        let sx = if from.x < to.x { 1 } else { -1 };
        let sy = if from.y < to.y { 1 } else { -1 };
        let mut err = dx - dy;

        let mut x = from.x;
        let mut y = from.y;

        loop {
            if x == to.x && y == to.y {
                return true;
            }

            let pos = Position::new(x, y);
            if pos != *from && !self.is_walkable(&pos) {
                return false;
            }

            let e2 = 2 * err;
            if e2 > -dy {
                err -= dy;
                x += sx;
            }
            if e2 < dx {
                err += dx;
                y += sy;
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatrolRoute {
    pub waypoints: Vec<Position>,
    pub current_index: usize,
    pub looping: bool,
}

impl PatrolRoute {
    pub fn new(waypoints: Vec<Position>, looping: bool) -> Self {
        Self {
            waypoints,
            current_index: 0,
            looping,
        }
    }

    pub fn current_waypoint(&self) -> Option<&Position> {
        self.waypoints.get(self.current_index)
    }

    pub fn advance(&mut self) {
        if self.waypoints.is_empty() {
            return;
        }

        self.current_index += 1;
        if self.current_index >= self.waypoints.len() {
            if self.looping {
                self.current_index = 0;
            } else {
                self.current_index = self.waypoints.len() - 1;
            }
        }
    }
}

pub fn create_default_map() -> GridMap {
    let mut map = GridMap::new(30, 20);

    let obstacles = [
        Position::new(5, 5),
        Position::new(5, 6),
        Position::new(5, 7),
        Position::new(6, 7),
        Position::new(7, 7),
        Position::new(10, 3),
        Position::new(10, 4),
        Position::new(10, 5),
        Position::new(10, 6),
        Position::new(15, 10),
        Position::new(15, 11),
        Position::new(15, 12),
        Position::new(16, 12),
        Position::new(17, 12),
        Position::new(20, 5),
        Position::new(20, 6),
        Position::new(20, 7),
        Position::new(21, 7),
        Position::new(22, 7),
        Position::new(25, 15),
        Position::new(25, 16),
        Position::new(26, 15),
        Position::new(26, 16),
    ];

    for pos in &obstacles {
        map.set_tile(pos, TileType::Obstacle);
    }

    map
}

pub fn create_default_patrol_routes() -> Vec<PatrolRoute> {
    vec![
        PatrolRoute::new(
            vec![
                Position::new(2, 2),
                Position::new(8, 2),
                Position::new(8, 8),
                Position::new(2, 8),
            ],
            true,
        ),
        PatrolRoute::new(
            vec![
                Position::new(12, 2),
                Position::new(18, 2),
                Position::new(18, 8),
                Position::new(12, 8),
            ],
            true,
        ),
        PatrolRoute::new(
            vec![
                Position::new(22, 2),
                Position::new(27, 2),
                Position::new(27, 10),
                Position::new(22, 10),
            ],
            true,
        ),
        PatrolRoute::new(
            vec![
                Position::new(2, 12),
                Position::new(12, 12),
                Position::new(12, 17),
                Position::new(2, 17),
            ],
            true,
        ),
        PatrolRoute::new(
            vec![
                Position::new(18, 12),
                Position::new(27, 12),
                Position::new(27, 17),
                Position::new(18, 17),
            ],
            true,
        ),
    ]
}
