//! Visual script graph node definitions.

/// Pin type used for type-checking connections.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PinType {
    Flow,
    Number,
    String,
    Bool,
    Vec3,
    Entity,
    Any,
}

impl PinType {
    pub fn color(&self) -> egui::Color32 {
        match self {
            Self::Flow => egui::Color32::from_rgb(255, 255, 255),
            Self::Number => egui::Color32::from_rgb(100, 200, 100),
            Self::String => egui::Color32::from_rgb(200, 150, 50),
            Self::Bool => egui::Color32::from_rgb(200, 100, 100),
            Self::Vec3 => egui::Color32::from_rgb(100, 150, 220),
            Self::Entity => egui::Color32::from_rgb(200, 100, 200),
            Self::Any => egui::Color32::from_rgb(160, 160, 160),
        }
    }
}

/// Definition for a single input or output pin on a node.
pub struct PinDef {
    pub label: &'static str,
    pub pin_type: PinType,
}

/// A node tag used in the palette — lightweight handle for menu building.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct NodeTag {
    pub label: &'static str,
    pub kind: NodeKindId,
}

impl NodeTag {
    pub fn title(&self) -> &'static str {
        self.label
    }

    pub fn to_kind(&self) -> NodeKind {
        NodeKind::from_id(self.kind)
    }
}

/// Stable ID for node kinds (used for palette tags).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NodeKindId {
    OnInit,
    OnUpdate,
    Print,
    GetTranslation,
    SetTranslation,
    Add,
    Multiply,
    LiteralNumber,
    LiteralString,
    LiteralBool,
    Branch,
    Sequence,
    Comment,
}

/// The kind (type) of a script node, carrying its pin definitions.
#[derive(Clone)]
pub enum NodeKind {
    OnInit,
    OnUpdate,
    Print,
    GetTranslation,
    SetTranslation,
    Add,
    Multiply,
    LiteralNumber,
    LiteralString,
    LiteralBool,
    Branch,
    Sequence,
    Comment,
}

impl NodeKind {
    pub fn from_id(id: NodeKindId) -> Self {
        match id {
            NodeKindId::OnInit => Self::OnInit,
            NodeKindId::OnUpdate => Self::OnUpdate,
            NodeKindId::Print => Self::Print,
            NodeKindId::GetTranslation => Self::GetTranslation,
            NodeKindId::SetTranslation => Self::SetTranslation,
            NodeKindId::Add => Self::Add,
            NodeKindId::Multiply => Self::Multiply,
            NodeKindId::LiteralNumber => Self::LiteralNumber,
            NodeKindId::LiteralString => Self::LiteralString,
            NodeKindId::LiteralBool => Self::LiteralBool,
            NodeKindId::Branch => Self::Branch,
            NodeKindId::Sequence => Self::Sequence,
            NodeKindId::Comment => Self::Comment,
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::OnInit => "On Init",
            Self::OnUpdate => "On Update",
            Self::Print => "Print",
            Self::GetTranslation => "Get Translation",
            Self::SetTranslation => "Set Translation",
            Self::Add => "Add",
            Self::Multiply => "Multiply",
            Self::LiteralNumber => "Number",
            Self::LiteralString => "String",
            Self::LiteralBool => "Bool",
            Self::Branch => "Branch",
            Self::Sequence => "Sequence",
            Self::Comment => "Comment",
        }
    }

    pub fn header_color(&self) -> egui::Color32 {
        match self {
            Self::OnInit | Self::OnUpdate => egui::Color32::from_rgb(80, 120, 200),
            Self::Print => egui::Color32::from_rgb(80, 160, 100),
            Self::GetTranslation | Self::SetTranslation => egui::Color32::from_rgb(100, 80, 180),
            Self::Add | Self::Multiply => egui::Color32::from_rgb(60, 140, 140),
            Self::LiteralNumber => egui::Color32::from_rgb(100, 180, 80),
            Self::LiteralString => egui::Color32::from_rgb(180, 140, 50),
            Self::LiteralBool => egui::Color32::from_rgb(180, 80, 80),
            Self::Branch => egui::Color32::from_rgb(160, 100, 60),
            Self::Sequence => egui::Color32::from_rgb(60, 100, 160),
            Self::Comment => egui::Color32::from_rgb(80, 80, 80),
        }
    }

    pub fn inputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit | Self::OnUpdate => vec![],
            Self::Print => vec![
                PinDef { label: "exec", pin_type: PinType::Flow },
                PinDef { label: "value", pin_type: PinType::Any },
            ],
            Self::SetTranslation => vec![
                PinDef { label: "exec", pin_type: PinType::Flow },
                PinDef { label: "entity", pin_type: PinType::Entity },
                PinDef { label: "position", pin_type: PinType::Vec3 },
            ],
            Self::GetTranslation => vec![
                PinDef { label: "entity", pin_type: PinType::Entity },
            ],
            Self::Add | Self::Multiply => vec![
                PinDef { label: "a", pin_type: PinType::Number },
                PinDef { label: "b", pin_type: PinType::Number },
            ],
            Self::Branch => vec![
                PinDef { label: "exec", pin_type: PinType::Flow },
                PinDef { label: "condition", pin_type: PinType::Bool },
            ],
            Self::Sequence => vec![
                PinDef { label: "exec", pin_type: PinType::Flow },
            ],
            Self::LiteralNumber | Self::LiteralString | Self::LiteralBool | Self::Comment => vec![],
        }
    }

    pub fn outputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit => vec![
                PinDef { label: "exec", pin_type: PinType::Flow },
                PinDef { label: "id", pin_type: PinType::Entity },
            ],
            Self::OnUpdate => vec![
                PinDef { label: "exec", pin_type: PinType::Flow },
                PinDef { label: "id", pin_type: PinType::Entity },
                PinDef { label: "dt", pin_type: PinType::Number },
            ],
            Self::Print | Self::SetTranslation => vec![
                PinDef { label: "exec", pin_type: PinType::Flow },
            ],
            Self::GetTranslation => vec![
                PinDef { label: "position", pin_type: PinType::Vec3 },
            ],
            Self::Add | Self::Multiply => vec![
                PinDef { label: "result", pin_type: PinType::Number },
            ],
            Self::LiteralNumber => vec![
                PinDef { label: "value", pin_type: PinType::Number },
            ],
            Self::LiteralString => vec![
                PinDef { label: "value", pin_type: PinType::String },
            ],
            Self::LiteralBool => vec![
                PinDef { label: "value", pin_type: PinType::Bool },
            ],
            Self::Branch => vec![
                PinDef { label: "true", pin_type: PinType::Flow },
                PinDef { label: "false", pin_type: PinType::Flow },
            ],
            Self::Sequence => vec![
                PinDef { label: "1", pin_type: PinType::Flow },
                PinDef { label: "2", pin_type: PinType::Flow },
            ],
            Self::Comment => vec![],
        }
    }

    /// Number of editable literal parameters on this node.
    pub fn param_count(&self) -> usize {
        match self {
            Self::LiteralNumber | Self::LiteralString | Self::LiteralBool | Self::Comment => 1,
            _ => 0,
        }
    }

    /// Label for the i-th literal parameter.
    pub fn param_label(&self, _i: usize) -> &'static str {
        match self {
            Self::LiteralNumber => "value",
            Self::LiteralString => "text",
            Self::LiteralBool => "value",
            Self::Comment => "comment",
            _ => "param",
        }
    }

    /// Returns the palette categories and the tags within each.
    pub fn palette_entries() -> &'static [(&'static str, &'static [NodeTag])] {
        static EVENTS: &[NodeTag] = &[
            NodeTag { label: "On Init", kind: NodeKindId::OnInit },
            NodeTag { label: "On Update", kind: NodeKindId::OnUpdate },
        ];
        static ACTIONS: &[NodeTag] = &[
            NodeTag { label: "Print", kind: NodeKindId::Print },
            NodeTag { label: "Set Translation", kind: NodeKindId::SetTranslation },
        ];
        static VALUES: &[NodeTag] = &[
            NodeTag { label: "Get Translation", kind: NodeKindId::GetTranslation },
            NodeTag { label: "Number", kind: NodeKindId::LiteralNumber },
            NodeTag { label: "String", kind: NodeKindId::LiteralString },
            NodeTag { label: "Bool", kind: NodeKindId::LiteralBool },
        ];
        static MATH: &[NodeTag] = &[
            NodeTag { label: "Add", kind: NodeKindId::Add },
            NodeTag { label: "Multiply", kind: NodeKindId::Multiply },
        ];
        static FLOW: &[NodeTag] = &[
            NodeTag { label: "Branch", kind: NodeKindId::Branch },
            NodeTag { label: "Sequence", kind: NodeKindId::Sequence },
        ];
        static MISC: &[NodeTag] = &[
            NodeTag { label: "Comment", kind: NodeKindId::Comment },
        ];
        static ENTRIES: &[(&str, &[NodeTag])] = &[
            ("Events", EVENTS),
            ("Actions", ACTIONS),
            ("Values", VALUES),
            ("Math", MATH),
            ("Flow", FLOW),
            ("Misc", MISC),
        ];
        ENTRIES
    }
}

// ---------------------------------------------------------------------------
// Graph types
// ---------------------------------------------------------------------------

/// A single node in the visual script graph.
pub struct ScriptNode {
    pub id: usize,
    pub kind: NodeKind,
    /// Canvas-space position (before pan/zoom).
    pub pos: egui::Pos2,
    pub selected: bool,
    /// Literal parameter values indexed by `kind.param_count()`.
    pub params: Vec<String>,
}

impl ScriptNode {
    const WIDTH: f32 = 180.0;
    const PIN_SPACING: f32 = 22.0;
    const HEADER_H: f32 = 28.0;

    fn body_height(&self) -> f32 {
        let pin_rows = self.kind.inputs().len().max(self.kind.outputs().len()) as f32;
        let param_rows = self.kind.param_count() as f32;
        Self::HEADER_H + pin_rows * Self::PIN_SPACING + param_rows * 26.0 + 8.0
    }

    /// Screen-space rect for the node given canvas `origin` and `pan`.
    pub fn screen_rect(&self, origin: egui::Pos2, pan: egui::Vec2) -> egui::Rect {
        let tl = egui::pos2(
            origin.x + self.pos.x + pan.x,
            origin.y + self.pos.y + pan.y,
        );
        egui::Rect::from_min_size(tl, egui::vec2(Self::WIDTH, self.body_height()))
    }

    /// Screen-space position of the i-th input pin.
    pub fn input_pin_screen_pos(&self, i: usize, origin: egui::Pos2, pan: egui::Vec2) -> egui::Pos2 {
        let r = self.screen_rect(origin, pan);
        egui::pos2(r.left(), r.top() + Self::HEADER_H + i as f32 * Self::PIN_SPACING + 11.0)
    }

    /// Screen-space position of the i-th output pin.
    pub fn output_pin_screen_pos(&self, i: usize, origin: egui::Pos2, pan: egui::Vec2) -> egui::Pos2 {
        let r = self.screen_rect(origin, pan);
        egui::pos2(r.right(), r.top() + Self::HEADER_H + i as f32 * Self::PIN_SPACING + 11.0)
    }
}

/// A wire connection between two nodes.
pub struct Connection {
    pub from_node: usize,
    pub from_pin: usize,
    pub to_node: usize,
    pub to_pin: usize,
}

/// The complete visual script graph (nodes + connections).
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
            next_id: 0,
        }
    }

    /// Add a node of the given kind at canvas position `pos`. Returns the node's id.
    pub fn add_node(&mut self, kind: NodeKind, pos: egui::Pos2) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(ScriptNode {
            id,
            kind,
            pos,
            selected: false,
            params: Vec::new(),
        });
        id
    }

    /// Remove the node with the given id and its associated connections.
    pub fn remove_node(&mut self, id: usize) {
        self.nodes.retain(|n| n.id != id);
        self.connections
            .retain(|c| c.from_node != id && c.to_node != id);
    }

    /// Add a connection between two pins.
    pub fn add_connection(&mut self, connection: Connection) {
        // Remove any existing connection to the same input pin (only one wire in per input).
        self.connections.retain(|c| {
            !(c.to_node == connection.to_node && c.to_pin == connection.to_pin)
        });
        self.connections.push(connection);
    }
}

impl Default for ScriptGraph {
    fn default() -> Self {
        Self::new()
    }
}
