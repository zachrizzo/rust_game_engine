//! Node graph data structures for visual script editing.

// ── Pin types ─────────────────────────────────────────────────────────────────

/// The data type flowing through a connection pin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinType {
    Flow,
    Number,
    StringVal,
    Bool,
    Any,
}

impl PinType {
    pub fn color(&self) -> egui::Color32 {
        match self {
            Self::Flow => egui::Color32::WHITE,
            Self::Number => egui::Color32::from_rgb(90, 180, 90),
            Self::StringVal => egui::Color32::from_rgb(220, 180, 50),
            Self::Bool => egui::Color32::from_rgb(220, 80, 80),
            Self::Any => egui::Color32::from_gray(150),
        }
    }
}

/// Definition of a single input or output pin on a node.
#[derive(Debug, Clone, Copy)]
pub struct PinDef {
    pub label: &'static str,
    pub pin_type: PinType,
}

// ── Node kind ─────────────────────────────────────────────────────────────────

/// A tag used in the node palette. Currently identical to `NodeKind` since
/// each palette entry maps 1:1 to a kind.
pub type NodeKindTag = NodeKind;

/// All supported node kinds in the visual script editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NodeKind {
    // Events
    OnInit,
    OnUpdate,
    // Variables
    GetVar,
    SetVar,
    // Math
    Add,
    Subtract,
    Multiply,
    Divide,
    // Logic
    If,
    // Utilities
    Print,
    Return,
}

static EVENTS: &[NodeKind] = &[NodeKind::OnInit, NodeKind::OnUpdate];
static VARS: &[NodeKind] = &[NodeKind::GetVar, NodeKind::SetVar];
static MATH: &[NodeKind] = &[
    NodeKind::Add,
    NodeKind::Subtract,
    NodeKind::Multiply,
    NodeKind::Divide,
];
static LOGIC: &[NodeKind] = &[NodeKind::If];
static UTILS: &[NodeKind] = &[NodeKind::Print, NodeKind::Return];

static PALETTE: &[(&str, &[NodeKind])] = &[
    ("Events", EVENTS),
    ("Variables", VARS),
    ("Math", MATH),
    ("Logic", LOGIC),
    ("Utilities", UTILS),
];

impl NodeKind {
    /// Returns palette entries grouped by category.
    pub fn palette_entries() -> &'static [(&'static str, &'static [NodeKind])] {
        PALETTE
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::OnInit => "On Init",
            Self::OnUpdate => "On Update",
            Self::GetVar => "Get Variable",
            Self::SetVar => "Set Variable",
            Self::Add => "Add",
            Self::Subtract => "Subtract",
            Self::Multiply => "Multiply",
            Self::Divide => "Divide",
            Self::If => "If",
            Self::Print => "Print",
            Self::Return => "Return",
        }
    }

    /// `NodeKindTag::to_kind()` — returns a copy of self.
    pub fn to_kind(self) -> NodeKind {
        self
    }

    pub fn header_color(&self) -> egui::Color32 {
        match self {
            Self::OnInit | Self::OnUpdate => egui::Color32::from_rgb(120, 60, 160),
            Self::GetVar | Self::SetVar => egui::Color32::from_rgb(60, 100, 160),
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide => {
                egui::Color32::from_rgb(60, 130, 80)
            }
            Self::If => egui::Color32::from_rgb(160, 100, 40),
            Self::Print | Self::Return => egui::Color32::from_rgb(80, 80, 80),
        }
    }

    pub fn inputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit | Self::OnUpdate => vec![],
            Self::GetVar => vec![],
            Self::SetVar => vec![
                PinDef { label: "In", pin_type: PinType::Flow },
                PinDef { label: "Value", pin_type: PinType::Any },
            ],
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide => vec![
                PinDef { label: "A", pin_type: PinType::Number },
                PinDef { label: "B", pin_type: PinType::Number },
            ],
            Self::If => vec![
                PinDef { label: "In", pin_type: PinType::Flow },
                PinDef { label: "Cond", pin_type: PinType::Bool },
            ],
            Self::Print => vec![
                PinDef { label: "In", pin_type: PinType::Flow },
                PinDef { label: "Value", pin_type: PinType::Any },
            ],
            Self::Return => vec![
                PinDef { label: "In", pin_type: PinType::Flow },
                PinDef { label: "Value", pin_type: PinType::Any },
            ],
        }
    }

    pub fn outputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit => vec![
                PinDef { label: "id", pin_type: PinType::Any },
                PinDef { label: "Out", pin_type: PinType::Flow },
            ],
            Self::OnUpdate => vec![
                PinDef { label: "id", pin_type: PinType::Any },
                PinDef { label: "dt", pin_type: PinType::Number },
                PinDef { label: "Out", pin_type: PinType::Flow },
            ],
            Self::GetVar => vec![PinDef { label: "Value", pin_type: PinType::Any }],
            Self::SetVar => vec![PinDef { label: "Out", pin_type: PinType::Flow }],
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide => {
                vec![PinDef { label: "Result", pin_type: PinType::Number }]
            }
            Self::If => vec![
                PinDef { label: "True", pin_type: PinType::Flow },
                PinDef { label: "False", pin_type: PinType::Flow },
            ],
            Self::Print | Self::Return => vec![PinDef { label: "Out", pin_type: PinType::Flow }],
        }
    }

    pub fn param_count(&self) -> usize {
        match self {
            Self::GetVar | Self::SetVar => 1,
            _ => 0,
        }
    }

    pub fn param_label(&self, _idx: usize) -> &'static str {
        match self {
            Self::GetVar | Self::SetVar => "name",
            _ => "",
        }
    }
}

// ── Graph node ────────────────────────────────────────────────────────────────

const NODE_WIDTH: f32 = 140.0;
const NODE_ROW_HEIGHT: f32 = 22.0;
const NODE_HEADER_HEIGHT: f32 = 28.0;

/// A single node in the script graph.
pub struct ScriptNode {
    pub id: usize,
    pub kind: NodeKind,
    pub pos: egui::Pos2,
    pub selected: bool,
    pub params: Vec<String>,
}

impl ScriptNode {
    pub fn new(id: usize, kind: NodeKind, pos: egui::Pos2) -> Self {
        Self {
            id,
            kind,
            pos,
            selected: false,
            params: Vec::new(),
        }
    }

    pub fn screen_rect(&self, origin: egui::Pos2, pan: egui::Vec2) -> egui::Rect {
        let inputs = self.kind.inputs();
        let outputs = self.kind.outputs();
        let pin_rows = inputs.len().max(outputs.len());
        let params = self.kind.param_count();
        let height = NODE_HEADER_HEIGHT
            + pin_rows as f32 * NODE_ROW_HEIGHT
            + params as f32 * 26.0
            + 4.0;
        let min = egui::pos2(
            origin.x + self.pos.x + pan.x,
            origin.y + self.pos.y + pan.y,
        );
        egui::Rect::from_min_size(min, egui::vec2(NODE_WIDTH, height))
    }

    pub fn input_pin_screen_pos(
        &self,
        i: usize,
        origin: egui::Pos2,
        pan: egui::Vec2,
    ) -> egui::Pos2 {
        let rect = self.screen_rect(origin, pan);
        egui::pos2(
            rect.left(),
            rect.top() + NODE_HEADER_HEIGHT + (i as f32 + 0.5) * NODE_ROW_HEIGHT,
        )
    }

    pub fn output_pin_screen_pos(
        &self,
        i: usize,
        origin: egui::Pos2,
        pan: egui::Vec2,
    ) -> egui::Pos2 {
        let rect = self.screen_rect(origin, pan);
        egui::pos2(
            rect.right(),
            rect.top() + NODE_HEADER_HEIGHT + (i as f32 + 0.5) * NODE_ROW_HEIGHT,
        )
    }
}

// ── Connection ────────────────────────────────────────────────────────────────

/// A directed wire between two node pins.
#[derive(Debug, Clone, PartialEq)]
pub struct Connection {
    pub from_node: usize,
    pub from_pin: usize,
    pub to_node: usize,
    pub to_pin: usize,
}

// ── Script graph ──────────────────────────────────────────────────────────────

/// The complete visual script graph.
pub struct ScriptGraph {
    pub nodes: Vec<ScriptNode>,
    pub connections: Vec<Connection>,
    next_id: usize,
}

impl ScriptGraph {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            connections: Vec::new(),
            next_id: 1,
        }
    }

    /// Add a node at `pos` and return its id.
    pub fn add_node(&mut self, kind: NodeKind, pos: egui::Pos2) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(ScriptNode::new(id, kind, pos));
        id
    }

    /// Remove a node and all connections to/from it.
    pub fn remove_node(&mut self, id: usize) {
        self.nodes.retain(|n| n.id != id);
        self.connections
            .retain(|c| c.from_node != id && c.to_node != id);
    }

    /// Add a connection between two pins.
    pub fn add_connection(&mut self, conn: Connection) {
        // Remove any existing connection to the same input pin first.
        self.connections
            .retain(|c| !(c.to_node == conn.to_node && c.to_pin == conn.to_pin));
        self.connections.push(conn);
    }
}

impl Default for ScriptGraph {
    fn default() -> Self {
        Self::new()
    }
}
