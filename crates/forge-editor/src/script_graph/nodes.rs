//! Data model for the visual script node graph.

// ── Layout constants ─────────────────────────────────────────────────────────
// FIX 9: Extract repeated layout magic numbers into named constants so that
// nodes.rs and script_editor.rs share a single source of truth.

/// Width of every node card, in logical pixels.
pub const NODE_WIDTH: f32 = 180.0;
/// Height of the coloured header bar at the top of each node.
pub const HEADER_HEIGHT: f32 = 28.0;
/// Vertical spacing per pin row.
pub const PIN_ROW_HEIGHT: f32 = 22.0;
/// Vertical spacing per editable parameter row.
pub const PARAM_ROW_HEIGHT: f32 = 26.0;
/// Bottom padding below the last row.
pub const BOTTOM_PADDING: f32 = 8.0;

// ── Pin types ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum PinType {
    Exec,
    F64,
    Bool,
    I64,
    Vec3,
    Str,
}

impl PinType {
    pub fn color(&self) -> egui::Color32 {
        match self {
            Self::Exec => egui::Color32::WHITE,
            Self::F64 => egui::Color32::from_rgb(100, 160, 255),
            Self::Bool => egui::Color32::from_rgb(100, 220, 140),
            Self::I64 => egui::Color32::from_rgb(160, 100, 255),
            Self::Vec3 => egui::Color32::from_rgb(80, 220, 220),
            Self::Str => egui::Color32::from_rgb(255, 130, 130),
        }
    }
}

// ── Pin definition ─────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct PinDef {
    pub label: &'static str,
    pub pin_type: PinType,
}

// FIX 7: All six type-specific PinDef constructors were identical except for
// the PinType variant.  Introduce a single `PinDef::new()` and delegate.
impl PinDef {
    pub const fn new(label: &'static str, pin_type: PinType) -> Self {
        Self { label, pin_type }
    }
    pub const fn exec(label: &'static str) -> Self {
        Self::new(label, PinType::Exec)
    }
    pub const fn f64(label: &'static str) -> Self {
        Self::new(label, PinType::F64)
    }
    pub const fn bool(label: &'static str) -> Self {
        Self::new(label, PinType::Bool)
    }
    pub const fn i64(label: &'static str) -> Self {
        Self::new(label, PinType::I64)
    }
    pub const fn vec3(label: &'static str) -> Self {
        Self::new(label, PinType::Vec3)
    }
    pub const fn str_pin(label: &'static str) -> Self {
        Self::new(label, PinType::Str)
    }
}

// ── Math operations ────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum MathOp {
    Add,
    Sub,
    Mul,
    Div,
    Gt,
    Lt,
}

impl MathOp {
    pub fn symbol(&self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Gt => ">",
            Self::Lt => "<",
        }
    }
    pub fn label(&self) -> &'static str {
        match self {
            Self::Add => "Add (+)",
            Self::Sub => "Subtract (−)",
            Self::Mul => "Multiply (×)",
            Self::Div => "Divide (÷)",
            Self::Gt => "Greater Than (>)",
            Self::Lt => "Less Than (<)",
        }
    }

    // FIX 10: Provide a lookup from operator string to MathOp, used by
    // converter.rs to replace its duplicated operator-detection chain.
    /// All math operators paired with their Rhai infix token.
    pub const ALL: &'static [(&'static str, MathOp)] = &[
        (" + ", MathOp::Add),
        (" - ", MathOp::Sub),
        (" * ", MathOp::Mul),
        (" / ", MathOp::Div),
    ];

    /// Try to detect a math operator in a standalone expression.
    pub fn detect(expr: &str) -> Option<MathOp> {
        if expr.contains('(') {
            return None;
        }
        for (token, op) in Self::ALL {
            if expr.contains(token) {
                return Some(op.clone());
            }
        }
        None
    }
}

// ── Node kinds ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    // Events (entry points)
    OnInit,
    OnUpdate,
    // Reads
    GetTranslation,
    GetRotation,
    IsKeyPressed,
    DeltaTime,
    // Actions
    SetTranslation,
    SetRotation,
    ApplyImpulse,
    ApplyForce,
    // Entity lifecycle
    SpawnEntity,
    DespawnEntity,
    // Utility
    Log,
    // Math / logic
    Math(MathOp),
    // Control flow
    Branch,
    // Raw Rhai code block (fallback for unsupported patterns)
    CodeBlock,
}

impl NodeKind {
    pub fn title(&self) -> &'static str {
        match self {
            Self::OnInit => "On Init",
            Self::OnUpdate => "On Update",
            Self::GetTranslation => "Get Translation",
            Self::GetRotation => "Get Rotation",
            Self::IsKeyPressed => "Is Key Pressed",
            Self::DeltaTime => "Delta Time",
            Self::SetTranslation => "Set Translation",
            Self::SetRotation => "Set Rotation",
            Self::ApplyImpulse => "Apply Impulse",
            Self::ApplyForce => "Apply Force",
            Self::SpawnEntity => "Spawn Entity",
            Self::DespawnEntity => "Despawn Entity",
            Self::Log => "Log",
            Self::Math(op) => op.label(),
            Self::Branch => "Branch",
            Self::CodeBlock => "Code Block",
        }
    }

    pub fn header_color(&self) -> egui::Color32 {
        match self {
            Self::OnInit | Self::OnUpdate => egui::Color32::from_rgb(50, 130, 55),
            Self::GetTranslation | Self::GetRotation | Self::IsKeyPressed | Self::DeltaTime => {
                egui::Color32::from_rgb(35, 80, 160)
            }
            Self::SetTranslation | Self::SetRotation | Self::ApplyImpulse | Self::ApplyForce => {
                egui::Color32::from_rgb(150, 70, 25)
            }
            Self::SpawnEntity | Self::DespawnEntity => egui::Color32::from_rgb(95, 45, 150),
            Self::Log => egui::Color32::from_rgb(65, 65, 70),
            Self::Math(_) => egui::Color32::from_rgb(65, 65, 80),
            Self::Branch => egui::Color32::from_rgb(25, 105, 105),
            Self::CodeBlock => egui::Color32::from_rgb(50, 50, 55),
        }
    }

    pub fn inputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit | Self::OnUpdate => vec![],
            Self::GetTranslation | Self::GetRotation => {
                vec![PinDef::exec("▶"), PinDef::i64("Entity ID")]
            }
            Self::IsKeyPressed => vec![PinDef::exec("▶"), PinDef::str_pin("Key")],
            Self::DeltaTime => vec![PinDef::exec("▶")],
            Self::SetTranslation => vec![
                PinDef::exec("▶"),
                PinDef::i64("Entity ID"),
                PinDef::f64("X"),
                PinDef::f64("Y"),
                PinDef::f64("Z"),
            ],
            Self::SetRotation => vec![
                PinDef::exec("▶"),
                PinDef::i64("Entity ID"),
                PinDef::f64("X"),
                PinDef::f64("Y"),
                PinDef::f64("Z"),
                PinDef::f64("W"),
            ],
            Self::ApplyImpulse | Self::ApplyForce => vec![
                PinDef::exec("▶"),
                PinDef::i64("Entity ID"),
                PinDef::f64("X"),
                PinDef::f64("Y"),
                PinDef::f64("Z"),
            ],
            Self::SpawnEntity => vec![PinDef::exec("▶"), PinDef::str_pin("Name")],
            Self::DespawnEntity => vec![PinDef::exec("▶"), PinDef::i64("Entity ID")],
            Self::Log => vec![PinDef::exec("▶"), PinDef::str_pin("Message")],
            Self::Math(_) => vec![PinDef::f64("A"), PinDef::f64("B")],
            Self::Branch => vec![PinDef::exec("▶"), PinDef::bool("Condition")],
            Self::CodeBlock => vec![PinDef::exec("▶")],
        }
    }

    pub fn outputs(&self) -> Vec<PinDef> {
        match self {
            Self::OnInit => vec![PinDef::exec("▶"), PinDef::i64("ID")],
            Self::OnUpdate => vec![PinDef::exec("▶"), PinDef::i64("ID"), PinDef::f64("DT")],
            Self::GetTranslation => {
                vec![
                    PinDef::exec("▶"),
                    PinDef::f64("X"),
                    PinDef::f64("Y"),
                    PinDef::f64("Z"),
                ]
            }
            Self::GetRotation => vec![
                PinDef::exec("▶"),
                PinDef::f64("X"),
                PinDef::f64("Y"),
                PinDef::f64("Z"),
                PinDef::f64("W"),
            ],
            Self::IsKeyPressed => vec![PinDef::exec("▶"), PinDef::bool("Pressed")],
            Self::DeltaTime => vec![PinDef::exec("▶"), PinDef::f64("DT")],
            Self::SetTranslation
            | Self::SetRotation
            | Self::ApplyImpulse
            | Self::ApplyForce
            | Self::DespawnEntity
            | Self::Log => vec![PinDef::exec("▶")],
            Self::SpawnEntity => vec![PinDef::exec("▶"), PinDef::i64("Entity ID")],
            Self::Math(_) => vec![PinDef::f64("Result")],
            Self::Branch => vec![PinDef::exec("True ▶"), PinDef::exec("False ▶")],
            Self::CodeBlock => vec![PinDef::exec("▶")],
        }
    }

    /// Whether this node type has an exec-in pin (first input).
    pub fn has_exec_in(&self) -> bool {
        !matches!(self, Self::OnInit | Self::OnUpdate | Self::Math(_))
    }

    /// Number of editable literal params this node exposes below the header.
    pub fn param_count(&self) -> usize {
        match self {
            Self::IsKeyPressed | Self::SpawnEntity | Self::Log | Self::CodeBlock => 1,
            _ => 0,
        }
    }

    pub fn param_label(&self, i: usize) -> &'static str {
        match (self, i) {
            (Self::IsKeyPressed, 0) => "Key",
            (Self::SpawnEntity, 0) => "Name",
            (Self::Log, 0) => "Message",
            (Self::CodeBlock, 0) => "Code",
            _ => "Value",
        }
    }

    pub fn default_param(&self, _i: usize) -> &'static str {
        match self {
            Self::IsKeyPressed => "w",
            Self::SpawnEntity => "entity",
            Self::Log => "hello",
            _ => "",
        }
    }

    /// All available node kinds for the palette.
    pub fn palette_entries() -> &'static [(&'static str, &'static [NodeKindTag])] {
        &[
            ("Events", &[NodeKindTag::OnInit, NodeKindTag::OnUpdate]),
            (
                "Reads",
                &[
                    NodeKindTag::GetTranslation,
                    NodeKindTag::GetRotation,
                    NodeKindTag::IsKeyPressed,
                    NodeKindTag::DeltaTime,
                ],
            ),
            (
                "Actions",
                &[
                    NodeKindTag::SetTranslation,
                    NodeKindTag::SetRotation,
                    NodeKindTag::ApplyImpulse,
                    NodeKindTag::ApplyForce,
                ],
            ),
            (
                "Entities",
                &[NodeKindTag::SpawnEntity, NodeKindTag::DespawnEntity],
            ),
            ("Utility", &[NodeKindTag::Log]),
            (
                "Math",
                &[
                    NodeKindTag::MathAdd,
                    NodeKindTag::MathSub,
                    NodeKindTag::MathMul,
                    NodeKindTag::MathDiv,
                    NodeKindTag::MathGt,
                    NodeKindTag::MathLt,
                ],
            ),
            ("Flow", &[NodeKindTag::Branch, NodeKindTag::CodeBlock]),
        ]
    }
}

// FIX 6: NodeKindTag::to_kind() was a 21-arm manual mirror of NodeKind.
// Replace the hand-written mapping with a `From<NodeKindTag>` impl so the
// conversion is idiomatic and title() delegates through it.

/// Simple tag used in the palette to avoid needing const NodeKind values.
#[derive(Clone, Copy, PartialEq)]
pub enum NodeKindTag {
    OnInit,
    OnUpdate,
    GetTranslation,
    GetRotation,
    IsKeyPressed,
    DeltaTime,
    SetTranslation,
    SetRotation,
    ApplyImpulse,
    ApplyForce,
    SpawnEntity,
    DespawnEntity,
    Log,
    MathAdd,
    MathSub,
    MathMul,
    MathDiv,
    MathGt,
    MathLt,
    Branch,
    CodeBlock,
}

impl From<NodeKindTag> for NodeKind {
    fn from(tag: NodeKindTag) -> Self {
        match tag {
            NodeKindTag::OnInit => Self::OnInit,
            NodeKindTag::OnUpdate => Self::OnUpdate,
            NodeKindTag::GetTranslation => Self::GetTranslation,
            NodeKindTag::GetRotation => Self::GetRotation,
            NodeKindTag::IsKeyPressed => Self::IsKeyPressed,
            NodeKindTag::DeltaTime => Self::DeltaTime,
            NodeKindTag::SetTranslation => Self::SetTranslation,
            NodeKindTag::SetRotation => Self::SetRotation,
            NodeKindTag::ApplyImpulse => Self::ApplyImpulse,
            NodeKindTag::ApplyForce => Self::ApplyForce,
            NodeKindTag::SpawnEntity => Self::SpawnEntity,
            NodeKindTag::DespawnEntity => Self::DespawnEntity,
            NodeKindTag::Log => Self::Log,
            NodeKindTag::MathAdd => Self::Math(MathOp::Add),
            NodeKindTag::MathSub => Self::Math(MathOp::Sub),
            NodeKindTag::MathMul => Self::Math(MathOp::Mul),
            NodeKindTag::MathDiv => Self::Math(MathOp::Div),
            NodeKindTag::MathGt => Self::Math(MathOp::Gt),
            NodeKindTag::MathLt => Self::Math(MathOp::Lt),
            NodeKindTag::Branch => Self::Branch,
            NodeKindTag::CodeBlock => Self::CodeBlock,
        }
    }
}

impl NodeKindTag {
    pub fn to_kind(self) -> NodeKind {
        NodeKind::from(self)
    }
    pub fn title(self) -> &'static str {
        self.to_kind().title()
    }
}

// ── Script node ────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct ScriptNode {
    pub id: usize,
    pub kind: NodeKind,
    /// Canvas-space position (before pan/zoom).
    pub pos: egui::Pos2,
    /// Editable literal parameters (e.g., key name, entity name, code text).
    pub params: Vec<String>,
    pub selected: bool,
}

impl ScriptNode {
    pub fn new(id: usize, kind: NodeKind, pos: egui::Pos2) -> Self {
        let param_count = kind.param_count();
        let params = (0..param_count)
            .map(|i| kind.default_param(i).to_string())
            .collect();
        Self {
            id,
            kind,
            pos,
            params,
            selected: false,
        }
    }

    /// Width of the node card.
    pub fn width(&self) -> f32 {
        NODE_WIDTH
    }

    /// Height of the node card (header + pins + params).
    pub fn height(&self) -> f32 {
        let pin_rows =
            (self.kind.inputs().len().max(self.kind.outputs().len()) as f32) * PIN_ROW_HEIGHT;
        let param_rows = self.kind.param_count() as f32 * PARAM_ROW_HEIGHT;
        HEADER_HEIGHT + pin_rows.max(PIN_ROW_HEIGHT) + param_rows + BOTTOM_PADDING
    }

    pub fn rect(&self) -> egui::Rect {
        egui::Rect::from_min_size(self.pos, egui::vec2(self.width(), self.height()))
    }

    /// Screen-space rect given a canvas origin and pan offset.
    pub fn screen_rect(&self, origin: egui::Pos2, pan: egui::Vec2) -> egui::Rect {
        let pos = origin + self.pos.to_vec2() + pan;
        egui::Rect::from_min_size(pos, egui::vec2(self.width(), self.height()))
    }

    // FIX 5: `exec_out_screen_pos` / `exec_in_screen_pos` were just the i=0
    // case of `output_pin_screen_pos` / `input_pin_screen_pos`.  Replace them
    // with thin wrappers that delegate, and consolidate the pin-Y calculation
    // into a single helper.

    /// Y offset from the top of the screen rect to the centre of pin row `i`.
    fn pin_y_offset(i: usize) -> f32 {
        HEADER_HEIGHT + i as f32 * PIN_ROW_HEIGHT + PIN_ROW_HEIGHT * 0.5
    }

    /// Screen position of the exec-out pin (first output pin).
    pub fn exec_out_screen_pos(&self, origin: egui::Pos2, pan: egui::Vec2) -> egui::Pos2 {
        self.output_pin_screen_pos(0, origin, pan)
    }

    /// Screen position of the exec-in pin.
    pub fn exec_in_screen_pos(&self, origin: egui::Pos2, pan: egui::Vec2) -> egui::Pos2 {
        self.input_pin_screen_pos(0, origin, pan)
    }

    /// Screen position of output pin `i`.
    pub fn output_pin_screen_pos(
        &self,
        i: usize,
        origin: egui::Pos2,
        pan: egui::Vec2,
    ) -> egui::Pos2 {
        let r = self.screen_rect(origin, pan);
        egui::pos2(r.right(), r.top() + Self::pin_y_offset(i))
    }

    /// Screen position of input pin `i`.
    pub fn input_pin_screen_pos(
        &self,
        i: usize,
        origin: egui::Pos2,
        pan: egui::Vec2,
    ) -> egui::Pos2 {
        let r = self.screen_rect(origin, pan);
        egui::pos2(r.left(), r.top() + Self::pin_y_offset(i))
    }

    /// Set a literal parameter, extending the params vec if needed.
    pub fn set_param(&mut self, idx: usize, value: String) {
        while self.params.len() <= idx {
            self.params.push(String::new());
        }
        self.params[idx] = value;
    }
}

// ── Connection ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Connection {
    pub from_node: usize,
    /// Index into the from-node's output pins.
    pub from_pin: usize,
    pub to_node: usize,
    /// Index into the to-node's input pins.
    pub to_pin: usize,
}

// ── Script graph ───────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct ScriptGraph {
    pub nodes: Vec<ScriptNode>,
    pub connections: Vec<Connection>,
    next_id: usize,
}

// FIX 1: Repeated `graph.nodes.iter().find(|n| n.id == id)` appeared 6+ times
// across codegen.rs, converter.rs, and script_editor.rs.  Centralise the lookup
// in ScriptGraph so callers use `graph.find_node(id)` instead.
// FIX 8: Also add `find_node_by_kind()` to deduplicate the event-node lookup
// that was repeated in codegen.rs.

impl ScriptGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Look up a node by its numeric ID.
    pub fn find_node(&self, id: usize) -> Option<&ScriptNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Mutable lookup by numeric ID.
    pub fn find_node_mut(&mut self, id: usize) -> Option<&mut ScriptNode> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// Find the first node whose kind equals `kind`.
    pub fn find_node_by_kind(&self, kind: &NodeKind) -> Option<&ScriptNode> {
        self.nodes.iter().find(|n| &n.kind == kind)
    }

    pub fn add_node(&mut self, kind: NodeKind, pos: egui::Pos2) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.nodes.push(ScriptNode::new(id, kind, pos));
        id
    }

    pub fn remove_node(&mut self, id: usize) {
        self.nodes.retain(|n| n.id != id);
        self.connections
            .retain(|c| c.from_node != id && c.to_node != id);
    }

    pub fn add_connection(&mut self, conn: Connection) {
        // Avoid duplicate exec connections to the same input pin.
        self.connections
            .retain(|c| !(c.to_node == conn.to_node && c.to_pin == conn.to_pin));
        self.connections.push(conn);
    }

    pub fn remove_connection(
        &mut self,
        from_node: usize,
        from_pin: usize,
        to_node: usize,
        to_pin: usize,
    ) {
        self.connections.retain(|c| {
            !(c.from_node == from_node
                && c.from_pin == from_pin
                && c.to_node == to_node
                && c.to_pin == to_pin)
        });
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.connections.clear();
        self.next_id = 0;
    }

    /// Return ordered list of node IDs reachable from `start_id` via exec-out (pin 0).
    pub fn exec_chain(&self, start_id: usize) -> Vec<usize> {
        let mut chain = vec![start_id];
        let mut current = start_id;
        for _ in 0..1000 {
            // Find exec-out connection from current (from_pin == 0)
            if let Some(conn) = self
                .connections
                .iter()
                .find(|c| c.from_node == current && c.from_pin == 0)
            {
                current = conn.to_node;
                chain.push(current);
            } else {
                break;
            }
        }
        chain
    }
}
