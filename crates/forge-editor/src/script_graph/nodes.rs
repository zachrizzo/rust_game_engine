//! Node graph data types for the visual script editor.

// ── Pin types ─────────────────────────────────────────────────────────────────

/// The data type carried by a pin connection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinType {
    Flow,
    Float,
    Int,
    Bool,
    String,
    Entity,
    Vec3,
}

impl PinType {
    /// Visual color used to tint the pin circle.
    pub fn color(&self) -> egui::Color32 {
        match self {
            Self::Flow => egui::Color32::from_rgb(200, 200, 200),
            Self::Float => egui::Color32::from_rgb(100, 220, 100),
            Self::Int => egui::Color32::from_rgb(80, 160, 255),
            Self::Bool => egui::Color32::from_rgb(220, 80, 80),
            Self::String => egui::Color32::from_rgb(220, 180, 80),
            Self::Entity => egui::Color32::from_rgb(200, 100, 255),
            Self::Vec3 => egui::Color32::from_rgb(80, 220, 200),
        }
    }
}

/// Definition of a single input or output pin on a node.
#[derive(Clone, Debug)]
pub struct PinDef {
    pub label: &'static str,
    pub pin_type: PinType,
}

// ── Node kind tag (palette entry) ────────────────────────────────────────────

/// A lightweight tag that lives in the palette list.
/// `to_kind()` upgrades it to the full `NodeKind`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeKindTag {
    // Flow control
    OnInit,
    OnUpdate,
    If,
    Sequence,
    // Math
    Add,
    Subtract,
    Multiply,
    Divide,
    Negate,
    // Logic
    And,
    Or,
    Not,
    Compare,
    // Entity
    GetPosition,
    SetPosition,
    GetComponent,
    // Utility
    Print,
    DebugLog,
    Literal,
}

impl NodeKindTag {
    pub fn title(self) -> &'static str {
        match self {
            Self::OnInit => "On Init",
            Self::OnUpdate => "On Update",
            Self::If => "If",
            Self::Sequence => "Sequence",
            Self::Add => "Add",
            Self::Subtract => "Subtract",
            Self::Multiply => "Multiply",
            Self::Divide => "Divide",
            Self::Negate => "Negate",
            Self::And => "And",
            Self::Or => "Or",
            Self::Not => "Not",
            Self::Compare => "Compare",
            Self::GetPosition => "Get Position",
            Self::SetPosition => "Set Position",
            Self::GetComponent => "Get Component",
            Self::Print => "Print",
            Self::DebugLog => "Debug Log",
            Self::Literal => "Literal",
        }
    }

    pub fn to_kind(self) -> NodeKind {
        match self {
            Self::OnInit => NodeKind::OnInit,
            Self::OnUpdate => NodeKind::OnUpdate,
            Self::If => NodeKind::If,
            Self::Sequence => NodeKind::Sequence,
            Self::Add => NodeKind::Add,
            Self::Subtract => NodeKind::Subtract,
            Self::Multiply => NodeKind::Multiply,
            Self::Divide => NodeKind::Divide,
            Self::Negate => NodeKind::Negate,
            Self::And => NodeKind::And,
            Self::Or => NodeKind::Or,
            Self::Not => NodeKind::Not,
            Self::Compare => NodeKind::Compare,
            Self::GetPosition => NodeKind::GetPosition,
            Self::SetPosition => NodeKind::SetPosition,
            Self::GetComponent => NodeKind::GetComponent,
            Self::Print => NodeKind::Print,
            Self::DebugLog => NodeKind::DebugLog,
            Self::Literal => NodeKind::Literal(String::new()),
        }
    }
}

// ── Node kind ────────────────────────────────────────────────────────────────

/// The semantic type of a node.
#[derive(Clone, Debug)]
pub enum NodeKind {
    // Event nodes
    OnInit,
    OnUpdate,
    // Flow control
    If,
    Sequence,
    // Math
    Add,
    Subtract,
    Multiply,
    Divide,
    Negate,
    // Logic
    And,
    Or,
    Not,
    Compare,
    // Entity ops
    GetPosition,
    SetPosition,
    GetComponent,
    // Utility
    Print,
    DebugLog,
    Literal(String),
}

impl NodeKind {
    pub fn title(&self) -> &str {
        match self {
            Self::OnInit => "On Init",
            Self::OnUpdate => "On Update",
            Self::If => "If",
            Self::Sequence => "Sequence",
            Self::Add => "Add",
            Self::Subtract => "Subtract",
            Self::Multiply => "Multiply",
            Self::Divide => "Divide",
            Self::Negate => "Negate",
            Self::And => "And",
            Self::Or => "Or",
            Self::Not => "Not",
            Self::Compare => "Compare",
            Self::GetPosition => "Get Position",
            Self::SetPosition => "Set Position",
            Self::GetComponent => "Get Component",
            Self::Print => "Print",
            Self::DebugLog => "Debug Log",
            Self::Literal(_) => "Literal",
        }
    }

    pub fn header_color(&self) -> egui::Color32 {
        match self {
            Self::OnInit | Self::OnUpdate => egui::Color32::from_rgb(60, 120, 200),
            Self::If | Self::Sequence => egui::Color32::from_rgb(180, 80, 60),
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide | Self::Negate => {
                egui::Color32::from_rgb(60, 140, 80)
            }
            Self::And | Self::Or | Self::Not | Self::Compare => {
                egui::Color32::from_rgb(140, 80, 160)
            }
            Self::GetPosition | Self::SetPosition | Self::GetComponent => {
                egui::Color32::from_rgb(160, 120, 40)
            }
            Self::Print | Self::DebugLog => egui::Color32::from_rgb(80, 140, 160),
            Self::Literal(_) => egui::Color32::from_rgb(100, 100, 100),
        }
    }

    pub fn inputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit | Self::OnUpdate => vec![],
            Self::If => vec![
                PinDef { label: "Exec", pin_type: PinType::Flow },
                PinDef { label: "Cond", pin_type: PinType::Bool },
            ],
            Self::Sequence => vec![
                PinDef { label: "Exec", pin_type: PinType::Flow },
            ],
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide => vec![
                PinDef { label: "A", pin_type: PinType::Float },
                PinDef { label: "B", pin_type: PinType::Float },
            ],
            Self::Negate => vec![PinDef { label: "In", pin_type: PinType::Float }],
            Self::And | Self::Or => vec![
                PinDef { label: "A", pin_type: PinType::Bool },
                PinDef { label: "B", pin_type: PinType::Bool },
            ],
            Self::Not => vec![PinDef { label: "In", pin_type: PinType::Bool }],
            Self::Compare => vec![
                PinDef { label: "A", pin_type: PinType::Float },
                PinDef { label: "B", pin_type: PinType::Float },
            ],
            Self::GetPosition => vec![PinDef { label: "Entity", pin_type: PinType::Entity }],
            Self::SetPosition => vec![
                PinDef { label: "Exec", pin_type: PinType::Flow },
                PinDef { label: "Entity", pin_type: PinType::Entity },
                PinDef { label: "Position", pin_type: PinType::Vec3 },
            ],
            Self::GetComponent => vec![
                PinDef { label: "Entity", pin_type: PinType::Entity },
            ],
            Self::Print | Self::DebugLog => vec![
                PinDef { label: "Exec", pin_type: PinType::Flow },
                PinDef { label: "Value", pin_type: PinType::String },
            ],
            Self::Literal(_) => vec![],
        }
    }

    pub fn outputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit => vec![
                PinDef { label: "Exec", pin_type: PinType::Flow },
                PinDef { label: "id", pin_type: PinType::Entity },
            ],
            Self::OnUpdate => vec![
                PinDef { label: "Exec", pin_type: PinType::Flow },
                PinDef { label: "id", pin_type: PinType::Entity },
                PinDef { label: "dt", pin_type: PinType::Float },
            ],
            Self::If => vec![
                PinDef { label: "True", pin_type: PinType::Flow },
                PinDef { label: "False", pin_type: PinType::Flow },
            ],
            Self::Sequence => vec![
                PinDef { label: "Out 1", pin_type: PinType::Flow },
                PinDef { label: "Out 2", pin_type: PinType::Flow },
            ],
            Self::Add | Self::Subtract | Self::Multiply | Self::Divide | Self::Negate => {
                vec![PinDef { label: "Result", pin_type: PinType::Float }]
            }
            Self::And | Self::Or | Self::Not | Self::Compare => {
                vec![PinDef { label: "Result", pin_type: PinType::Bool }]
            }
            Self::GetPosition => vec![PinDef { label: "Position", pin_type: PinType::Vec3 }],
            Self::SetPosition | Self::Print | Self::DebugLog => {
                vec![PinDef { label: "Exec", pin_type: PinType::Flow }]
            }
            Self::GetComponent => vec![PinDef { label: "Component", pin_type: PinType::Entity }],
            Self::Literal(_) => vec![PinDef { label: "Value", pin_type: PinType::String }],
        }
    }

    /// Number of editable literal parameters on this node.
    pub fn param_count(&self) -> usize {
        match self {
            Self::Literal(_) => 1,
            Self::Compare => 1, // operator: "<", ">", "==", etc.
            _ => 0,
        }
    }

    /// Label for the i-th parameter row.
    pub fn param_label(&self, _i: usize) -> &str {
        match self {
            Self::Literal(_) => "value",
            Self::Compare => "op",
            _ => "",
        }
    }

    /// Palette layout: `&[(category, &[tag, ...])]`
    pub fn palette_entries() -> &'static [(&'static str, &'static [NodeKindTag])] {
        &[
            ("Events", &[NodeKindTag::OnInit, NodeKindTag::OnUpdate]),
            ("Flow", &[NodeKindTag::If, NodeKindTag::Sequence]),
            (
                "Math",
                &[
                    NodeKindTag::Add,
                    NodeKindTag::Subtract,
                    NodeKindTag::Multiply,
                    NodeKindTag::Divide,
                    NodeKindTag::Negate,
                ],
            ),
            (
                "Logic",
                &[
                    NodeKindTag::And,
                    NodeKindTag::Or,
                    NodeKindTag::Not,
                    NodeKindTag::Compare,
                ],
            ),
            (
                "Entity",
                &[
                    NodeKindTag::GetPosition,
                    NodeKindTag::SetPosition,
                    NodeKindTag::GetComponent,
                ],
            ),
            (
                "Utility",
                &[NodeKindTag::Print, NodeKindTag::DebugLog, NodeKindTag::Literal],
            ),
        ]
    }
}

// ── Connection ────────────────────────────────────────────────────────────────

/// A directed wire from one node's output pin to another's input pin.
#[derive(Clone, Debug)]
pub struct Connection {
    pub from_node: usize,
    pub from_pin: usize,
    pub to_node: usize,
    pub to_pin: usize,
}

// ── ScriptNode ────────────────────────────────────────────────────────────────

const NODE_WIDTH: f32 = 160.0;
const PIN_ROW_HEIGHT: f32 = 22.0;
const HEADER_HEIGHT: f32 = 28.0;
const PARAMS_ROW_HEIGHT: f32 = 26.0;

/// A single node in the graph canvas.
#[derive(Clone, Debug)]
pub struct ScriptNode {
    pub id: usize,
    pub kind: NodeKind,
    /// Canvas-space position (top-left corner).
    pub pos: egui::Vec2,
    /// Whether this node is currently selected.
    pub selected: bool,
    /// Literal parameter values (for nodes with `param_count > 0`).
    pub params: Vec<String>,
}

impl ScriptNode {
    pub fn new(id: usize, kind: NodeKind, pos: egui::Pos2) -> Self {
        Self {
            id,
            kind,
            pos: pos.to_vec2(),
            selected: false,
            params: Vec::new(),
        }
    }

    fn node_height(&self) -> f32 {
        let pin_rows = self.kind.inputs().len().max(self.kind.outputs().len()) as f32;
        let param_rows = self.kind.param_count() as f32;
        HEADER_HEIGHT + pin_rows * PIN_ROW_HEIGHT + param_rows * PARAMS_ROW_HEIGHT + 8.0
    }

    /// Screen-space rect for the node given canvas origin and pan offset.
    pub fn screen_rect(&self, origin: egui::Pos2, pan: egui::Vec2) -> egui::Rect {
        let tl = egui::pos2(
            origin.x + self.pos.x + pan.x,
            origin.y + self.pos.y + pan.y,
        );
        egui::Rect::from_min_size(tl, egui::vec2(NODE_WIDTH, self.node_height()))
    }

    /// Screen position of the i-th input pin circle.
    pub fn input_pin_screen_pos(&self, i: usize, origin: egui::Pos2, pan: egui::Vec2) -> egui::Pos2 {
        let rect = self.screen_rect(origin, pan);
        egui::pos2(rect.left(), rect.top() + HEADER_HEIGHT + i as f32 * PIN_ROW_HEIGHT + PIN_ROW_HEIGHT * 0.5)
    }

    /// Screen position of the i-th output pin circle.
    pub fn output_pin_screen_pos(&self, i: usize, origin: egui::Pos2, pan: egui::Vec2) -> egui::Pos2 {
        let rect = self.screen_rect(origin, pan);
        egui::pos2(rect.right(), rect.top() + HEADER_HEIGHT + i as f32 * PIN_ROW_HEIGHT + PIN_ROW_HEIGHT * 0.5)
    }
}

// ── ScriptGraph ───────────────────────────────────────────────────────────────

/// The full node graph for a single Rhai script file.
#[derive(Clone, Debug, Default)]
pub struct ScriptGraph {
    pub nodes: Vec<ScriptNode>,
    pub connections: Vec<Connection>,
    next_id: usize,
}

impl ScriptGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a node of the given kind at canvas position `pos`. Returns the node's ID.
    pub fn add_node(&mut self, kind: NodeKind, pos: egui::Pos2) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(ScriptNode::new(id, kind, pos));
        id
    }

    /// Remove the node with the given ID, and all connections referencing it.
    pub fn remove_node(&mut self, id: usize) {
        self.nodes.retain(|n| n.id != id);
        self.connections
            .retain(|c| c.from_node != id && c.to_node != id);
    }

    /// Add a connection, replacing any existing connection to the same input pin.
    pub fn add_connection(&mut self, conn: Connection) {
        // Remove existing connection to the same input pin (one driver at a time).
        self.connections
            .retain(|c| !(c.to_node == conn.to_node && c.to_pin == conn.to_pin));
        self.connections.push(conn);
    }
}
