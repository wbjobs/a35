use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::game::map::{GridMap, Position};
use crate::game::player::Player;
use crate::game::pathfinding::{find_path, find_flank_path, get_next_step};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeStatus {
    Success,
    Failure,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BehaviorType {
    Idle,
    Patrol,
    Chase,
    Flank,
    Investigate,
    Alert,
}

impl BehaviorType {
    pub fn description(&self) -> &'static str {
        match self {
            BehaviorType::Idle => "原地待命",
            BehaviorType::Patrol => "巡逻中",
            BehaviorType::Chase => "正面追击",
            BehaviorType::Flank => "战术包抄",
            BehaviorType::Investigate => "调查可疑点",
            BehaviorType::Alert => "警戒状态",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehaviorContext {
    pub npc_id: Uuid,
    pub npc_position: Position,
    pub map: GridMap,
    pub players: Vec<Player>,
    pub nearby_npcs: Vec<(Uuid, Position)>,
    pub target_player: Option<Uuid>,
    pub current_path: Vec<Position>,
    pub flank_partner: Option<Uuid>,
    pub is_flanker: bool,
}

impl BehaviorContext {
    pub fn new(npc_id: Uuid, npc_position: Position, map: GridMap) -> Self {
        Self {
            npc_id,
            npc_position,
            map,
            players: Vec::new(),
            nearby_npcs: Vec::new(),
            target_player: None,
            current_path: Vec::new(),
            flank_partner: None,
            is_flanker: false,
        }
    }

    pub fn find_closest_player(&self) -> Option<&Player> {
        self.players
            .iter()
            .filter(|p| p.is_alive)
            .min_by(|a, b| {
                a.position
                    .distance_to(&self.npc_position)
                    .partial_cmp(&b.position.distance_to(&self.npc_position))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    }

    pub fn has_nearby_allies(&self, count: usize) -> bool {
        self.nearby_npcs
            .iter()
            .filter(|(id, _)| *id != self.npc_id)
            .count()
            >= count
    }

    pub fn get_ally_position(&self, ally_id: Uuid) -> Option<Position> {
        self.nearby_npcs
            .iter()
            .find(|(id, _)| *id == ally_id)
            .map(|(_, pos)| *pos)
    }
}

pub trait BehaviorNode: Send + Sync {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus;
    fn get_type(&self) -> BehaviorType;
    fn reset(&mut self) {}
}

pub struct Selector {
    children: Vec<Box<dyn BehaviorNode + Send + Sync>>,
    current_index: usize,
}

impl Selector {
    pub fn new(children: Vec<Box<dyn BehaviorNode + Send + Sync>>) -> Self {
        Self {
            children,
            current_index: 0,
        }
    }
}

impl BehaviorNode for Selector {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        while self.current_index < self.children.len() {
            let status = self.children[self.current_index].tick(context);
            match status {
                NodeStatus::Success => {
                    self.current_index = 0;
                    return NodeStatus::Success;
                }
                NodeStatus::Running => {
                    return NodeStatus::Running;
                }
                NodeStatus::Failure => {
                    self.current_index += 1;
                }
            }
        }
        self.current_index = 0;
        NodeStatus::Failure
    }

    fn get_type(&self) -> BehaviorType {
        self.children
            .get(self.current_index)
            .map(|c| c.get_type())
            .unwrap_or(BehaviorType::Idle)
    }

    fn reset(&mut self) {
        self.current_index = 0;
        for child in &mut self.children {
            child.reset();
        }
    }
}

pub struct Sequence {
    children: Vec<Box<dyn BehaviorNode + Send + Sync>>,
    current_index: usize,
}

impl Sequence {
    pub fn new(children: Vec<Box<dyn BehaviorNode + Send + Sync>>) -> Self {
        Self {
            children,
            current_index: 0,
        }
    }
}

impl BehaviorNode for Sequence {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        while self.current_index < self.children.len() {
            let status = self.children[self.current_index].tick(context);
            match status {
                NodeStatus::Success => {
                    self.current_index += 1;
                }
                NodeStatus::Running => {
                    return NodeStatus::Running;
                }
                NodeStatus::Failure => {
                    self.current_index = 0;
                    return NodeStatus::Failure;
                }
            }
        }
        self.current_index = 0;
        NodeStatus::Success
    }

    fn get_type(&self) -> BehaviorType {
        self.children
            .get(self.current_index)
            .map(|c| c.get_type())
            .unwrap_or(BehaviorType::Idle)
    }

    fn reset(&mut self) {
        self.current_index = 0;
        for child in &mut self.children {
            child.reset();
        }
    }
}

pub struct Inverter {
    child: Box<dyn BehaviorNode + Send + Sync>,
}

impl Inverter {
    pub fn new(child: Box<dyn BehaviorNode + Send + Sync>) -> Self {
        Self { child }
    }
}

impl BehaviorNode for Inverter {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        match self.child.tick(context) {
            NodeStatus::Success => NodeStatus::Failure,
            NodeStatus::Failure => NodeStatus::Success,
            NodeStatus::Running => NodeStatus::Running,
        }
    }

    fn get_type(&self) -> BehaviorType {
        self.child.get_type()
    }

    fn reset(&mut self) {
        self.child.reset();
    }
}

pub struct Repeater {
    child: Box<dyn BehaviorNode + Send + Sync>,
    max_loops: Option<usize>,
    current_loop: usize,
}

impl Repeater {
    pub fn new(child: Box<dyn BehaviorNode + Send + Sync>, max_loops: Option<usize>) -> Self {
        Self {
            child,
            max_loops,
            current_loop: 0,
        }
    }
}

impl BehaviorNode for Repeater {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        let status = self.child.tick(context);
        match status {
            NodeStatus::Success | NodeStatus::Failure => {
                self.current_loop += 1;
                if let Some(max) = self.max_loops {
                    if self.current_loop >= max {
                        self.current_loop = 0;
                        return NodeStatus::Success;
                    }
                }
                self.child.reset();
                NodeStatus::Running
            }
            NodeStatus::Running => NodeStatus::Running,
        }
    }

    fn get_type(&self) -> BehaviorType {
        self.child.get_type()
    }

    fn reset(&mut self) {
        self.current_loop = 0;
        self.child.reset();
    }
}

pub struct ConditionNode<F>
where
    F: Fn(&BehaviorContext) -> bool + Send + Sync,
{
    condition: F,
    #[allow(dead_code)]
    name: String,
}

impl<F> ConditionNode<F>
where
    F: Fn(&BehaviorContext) -> bool + Send + Sync,
{
    pub fn new(condition: F, name: &str) -> Self {
        Self {
            condition,
            name: name.to_string(),
        }
    }
}

impl<F> BehaviorNode for ConditionNode<F>
where
    F: Fn(&BehaviorContext) -> bool + Send + Sync,
{
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        if (self.condition)(context) {
            NodeStatus::Success
        } else {
            NodeStatus::Failure
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Idle
    }
}

pub struct HasTargetCondition;

impl HasTargetCondition {
    pub fn new() -> Box<Self> {
        Box::new(Self)
    }
}

impl BehaviorNode for HasTargetCondition {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        if context.target_player.is_some() {
            NodeStatus::Success
        } else {
            NodeStatus::Failure
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Idle
    }
}

pub struct HasAlliesNearbyCondition {
    required_count: usize,
}

impl HasAlliesNearbyCondition {
    pub fn new(required_count: usize) -> Box<Self> {
        Box::new(Self { required_count })
    }
}

impl BehaviorNode for HasAlliesNearbyCondition {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        if context.has_nearby_allies(self.required_count) {
            NodeStatus::Success
        } else {
            NodeStatus::Failure
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Idle
    }
}

pub struct AssignFlankRoleAction {
    assigned: bool,
}

impl AssignFlankRoleAction {
    pub fn new() -> Box<Self> {
        Box::new(Self { assigned: false })
    }
}

impl BehaviorNode for AssignFlankRoleAction {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        if self.assigned {
            return NodeStatus::Success;
        }

        if let Some(target_id) = context.target_player {
            let player = context
                .players
                .iter()
                .find(|p| p.id == target_id && p.is_alive);

            if let Some(player) = player {
                let other_npc = context
                    .nearby_npcs
                    .iter()
                    .filter(|(id, _)| *id != context.npc_id)
                    .min_by(|a, b| {
                        a.1.distance_to(&player.position)
                            .partial_cmp(&b.1.distance_to(&player.position))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });

                if let Some((ally_id, ally_pos)) = other_npc {
                    let my_distance = context.npc_position.distance_to(&player.position);
                    let ally_distance = ally_pos.distance_to(&player.position);

                    context.is_flanker = my_distance > ally_distance;
                    context.flank_partner = Some(*ally_id);
                    self.assigned = true;
                    return NodeStatus::Success;
                }
            }
        }

        NodeStatus::Failure
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Idle
    }

    fn reset(&mut self) {
        self.assigned = false;
    }
}

pub struct IsFlankerCondition;

impl IsFlankerCondition {
    pub fn new() -> Box<Self> {
        Box::new(Self)
    }
}

impl BehaviorNode for IsFlankerCondition {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        if context.is_flanker {
            NodeStatus::Success
        } else {
            NodeStatus::Failure
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Idle
    }
}

pub struct MoveToTargetAction {
    target: Option<Position>,
    path: Vec<Position>,
    need_repath: bool,
}

impl MoveToTargetAction {
    pub fn new() -> Box<Self> {
        Box::new(Self {
            target: None,
            path: Vec::new(),
            need_repath: true,
        })
    }

    pub fn set_target(&mut self, target: Position) {
        self.target = Some(target);
        self.need_repath = true;
    }
}

impl BehaviorNode for MoveToTargetAction {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        let target = match self.target {
            Some(t) => t,
            None => return NodeStatus::Failure,
        };

        if context.npc_position == target {
            return NodeStatus::Success;
        }

        if self.need_repath || self.path.is_empty() {
            if let Some(path) = find_path(&context.map, &context.npc_position, &target) {
                self.path = path;
                self.need_repath = false;
            } else {
                return NodeStatus::Failure;
            }
        }

        context.current_path = self.path.clone();

        if let Some(next_step) = get_next_step(&self.path, &context.npc_position) {
            context.npc_position = next_step;
            NodeStatus::Running
        } else {
            NodeStatus::Success
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Patrol
    }

    fn reset(&mut self) {
        self.target = None;
        self.path.clear();
        self.need_repath = true;
    }
}

pub struct ChaseAction {
    path: Vec<Position>,
    last_player_pos: Option<Position>,
}

impl ChaseAction {
    pub fn new() -> Box<Self> {
        Box::new(Self {
            path: Vec::new(),
            last_player_pos: None,
        })
    }
}

impl BehaviorNode for ChaseAction {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        let target_id = match context.target_player {
            Some(id) => id,
            None => return NodeStatus::Failure,
        };

        let player = match context
            .players
            .iter()
            .find(|p| p.id == target_id && p.is_alive)
        {
            Some(p) => p,
            None => return NodeStatus::Failure,
        };

        let need_repath = self
            .last_player_pos
            .map(|pos| pos != player.position)
            .unwrap_or(true)
            || self.path.is_empty();

        if need_repath {
            if let Some(path) = find_path(&context.map, &context.npc_position, &player.position) {
                self.path = path;
                self.last_player_pos = Some(player.position);
            } else {
                return NodeStatus::Failure;
            }
        }

        context.current_path = self.path.clone();

        if let Some(next_step) = get_next_step(&self.path, &context.npc_position) {
            context.npc_position = next_step;
            NodeStatus::Running
        } else {
            NodeStatus::Success
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Chase
    }

    fn reset(&mut self) {
        self.path.clear();
        self.last_player_pos = None;
    }
}

pub struct FlankAction {
    path: Vec<Position>,
    flank_target: Option<Position>,
}

impl FlankAction {
    pub fn new() -> Box<Self> {
        Box::new(Self {
            path: Vec::new(),
            flank_target: None,
        })
    }
}

impl BehaviorNode for FlankAction {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        let target_id = match context.target_player {
            Some(id) => id,
            None => return NodeStatus::Failure,
        };

        let player = match context
            .players
            .iter()
            .find(|p| p.id == target_id && p.is_alive)
        {
            Some(p) => p,
            None => return NodeStatus::Failure,
        };

        let ally_pos = match context.flank_partner.and_then(|id| context.get_ally_position(id)) {
            Some(pos) => pos,
            None => return NodeStatus::Failure,
        };

        let need_repath = self.flank_target.is_none()
            || self.path.is_empty()
            || self.flank_target.map(|t| t.distance_to(&player.position) > 3.0).unwrap_or(true);

        if need_repath {
            if let Some(path) = find_flank_path(
                &context.map,
                &context.npc_position,
                &player.position,
                &ally_pos,
            ) {
                self.flank_target = path.last().copied();
                self.path = path;
            } else {
                return NodeStatus::Failure;
            }
        }

        context.current_path = self.path.clone();

        if let Some(next_step) = get_next_step(&self.path, &context.npc_position) {
            context.npc_position = next_step;
            NodeStatus::Running
        } else {
            NodeStatus::Success
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Flank
    }

    fn reset(&mut self) {
        self.path.clear();
        self.flank_target = None;
    }
}

pub struct PatrolAction {
    waypoints: Vec<Position>,
    current_waypoint: usize,
    path: Vec<Position>,
    looping: bool,
}

impl PatrolAction {
    pub fn new(waypoints: Vec<Position>, looping: bool) -> Box<Self> {
        Box::new(Self {
            waypoints,
            current_waypoint: 0,
            path: Vec::new(),
            looping,
        })
    }
}

impl BehaviorNode for PatrolAction {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        if self.waypoints.is_empty() {
            return NodeStatus::Failure;
        }

        let target = self.waypoints[self.current_waypoint];

        if context.npc_position == target {
            self.current_waypoint += 1;
            if self.current_waypoint >= self.waypoints.len() {
                if self.looping {
                    self.current_waypoint = 0;
                } else {
                    return NodeStatus::Success;
                }
            }
            self.path.clear();
        }

        if self.path.is_empty() {
            if let Some(path) = find_path(&context.map, &context.npc_position, &target) {
                self.path = path;
            } else {
                return NodeStatus::Failure;
            }
        }

        context.current_path = self.path.clone();

        if let Some(next_step) = get_next_step(&self.path, &context.npc_position) {
            context.npc_position = next_step;
            NodeStatus::Running
        } else {
            self.current_waypoint += 1;
            if self.current_waypoint >= self.waypoints.len() {
                if self.looping {
                    self.current_waypoint = 0;
                } else {
                    return NodeStatus::Success;
                }
            }
            self.path.clear();
            NodeStatus::Running
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Patrol
    }

    fn reset(&mut self) {
        self.current_waypoint = 0;
        self.path.clear();
    }
}

pub struct InvestigateAction {
    target: Option<Position>,
    path: Vec<Position>,
}

impl InvestigateAction {
    pub fn new() -> Box<Self> {
        Box::new(Self {
            target: None,
            path: Vec::new(),
        })
    }

    pub fn set_target(&mut self, target: Position) {
        self.target = Some(target);
    }
}

impl BehaviorNode for InvestigateAction {
    fn tick(&mut self, context: &mut BehaviorContext) -> NodeStatus {
        let target = match self.target {
            Some(t) => t,
            None => return NodeStatus::Failure,
        };

        if context.npc_position == target {
            return NodeStatus::Success;
        }

        if self.path.is_empty() {
            if let Some(path) = find_path(&context.map, &context.npc_position, &target) {
                self.path = path;
            } else {
                return NodeStatus::Failure;
            }
        }

        context.current_path = self.path.clone();

        if let Some(next_step) = get_next_step(&self.path, &context.npc_position) {
            context.npc_position = next_step;
            NodeStatus::Running
        } else {
            NodeStatus::Success
        }
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Investigate
    }

    fn reset(&mut self) {
        self.target = None;
        self.path.clear();
    }
}

pub struct IdleAction;

impl IdleAction {
    pub fn new() -> Box<Self> {
        Box::new(Self)
    }
}

impl BehaviorNode for IdleAction {
    fn tick(&mut self, _context: &mut BehaviorContext) -> NodeStatus {
        NodeStatus::Running
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Idle
    }
}

pub struct AlertAction;

impl AlertAction {
    pub fn new() -> Box<Self> {
        Box::new(Self)
    }
}

impl BehaviorNode for AlertAction {
    fn tick(&mut self, _context: &mut BehaviorContext) -> NodeStatus {
        NodeStatus::Running
    }

    fn get_type(&self) -> BehaviorType {
        BehaviorType::Alert
    }
}

pub fn create_combat_behavior_tree() -> Box<dyn BehaviorNode + Send + Sync> {
    let tree = Selector::new(vec![
        Box::new(Sequence::new(vec![
            HasAlliesNearbyCondition::new(1),
            AssignFlankRoleAction::new(),
            Box::new(Selector::new(vec![
                Box::new(Sequence::new(vec![
                    IsFlankerCondition::new(),
                    FlankAction::new(),
                ])),
                ChaseAction::new(),
            ])),
        ])),
        ChaseAction::new(),
    ]);

    Box::new(tree)
}

pub fn create_patrol_behavior_tree(waypoints: Vec<Position>) -> Box<dyn BehaviorNode + Send + Sync> {
    PatrolAction::new(waypoints, true)
}

pub fn create_full_behavior_tree(waypoints: Vec<Position>) -> Box<dyn BehaviorNode + Send + Sync> {
    let root = Selector::new(vec![
        Box::new(Sequence::new(vec![
            HasTargetCondition::new(),
            create_combat_behavior_tree(),
        ])),
        create_patrol_behavior_tree(waypoints),
        IdleAction::new(),
    ]);

    Box::new(root)
}
