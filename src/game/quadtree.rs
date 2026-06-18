use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game::map::Position;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Entity {
    pub id: Uuid,
    pub position: Position,
}

impl Entity {
    pub fn new(id: Uuid, position: Position) -> Self {
        Self { id, position }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    pub fn contains(&self, pos: &Position) -> bool {
        pos.x >= self.x
            && pos.x < self.x + self.width
            && pos.y >= self.y
            && pos.y < self.y + self.height
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }

    pub fn center(&self) -> Position {
        Position::new(self.x + self.width / 2, self.y + self.height / 2)
    }
}

const MAX_ENTITIES_PER_NODE: usize = 8;
const MAX_DEPTH: usize = 5;

pub struct Quadtree {
    boundary: Rect,
    depth: usize,
    entities: Vec<Entity>,
    children: Option<[Box<Quadtree>; 4]>,
}

impl Quadtree {
    pub fn new(boundary: Rect) -> Self {
        Self::with_depth(boundary, 0)
    }

    fn with_depth(boundary: Rect, depth: usize) -> Self {
        Self {
            boundary,
            depth,
            entities: Vec::new(),
            children: None,
        }
    }

    pub fn clear(&mut self) {
        self.entities.clear();
        if let Some(children) = &mut self.children {
            for child in children.iter_mut() {
                child.clear();
            }
        }
        self.children = None;
    }

    fn subdivide(&mut self) {
        let half_w = self.boundary.width / 2;
        let half_h = self.boundary.height / 2;
        let x = self.boundary.x;
        let y = self.boundary.y;
        let next_depth = self.depth + 1;

        let nw = Rect::new(x, y, half_w, half_h);
        let ne = Rect::new(x + half_w, y, half_w, half_h);
        let sw = Rect::new(x, y + half_h, half_w, half_h);
        let se = Rect::new(x + half_w, y + half_h, half_w, half_h);

        self.children = Some([
            Box::new(Quadtree::with_depth(nw, next_depth)),
            Box::new(Quadtree::with_depth(ne, next_depth)),
            Box::new(Quadtree::with_depth(sw, next_depth)),
            Box::new(Quadtree::with_depth(se, next_depth)),
        ]);
    }

    fn get_child_index(&self, pos: &Position) -> Option<usize> {
        let children = self.children.as_ref()?;
        for (i, child) in children.iter().enumerate() {
            if child.boundary.contains(pos) {
                return Some(i);
            }
        }
        None
    }

    pub fn insert(&mut self, entity: Entity) -> bool {
        if !self.boundary.contains(&entity.position) {
            return false;
        }

        if self.entities.len() < MAX_ENTITIES_PER_NODE || self.depth >= MAX_DEPTH {
            self.entities.push(entity);
            return true;
        }

        if self.children.is_none() {
            self.subdivide();
        }

        if let Some(idx) = self.get_child_index(&entity.position) {
            if let Some(children) = &mut self.children {
                return children[idx].insert(entity);
            }
        }

        self.entities.push(entity);
        true
    }

    pub fn query(&self, range: &Rect) -> Vec<Entity> {
        let mut results = Vec::new();
        self.query_internal(range, &mut results);
        results
    }

    fn query_internal(&self, range: &Rect, results: &mut Vec<Entity>) {
        if !self.boundary.intersects(range) {
            return;
        }

        for entity in &self.entities {
            if range.contains(&entity.position) {
                results.push(*entity);
            }
        }

        if let Some(children) = &self.children {
            for child in children.iter() {
                child.query_internal(range, results);
            }
        }
    }

    pub fn query_nearby(&self, center: &Position, radius: i32) -> Vec<Entity> {
        let range = Rect::new(
            center.x - radius,
            center.y - radius,
            radius * 2 + 1,
            radius * 2 + 1,
        );
        self.query(&range)
    }

    pub fn get_all_entities(&self) -> Vec<Entity> {
        let mut results = Vec::new();
        self.collect_all(&mut results);
        results
    }

    fn collect_all(&self, results: &mut Vec<Entity>) {
        results.extend_from_slice(&self.entities);
        if let Some(children) = &self.children {
            for child in children.iter() {
                child.collect_all(results);
            }
        }
    }

    pub fn rebuild_from_entities(&mut self, entities: &[Entity]) {
        self.clear();
        for entity in entities {
            self.insert(*entity);
        }
    }
}

pub fn create_quadtree_for_map(width: i32, height: i32) -> Quadtree {
    let boundary = Rect::new(0, 0, width, height);
    Quadtree::new(boundary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rect_contains() {
        let rect = Rect::new(0, 0, 10, 10);
        assert!(rect.contains(&Position::new(5, 5)));
        assert!(!rect.contains(&Position::new(10, 5)));
        assert!(!rect.contains(&Position::new(-1, 5)));
    }

    #[test]
    fn test_rect_intersects() {
        let r1 = Rect::new(0, 0, 10, 10);
        let r2 = Rect::new(5, 5, 10, 10);
        assert!(r1.intersects(&r2));

        let r3 = Rect::new(20, 20, 5, 5);
        assert!(!r1.intersects(&r3));
    }

    #[test]
    fn test_quadtree_insert_and_query() {
        let mut qt = create_quadtree_for_map(100, 100);

        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();
        let id3 = Uuid::new_v4();

        qt.insert(Entity::new(id1, Position::new(10, 10)));
        qt.insert(Entity::new(id2, Position::new(15, 15)));
        qt.insert(Entity::new(id3, Position::new(80, 80)));

        let range = Rect::new(0, 0, 30, 30);
        let results = qt.query(&range);

        assert_eq!(results.len(), 2);
        assert!(results.iter().any(|e| e.id == id1));
        assert!(results.iter().any(|e| e.id == id2));
    }

    #[test]
    fn test_quadtree_query_nearby() {
        let mut qt = create_quadtree_for_map(100, 100);

        let id1 = Uuid::new_v4();
        let id2 = Uuid::new_v4();

        qt.insert(Entity::new(id1, Position::new(10, 10)));
        qt.insert(Entity::new(id2, Position::new(20, 20)));

        let results = qt.query_nearby(&Position::new(10, 10), 5);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, id1);

        let results = qt.query_nearby(&Position::new(10, 10), 15);
        assert_eq!(results.len(), 2);
    }

    #[test]
    fn test_quadtree_subdivision() {
        let mut qt = create_quadtree_for_map(100, 100);

        for i in 0..20 {
            let id = Uuid::new_v4();
            qt.insert(Entity::new(id, Position::new(i, i)));
        }

        let results = qt.query(&Rect::new(0, 0, 100, 100));
        assert_eq!(results.len(), 20);
    }
}
