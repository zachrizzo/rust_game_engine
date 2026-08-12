//! Graph data model for the visual script editor.

/// Type of a pin — controls its color in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinType {
    Exec,
    Float,
    Int,
    Bool,
    String,
    Vec3,
    Entity,
    Any,
}

impl PinType {
    /// Return the display color for this pin type.
    pub fn color(&self) -> egui::Color32 {
        match self {
            PinType::Exec => egui::Color32::from_rgb(200, 200, 200),
            PinType::Float => egui::Color32::from_rgb(100, 200, 100),
            PinType::Int => egui::Color32::from_rgb(80, 160, 240),
            PinType::Bool => egui::Color32::from_rgb(220, 80, 80),
            PinType::String => egui::Color32::from_rgb(220, 180, 60),
            PinType::Vec3 => egui::Color32::from_rgb(180, 100, 220),
            PinType::Entity => egui::Color32::from_rgb(80, 220, 200),
            PinType::Any => egui::Color32::from_gray(160),
        }
    }
}

/// A single input or output pin on a node.
#[derive(Debug, Clone)]
pub struct PinDef {
    pub label: &'static str,
    pub pin_type: PinType,
}

impl PinDef {
    pub const fn new(label: &'static str, pin_type: PinType) -> Self {
        Self { label, pin_type }
    }
}

/// Tag used in the node palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeTag {
    pub title: &'static str,
    kind: NodeKindTag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeKindTag {
    OnInit,
    OnUpdate,
    PrintLog,
    GetProperty,
    SetProperty,
    IfBranch,
    AddFloat,
    MulFloat,
    FloatLiteral,
    IntLiteral,
    StringLiteral,
    BoolLiteral,
    GetEntity,
    MoveEntity,
    RotateEntity,
}

impl NodeTag {
    pub fn title(&self) -> &'static str {
        self.title
    }

    pub fn to_kind(&self) -> NodeKind {
        match self.kind {
            NodeKindTag::OnInit => NodeKind::OnInit,
            NodeKindTag::OnUpdate => NodeKind::OnUpdate,
            NodeKindTag::PrintLog => NodeKind::PrintLog,
            NodeKindTag::GetProperty => NodeKind::GetProperty,
            NodeKindTag::SetProperty => NodeKind::SetProperty,
            NodeKindTag::IfBranch => NodeKind::IfBranch,
            NodeKindTag::AddFloat => NodeKind::AddFloat,
            NodeKindTag::MulFloat => NodeKind::MulFloat,
            NodeKindTag::FloatLiteral => NodeKind::FloatLiteral,
            NodeKindTag::IntLiteral => NodeKind::IntLiteral,
            NodeKindTag::StringLiteral => NodeKind::StringLiteral,
            NodeKindTag::BoolLiteral => NodeKind::BoolLiteral,
            NodeKindTag::GetEntity => NodeKind::GetEntity,
            NodeKindTag::MoveEntity => NodeKind::MoveEntity,
            NodeKindTag::RotateEntity => NodeKind::RotateEntity,
        }
    }
}

/// The kind of a script node — determines pins, title, and code generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    OnInit,
    OnUpdate,
    PrintLog,
    GetProperty,
    SetProperty,
    IfBranch,
    AddFloat,
    MulFloat,
    FloatLiteral,
    IntLiteral,
    StringLiteral,
    BoolLiteral,
    GetEntity,
    MoveEntity,
    RotateEntity,
}

impl NodeKind {
    pub fn title(&self) -> &'static str {
        match self {
            NodeKind::OnInit => "On Init",
            NodeKind::OnUpdate => "On Update",
            NodeKind::PrintLog => "Print Log",
            NodeKind::GetProperty => "Get Property",
            NodeKind::SetProperty => "Set Property",
            NodeKind::IfBranch => "If",
            NodeKind::AddFloat => "Add (f)",
            NodeKind::MulFloat => "Multiply (f)",
            NodeKind::FloatLiteral => "Float",
            NodeKind::IntLiteral => "Int",
            NodeKind::StringLiteral => "String",
            NodeKind::BoolLiteral => "Bool",
            NodeKind::GetEntity => "Get Entity",
            NodeKind::MoveEntity => "Move Entity",
            NodeKind::RotateEntity => "Rotate Entity",
        }
    }

    pub fn header_color(&self) -> egui::Color32 {
        match self {
            NodeKind::OnInit | NodeKind::OnUpdate => egui::Color32::from_rgb(60, 90, 140),
            NodeKind::PrintLog => egui::Color32::from_rgb(60, 120, 60),
            NodeKind::IfBranch => egui::Color32::from_rgb(140, 100, 40),
            NodeKind::AddFloat | NodeKind::MulFloat => egui::Color32::from_rgb(80, 80, 140),
            NodeKind::FloatLiteral | NodeKind::IntLiteral => egui::Color32::from_rgb(60, 110, 60),
            NodeKind::StringLiteral | NodeKind::BoolLiteral => egui::Color32::from_rgb(100, 80, 40),
            NodeKind::GetEntity => egui::Color32::from_rgb(60, 100, 120),
            NodeKind::MoveEntity | NodeKind::RotateEntity => egui::Color32::from_rgb(120, 60, 100),
            _ => egui::Color32::from_rgb(60, 60, 80),
        }
    }

    pub fn inputs(&self) -> Vec<PinDef> {
        match self {
            NodeKind::OnInit | NodeKind::OnUpdate => vec![],
            NodeKind::PrintLog => vec![
                PinDef::new("Exec", PinType::Exec),
                PinDef::new("Value", PinType::Any),
            ],
            NodeKind::GetProperty => vec![
                PinDef::new("Entity", PinType::Entity),
            ],
            NodeKind::SetProperty => vec![
                PinDef::new("Exec", PinType::Exec),
                PinDef::new("Entity", PinType::Entity),
                PinDef::new("Value", PinType::Any),
            ],
            NodeKind::IfBranch => vec![
                PinDef::new("Exec", PinType::Exec),
                PinDef::new("Condition", PinType::Bool),
            ],
            NodeKind::AddFloat | NodeKind::MulFloat => vec![
                PinDef::new("A", PinType::Float),
                PinDef::new("B", PinType::Float),
            ],
            NodeKind::FloatLiteral | NodeKind::IntLiteral => vec![],
            NodeKind::StringLiteral | NodeKind::BoolLiteral => vec![],
            NodeKind::GetEntity => vec![],
            NodeKind::MoveEntity | NodeKind::RotateEntity => vec![
                PinDef::new("Exec", PinType::Exec),
                PinDef::new("Entity", PinType::Entity),
                PinDef::new("Delta", PinType::Vec3),
            ],
        }
    }

    pub fn outputs(&self) -> Vec<PinDef> {
        match self {
            NodeKind::OnInit => vec![PinDef::new("Exec", PinType::Exec)],
            NodeKind::OnUpdate => vec![
                PinDef::new("Exec", PinType::Exec),
                PinDef::new("dt", PinType::Float),
            ],
            NodeKind::PrintLog => vec![PinDef::new("Exec", PinType::Exec)],
            NodeKind::GetProperty => vec![PinDef::new("Value", PinType::Any)],
            NodeKind::SetProperty => vec![PinDef::new("Exec", PinType::Exec)],
            NodeKind::IfBranch => vec![
                PinDef::new("True", PinType::Exec),
                PinDef::new("False", PinType::Exec),
            ],
            NodeKind::AddFloat | NodeKind::MulFloat => vec![PinDef::new("Result", PinType::Float)],
            NodeKind::FloatLiteral => vec![PinDef::new("Value", PinType::Float)],
            NodeKind::IntLiteral => vec![PinDef::new("Value", PinType::Int)],
            NodeKind::StringLiteral => vec![PinDef::new("Value", PinType::String)],
            NodeKind::BoolLiteral => vec![PinDef::new("Value", PinType::Bool)],
            NodeKind::GetEntity => vec![PinDef::new("Entity", PinType::Entity)],
            NodeKind::MoveEntity | NodeKind::RotateEntity => {
                vec![PinDef::new("Exec", PinType::Exec)]
            }
        }
    }

    pub fn param_count(&self) -> usize {
        match self {
            NodeKind::GetProperty | NodeKind::SetProperty => 1,
            NodeKind::FloatLiteral | NodeKind::IntLiteral => 1,
            NodeKind::StringLiteral | NodeKind::BoolLiteral => 1,
            NodeKind::GetEntity => 1,
            _ => 0,
        }
    }

    pub fn param_label(&self, idx: usize) -> &'static str {
        match (self, idx) {
            (NodeKind::GetProperty, 0) | (NodeKind::SetProperty, 0) => "property",
            (NodeKind::FloatLiteral, 0) => "value",
            (NodeKind::IntLiteral, 0) => "value",
            (NodeKind::StringLiteral, 0) => "value",
            (NodeKind::BoolLiteral, 0) => "value",
            (NodeKind::GetEntity, 0) => "name",
            _ => "param",
        }
    }

    /// Return the palette entries: list of (category, [NodeTag]).
    pub fn palette_entries() -> &'static [(&'static str, &'static [NodeTag])] {
        use NodeKindTag::*;
        static EVENTS: &[NodeTag] = &[
            NodeTag { title: "On Init", kind: OnInit },
            NodeTag { title: "On Update", kind: OnUpdate },
        ];
        static FLOW: &[NodeTag] = &[
            NodeTag { title: "If", kind: IfBranch },
            NodeTag { title: "Print Log", kind: PrintLog },
        ];
        static MATH: &[NodeTag] = &[
            NodeTag { title: "Add (f)", kind: AddFloat },
            NodeTag { title: "Multiply (f)", kind: MulFloat },
        ];
        static LITERALS: &[NodeTag] = &[
            NodeTag { title: "Float", kind: FloatLiteral },
            NodeTag { title: "Int", kind: IntLiteral },
            NodeTag { title: "String", kind: StringLiteral },
            NodeTag { title: "Bool", kind: BoolLiteral },
        ];
        static ENTITY: &[NodeTag] = &[
            NodeTag { title: "Get Entity", kind: GetEntity },
            NodeTag { title: "Get Property", kind: GetProperty },
            NodeTag { title: "Set Property", kind: SetProperty },
            NodeTag { title: "Move Entity", kind: MoveEntity },
            NodeTag { title: "Rotate Entity", kind: RotateEntity },
        ];
        static ENTRIES: &[(&str, &[NodeTag])] = &[
            ("Events", EVENTS),
            ("Flow", FLOW),
            ("Math", MATH),
            ("Literals", LITERALS),
            ("Entity", ENTITY),
        ];
        ENTRIES
    }
}

/// A connection between two node pins.
#[derive(Debug, Clone)]
pub struct Connection {
    pub from_node: usize,
    pub from_pin: usize,
    pub to_node: usize,
    pub to_pin: usize,
}

/// A single node in the visual script graph.
#[derive(Debug, Clone)]
pub struct ScriptNode {
    pub id: usize,
    pub kind: NodeKind,
    pub pos: egui::Pos2,
    pub selected: bool,
    /// Literal parameter values (indexed by param index).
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

    fn node_size(&self) -> egui::Vec2 {
        let inputs = self.kind.inputs().len();
        let outputs = self.kind.outputs().len();
        let params = self.kind.param_count();
        let pin_rows = inputs.max(outputs);
        let height = 28.0 + pin_rows as f32 * 22.0 + params as f32 * 26.0 + 8.0;
        egui::vec2(180.0, height.max(50.0))
    }

    pub fn screen_rect(&self, origin: egui::Pos2, pan: egui::Vec2) -> egui::Rect {
        let top_left = origin + pan + self.pos.to_vec2();
        egui::Rect::from_min_size(top_left, self.node_size())
    }

    pub fn input_pin_screen_pos(
        &self,
        pin_idx: usize,
        origin: egui::Pos2,
        pan: egui::Vec2,
    ) -> egui::Pos2 {
        let rect = self.screen_rect(origin, pan);
        egui::pos2(rect.left(), rect.top() + 28.0 + 11.0 + pin_idx as f32 * 22.0)
    }

    pub fn output_pin_screen_pos(
        &self,
        pin_idx: usize,
        origin: egui::Pos2,
        pan: egui::Vec2,
    ) -> egui::Pos2 {
        let rect = self.screen_rect(origin, pan);
        egui::pos2(rect.right(), rect.top() + 28.0 + 11.0 + pin_idx as f32 * 22.0)
    }
}

/// The full visual script graph (nodes + connections).
#[derive(Debug, Clone, Default)]
pub struct ScriptGraph {
    pub nodes: Vec<ScriptNode>,
    pub connections: Vec<Connection>,
    next_id: usize,
}

impl ScriptGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a node at the given canvas position. Returns the new node's ID.
    pub fn add_node(&mut self, kind: NodeKind, pos: egui::Pos2) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(ScriptNode::new(id, kind, pos));
        id
    }

    /// Add a connection. Ignores duplicates.
    pub fn add_connection(&mut self, conn: Connection) {
        // Prevent duplicate connections on the same output pin.
        let already = self.connections.iter().any(|c| {
            c.from_node == conn.from_node
                && c.from_pin == conn.from_pin
                && c.to_node == conn.to_node
                && c.to_pin == conn.to_pin
        });
        if !already {
            self.connections.push(conn);
        }
    }

    /// Remove a node and any connections that reference it.
    pub fn remove_node(&mut self, id: usize) {
        self.nodes.retain(|n| n.id != id);
        self.connections
            .retain(|c| c.from_node != id && c.to_node != id);
    }
}
