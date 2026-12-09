//! SpectrumDeck `SDEKIDX1` v1.2 (`CTL1`) Universal Game Control Mapping.
//! Layout matches SpectrumDeck `tools/catalog.py` (`CTL_HEADER`, `CTL_ENTRY_BYTES`) and
//! `src/companion/catalog_reader.c` (`decode_ctl_entry`).

use serde::{Deserialize, Deserializer, Serialize, de};

pub const CTL_MAGIC: &[u8; 4] = b"CTL1";
pub const CTL_HEADER_BYTES: usize = 16;
pub const CTL_ENTRY_BYTES: usize = 256;
pub const CTL_VERSION: u16 = 1;
pub const SCHEME_NAME_MAX: usize = 11;
pub const RADIAL_LABEL_MAX: usize = 7;
pub const ZX_KEY_COUNT: u8 = 40;
pub const KEMPSTON_COUNT: u8 = 6;
pub const SHIFT_CAPS: u8 = 1;
pub const SHIFT_SYM: u8 = 2;

/// Semantic action bound to a physical Pocket button or Quick Wheel slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BindKind {
    #[default]
    None = 0,
    Zx = 1,
    Kempston = 2,
    Layer = 3,
    Radial = 4,
    Macro = 5,
}

impl BindKind {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Ok(Self::None),
            1 => Ok(Self::Zx),
            2 => Ok(Self::Kempston),
            3 => Ok(Self::Layer),
            4 => Ok(Self::Radial),
            5 => Ok(Self::Macro),
            _ => Err(format!("invalid CTL1 bind kind: {v}")),
        }
    }

    pub fn code_u8(self) -> u8 {
        self as u8
    }
}

/// How an active binding behaves while pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BindBehavior {
    #[default]
    Hold = 0,
    Pulse = 1,
    Toggle = 2,
}

impl BindBehavior {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Ok(Self::Hold),
            1 => Ok(Self::Pulse),
            2 => Ok(Self::Toggle),
            _ => Err(format!("invalid CTL1 bind behavior: {v}")),
        }
    }

    pub fn code_u8(self) -> u8 {
        self as u8
    }
}

/// A 4-byte button or radial binding (`<4B`: `kind, behavior, code, flags`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct ControlBind {
    pub kind: BindKind,
    pub behavior: BindBehavior,
    pub code: u8,
    pub flags: u8,
}

impl<'de> Deserialize<'de> for ControlBind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct BindObj {
            kind: BindKind,
            #[serde(default)]
            behavior: BindBehavior,
            #[serde(default)]
            code: u8,
            #[serde(default)]
            flags: u8,
        }

        struct BindVisitor;
        impl<'de> de::Visitor<'de> for BindVisitor {
            type Value = ControlBind;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a binding object or 4-element byte tuple")
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<ControlBind, A::Error> {
                let obj = BindObj::deserialize(de::value::MapAccessDeserializer::new(map))?;
                Ok(ControlBind {
                    kind: obj.kind,
                    behavior: obj.behavior,
                    code: obj.code,
                    flags: obj.flags,
                })
            }

            fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<ControlBind, A::Error> {
                let mut vals = [0u8; 4];
                for (i, slot) in vals.iter_mut().enumerate() {
                    *slot = seq
                        .next_element()?
                        .ok_or_else(|| de::Error::invalid_length(i, &"4 elements"))?;
                }
                if seq.next_element::<u8>()?.is_some() {
                    return Err(de::Error::invalid_length(5, &"4 elements"));
                }
                Ok(ControlBind {
                    kind: BindKind::from_u8(vals[0]).map_err(de::Error::custom)?,
                    behavior: BindBehavior::from_u8(vals[1]).map_err(de::Error::custom)?,
                    code: vals[2],
                    flags: vals[3],
                })
            }
        }

        deserializer.deserialize_any(BindVisitor)
    }
}

impl ControlBind {
    pub const fn none() -> Self {
        Self {
            kind: BindKind::None,
            behavior: BindBehavior::Hold,
            code: 0,
            flags: 0,
        }
    }

    pub const fn zx(code: u8) -> Self {
        Self {
            kind: BindKind::Zx,
            behavior: BindBehavior::Hold,
            code,
            flags: 0,
        }
    }

    pub const fn kempston(code: u8) -> Self {
        Self {
            kind: BindKind::Kempston,
            behavior: BindBehavior::Hold,
            code,
            flags: 0,
        }
    }

    pub const fn radial() -> Self {
        Self {
            kind: BindKind::Radial,
            behavior: BindBehavior::Hold,
            code: 0,
            flags: 0,
        }
    }

    pub fn canonicalize(self) -> Self {
        match self.kind {
            BindKind::None => Self::none(),
            BindKind::Layer | BindKind::Radial | BindKind::Macro => Self {
                kind: self.kind,
                behavior: self.behavior,
                code: 0,
                flags: 0,
            },
            BindKind::Kempston => Self {
                kind: self.kind,
                behavior: self.behavior,
                code: self.code,
                flags: 0,
            },
            BindKind::Zx => self,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.flags > 3 {
            return Err(format!("invalid shift flags: {}", self.flags));
        }
        match self.kind {
            BindKind::Zx => {
                if self.code >= ZX_KEY_COUNT {
                    return Err(format!("ZX key code {} out of range (0..39)", self.code));
                }
            }
            BindKind::Kempston => {
                if self.code >= KEMPSTON_COUNT {
                    return Err(format!("Kempston code {} out of range (0..5)", self.code));
                }
            }
            BindKind::None | BindKind::Layer | BindKind::Radial | BindKind::Macro => {}
        }
        Ok(())
    }

    fn to_bytes(self) -> [u8; 4] {
        [
            self.kind.code_u8(),
            self.behavior.code_u8(),
            self.code,
            self.flags,
        ]
    }

    fn from_bytes(b: &[u8]) -> Result<Self, String> {
        let bind = Self {
            kind: BindKind::from_u8(b[0])?,
            behavior: BindBehavior::from_u8(b[1])?,
            code: b[2],
            flags: b[3],
        };
        bind.validate()?;
        Ok(bind)
    }
}

/// Named 10-button control scheme (`[Up, Down, Left, Right, A, B, X, Y, L, R]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlScheme {
    pub name: String,
    pub bindings: [ControlBind; 10],
}

/// Timed ZX key press step for the Start Macro (0..4 steps per game).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroStep {
    pub code: u8,
    #[serde(default)]
    pub flags: u8,
    #[serde(rename = "holdMs", default = "default_hold_ms")]
    pub hold_ms: u16,
    #[serde(rename = "gapMs", default = "default_gap_ms")]
    pub gap_ms: u16,
}

const fn default_hold_ms() -> u16 {
    100
}

const fn default_gap_ms() -> u16 {
    80
}

impl MacroStep {
    pub fn canonicalize(self) -> Self {
        let hold_10ms = ((u32::from(self.hold_ms) + 5) / 10).clamp(1, 255) as u16;
        let gap_10ms = ((u32::from(self.gap_ms) + 5) / 10).min(255) as u16;
        Self {
            code: self.code,
            flags: self.flags,
            hold_ms: hold_10ms * 10,
            gap_ms: gap_10ms * 10,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.code >= ZX_KEY_COUNT {
            return Err(format!("macro key code {} out of range (0..39)", self.code));
        }
        if self.flags > 3 {
            return Err(format!("invalid macro shift flags: {}", self.flags));
        }
        if self.hold_ms < 10 || self.hold_ms > 2550 {
            return Err(format!(
                "macro holdMs {} out of range (10..2550)",
                self.hold_ms
            ));
        }
        if self.gap_ms > 2550 {
            return Err(format!(
                "macro gapMs {} out of range (0..2550)",
                self.gap_ms
            ));
        }
        Ok(())
    }
}

/// One compass slot on the 8-way Quick Wheel (`[N, NE, E, SE, S, SW, W, NW]`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RadialSlot {
    pub bind: ControlBind,
    pub label: String,
}

/// Complete per-game control definition stored in Host SQLite and emitted in `CTL1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameControls {
    #[serde(rename = "defaultScheme", default)]
    pub default_scheme: u8,
    pub schemes: Vec<ControlScheme>,
    #[serde(rename = "layerBinds", default = "default_layer_binds")]
    pub layer_binds: [ControlBind; 4],
    #[serde(rename = "macro", default)]
    pub macro_steps: Vec<MacroStep>,
    #[serde(default)]
    pub radial: Vec<RadialSlot>,
}

/// SpectrumDeck firmware default Menu Layer bindings (`A=1, B=2, X=0, Y=ENTER`).
pub const fn default_layer_binds() -> [ControlBind; 4] {
    [
        ControlBind::zx(15), // A -> 1
        ControlBind::zx(16), // B -> 2
        ControlBind::zx(20), // X -> 0
        ControlBind::zx(30), // Y -> ENTER
    ]
}

fn check_fixed_text(value: &str, max_bytes: usize, field: &str) -> Result<(), String> {
    if value.contains('\0') {
        return Err(format!("{field} cannot contain NUL bytes"));
    }
    if value.len() > max_bytes {
        return Err(format!(
            "{field} exceeds {} UTF-8 bytes ({})",
            max_bytes,
            value.len()
        ));
    }
    Ok(())
}

impl GameControls {
    /// Normalizes unused sub-fields and clamps timing fields to 10ms ticks, then validates.
    pub fn canonicalize(&self) -> Result<Self, String> {
        let schemes = self
            .schemes
            .iter()
            .map(|s| ControlScheme {
                name: s.name.trim().to_string(),
                bindings: s.bindings.map(ControlBind::canonicalize),
            })
            .collect();
        let layer_binds = self.layer_binds.map(ControlBind::canonicalize);
        let macro_steps = self
            .macro_steps
            .iter()
            .copied()
            .map(MacroStep::canonicalize)
            .collect();
        let mut radial: Vec<RadialSlot> = self
            .radial
            .iter()
            .map(|r| RadialSlot {
                bind: r.bind.canonicalize(),
                label: r.label.trim().to_string(),
            })
            .collect();
        while radial
            .last()
            .is_some_and(|r| r.bind.kind == BindKind::None && r.label.is_empty())
        {
            radial.pop();
        }
        let out = Self {
            default_scheme: self.default_scheme,
            schemes,
            layer_binds,
            macro_steps,
            radial,
        };
        out.validate()?;
        Ok(out)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(1..=2).contains(&self.schemes.len()) {
            return Err("controls must define 1 or 2 schemes".into());
        }
        if usize::from(self.default_scheme) >= self.schemes.len() {
            return Err("defaultScheme is out of range".into());
        }
        for (i, scheme) in self.schemes.iter().enumerate() {
            check_fixed_text(&scheme.name, SCHEME_NAME_MAX, &format!("scheme[{i}].name"))?;
            for bind in &scheme.bindings {
                bind.validate()?;
            }
        }
        for bind in &self.layer_binds {
            bind.validate()?;
        }
        if self.macro_steps.len() > 4 {
            return Err("macro cannot exceed 4 steps".into());
        }
        for step in &self.macro_steps {
            step.validate()?;
        }
        if self.radial.len() > 8 {
            return Err("radial wheel cannot exceed 8 slots".into());
        }
        for (i, slot) in self.radial.iter().enumerate() {
            check_fixed_text(&slot.label, RADIAL_LABEL_MAX, &format!("radial[{i}].label"))?;
            slot.bind.validate()?;
        }
        Ok(())
    }

    pub fn to_canonical_json(&self) -> Result<String, String> {
        let canonical = self.canonicalize()?;
        serde_json::to_string(&canonical).map_err(|e| e.to_string())
    }
}

pub fn parse_json(json: &str) -> Result<GameControls, String> {
    let parsed: GameControls =
        serde_json::from_str(json).map_err(|e| format!("invalid controls JSON: {e}"))?;
    parsed.canonicalize()
}

fn write_fixed_str(dst: &mut [u8], value: &str, field: &str) -> Result<(), String> {
    let max = dst.len().saturating_sub(1);
    check_fixed_text(value, max, field)?;
    dst.fill(0);
    dst[..value.len()].copy_from_slice(value.as_bytes());
    Ok(())
}

fn read_fixed_str(src: &[u8], field: &str) -> Result<String, String> {
    let end = src.iter().position(|&b| b == 0).unwrap_or(src.len());
    std::str::from_utf8(&src[..end])
        .map(str::to_string)
        .map_err(|_| format!("non-UTF-8 {field}"))
}

/// Packs one game's control mapping into a fixed 256-byte `CTL1` entry.
pub fn pack_entry(game_index: u32, ctl: &GameControls) -> Result<[u8; CTL_ENTRY_BYTES], String> {
    let ctl = ctl.canonicalize()?;
    let mut out = [0u8; CTL_ENTRY_BYTES];
    out[0..4].copy_from_slice(&game_index.to_le_bytes());
    out[4] = ctl.schemes.len() as u8;
    out[5] = ctl.default_scheme;
    out[6] = ctl.radial.len() as u8;
    out[7] = ctl.macro_steps.len() as u8;

    for (si, scheme) in ctl.schemes.iter().enumerate() {
        let base = 8 + si * 52;
        write_fixed_str(&mut out[base..base + 12], &scheme.name, "scheme.name")?;
        for (bi, bind) in scheme.bindings.iter().enumerate() {
            let off = base + 12 + bi * 4;
            out[off..off + 4].copy_from_slice(&bind.to_bytes());
        }
    }
    for (li, bind) in ctl.layer_binds.iter().enumerate() {
        let off = 112 + li * 4;
        out[off..off + 4].copy_from_slice(&bind.to_bytes());
    }
    for (mi, step) in ctl.macro_steps.iter().enumerate() {
        let off = 128 + mi * 4;
        out[off] = step.code;
        out[off + 1] = step.flags;
        out[off + 2] = (step.hold_ms / 10).clamp(1, 255) as u8;
        out[off + 3] = (step.gap_ms / 10).min(255) as u8;
    }
    for (ri, slot) in ctl.radial.iter().enumerate() {
        let off = 144 + ri * 12;
        out[off..off + 4].copy_from_slice(&slot.bind.to_bytes());
        write_fixed_str(&mut out[off + 4..off + 12], &slot.label, "radial.label")?;
    }
    // [240..256] remains 16 zero reserved bytes.
    Ok(out)
}

/// Unpacks one 256-byte `CTL1` entry, validating bounds against `game_count`.
pub fn unpack_entry(buf: &[u8], game_count: usize) -> Result<(u32, GameControls), String> {
    if buf.len() < CTL_ENTRY_BYTES {
        return Err("truncated CTL1 entry".into());
    }
    let game_index = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let scheme_count = buf[4];
    let default_scheme = buf[5];
    let radial_count = buf[6];
    let macro_len = buf[7];
    if (game_index as usize) >= game_count
        || !(1..=2).contains(&scheme_count)
        || default_scheme >= scheme_count
        || radial_count > 8
        || macro_len > 4
    {
        return Err("invalid CTL1 entry header".into());
    }
    if !buf[240..256].iter().all(|&b| b == 0) {
        return Err("nonzero CTL1 entry reserved bytes".into());
    }

    let mut schemes = Vec::with_capacity(usize::from(scheme_count));
    for si in 0..usize::from(scheme_count) {
        let base = 8 + si * 52;
        let name = read_fixed_str(&buf[base..base + 12], "scheme.name")?;
        let mut bindings = [ControlBind::none(); 10];
        for (bi, slot) in bindings.iter_mut().enumerate() {
            let off = base + 12 + bi * 4;
            *slot = ControlBind::from_bytes(&buf[off..off + 4])?;
        }
        schemes.push(ControlScheme { name, bindings });
    }

    let mut layer_binds = [ControlBind::none(); 4];
    for (li, slot) in layer_binds.iter_mut().enumerate() {
        let off = 112 + li * 4;
        *slot = ControlBind::from_bytes(&buf[off..off + 4])?;
    }

    let mut macro_steps = Vec::with_capacity(usize::from(macro_len));
    for mi in 0..usize::from(macro_len) {
        let off = 128 + mi * 4;
        let hold_10ms = buf[off + 2];
        if hold_10ms == 0 {
            return Err("invalid CTL1 macro step: hold_10ms == 0".into());
        }
        let step = MacroStep {
            code: buf[off],
            flags: buf[off + 1],
            hold_ms: u16::from(hold_10ms) * 10,
            gap_ms: u16::from(buf[off + 3]) * 10,
        };
        step.validate()?;
        macro_steps.push(step);
    }

    let mut radial = Vec::with_capacity(usize::from(radial_count));
    for ri in 0..usize::from(radial_count) {
        let off = 144 + ri * 12;
        let bind = ControlBind::from_bytes(&buf[off..off + 4])?;
        let label = read_fixed_str(&buf[off + 4..off + 12], "radial.label")?;
        radial.push(RadialSlot { bind, label });
    }

    let controls = GameControls {
        default_scheme,
        schemes,
        layer_binds,
        macro_steps,
        radial,
    };
    controls.validate()?;
    Ok((game_index, controls))
}

fn preset_controls(name: &str, bindings: [ControlBind; 10]) -> GameControls {
    GameControls {
        default_scheme: 0,
        schemes: vec![ControlScheme {
            name: name.into(),
            bindings,
        }],
        layer_binds: default_layer_binds(),
        macro_steps: Vec::new(),
        radial: Vec::new(),
    }
}

/// SpectrumDeck built-in preset 0: Kempston (`sd_save_store.c`).
pub fn preset_kempston() -> GameControls {
    preset_controls(
        "Kempston",
        [
            ControlBind::kempston(3), // Up
            ControlBind::kempston(2), // Down
            ControlBind::kempston(1), // Left
            ControlBind::kempston(0), // Right
            ControlBind::kempston(4), // A (Fire 1)
            ControlBind::kempston(5), // B (Fire 2)
            ControlBind::zx(20),      // X -> 0
            ControlBind::zx(36),      // Y -> SYM
            ControlBind::radial(),    // L -> Quick Wheel
            ControlBind::zx(35),      // R -> SPACE
        ],
    )
}

/// SpectrumDeck built-in preset 1: Sinclair Interface II Port 1 (`9/8/6/7/0`).
pub fn preset_sinclair1() -> GameControls {
    preset_controls(
        "Sinclair I",
        [
            ControlBind::zx(21),   // Up -> 9
            ControlBind::zx(22),   // Down -> 8
            ControlBind::zx(24),   // Left -> 6
            ControlBind::zx(23),   // Right -> 7
            ControlBind::zx(20),   // A -> 0
            ControlBind::zx(30),   // B -> ENTER
            ControlBind::zx(15),   // X -> 1
            ControlBind::zx(16),   // Y -> 2
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE
        ],
    )
}

/// SpectrumDeck built-in preset 2: Sinclair Interface II Port 2 (`4/3/1/2/5`).
pub fn preset_sinclair2() -> GameControls {
    preset_controls(
        "Sinclair II",
        [
            ControlBind::zx(18),   // Up -> 4
            ControlBind::zx(17),   // Down -> 3
            ControlBind::zx(15),   // Left -> 1
            ControlBind::zx(16),   // Right -> 2
            ControlBind::zx(19),   // A -> 5
            ControlBind::zx(30),   // B -> ENTER
            ControlBind::zx(24),   // X -> 6
            ControlBind::zx(23),   // Y -> 7
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE
        ],
    )
}

/// SpectrumDeck built-in preset 3: Cursor Joystick (`7/6/5/8/0`).
pub fn preset_cursor() -> GameControls {
    preset_controls(
        "Cursor",
        [
            ControlBind::zx(23),   // Up -> 7
            ControlBind::zx(24),   // Down -> 6
            ControlBind::zx(19),   // Left -> 5
            ControlBind::zx(22),   // Right -> 8
            ControlBind::zx(20),   // A -> 0
            ControlBind::zx(30),   // B -> ENTER
            ControlBind::zx(15),   // X -> 1
            ControlBind::zx(16),   // Y -> 2
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE
        ],
    )
}

/// SpectrumDeck built-in preset 4: Classic `Q/A/O/P + Space`.
pub fn preset_qaop_space() -> GameControls {
    preset_controls(
        "QAOP+Spc",
        [
            ControlBind::zx(10),   // Up -> Q
            ControlBind::zx(5),    // Down -> A
            ControlBind::zx(26),   // Left -> O
            ControlBind::zx(25),   // Right -> P
            ControlBind::zx(35),   // A -> SPACE
            ControlBind::zx(30),   // B -> ENTER
            ControlBind::zx(20),   // X -> 0
            ControlBind::zx(37),   // Y -> M
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE
        ],
    )
}

/// OPQA + M Fire preset: `Q/A/O/P`, `A = M`, `B = ENTER`, `X = 0`, `Y = SPACE`.
pub fn preset_opqa_m() -> GameControls {
    preset_controls(
        "OPQA+M",
        [
            ControlBind::zx(10),   // Up -> Q
            ControlBind::zx(5),    // Down -> A
            ControlBind::zx(26),   // Left -> O
            ControlBind::zx(25),   // Right -> P
            ControlBind::zx(37),   // A -> M
            ControlBind::zx(30),   // B -> ENTER
            ControlBind::zx(20),   // X -> 0
            ControlBind::zx(35),   // Y -> SPACE
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_presets_and_full_entry() {
        for preset in [
            preset_kempston(),
            preset_sinclair1(),
            preset_sinclair2(),
            preset_cursor(),
            preset_qaop_space(),
            preset_opqa_m(),
        ] {
            let bytes = pack_entry(0, &preset).unwrap();
            let (idx, decoded) = unpack_entry(&bytes, 1).unwrap();
            assert_eq!(idx, 0);
            assert_eq!(decoded, preset);

            let json = preset.to_canonical_json().unwrap();
            assert_eq!(parse_json(&json).unwrap(), preset);
        }

        let mut full = preset_qaop_space();
        full.schemes
            .push(preset_kempston().schemes.into_iter().next().unwrap());
        full.default_scheme = 1;
        full.schemes[0].bindings[8] = ControlBind {
            kind: BindKind::Layer,
            behavior: BindBehavior::Hold,
            code: 0,
            flags: 0,
        };
        full.schemes[0].bindings[9] = ControlBind {
            kind: BindKind::Macro,
            behavior: BindBehavior::Pulse,
            code: 0,
            flags: 0,
        };
        full.macro_steps = vec![
            MacroStep {
                code: 15,
                flags: 0,
                hold_ms: 120,
                gap_ms: 80,
            },
            MacroStep {
                code: 30,
                flags: SHIFT_CAPS | SHIFT_SYM,
                hold_ms: 50,
                gap_ms: 0,
            },
        ];
        full.radial = vec![
            RadialSlot {
                bind: ControlBind::zx(15),
                label: "1 Play".into(),
            },
            RadialSlot {
                bind: ControlBind {
                    kind: BindKind::Zx,
                    behavior: BindBehavior::Toggle,
                    code: 34,
                    flags: SHIFT_SYM,
                },
                label: "Pause".into(),
            },
        ];
        let packed = pack_entry(7, &full).unwrap();
        let (idx, back) = unpack_entry(&packed, 10).unwrap();
        assert_eq!(idx, 7);
        assert_eq!(back, full);
    }

    #[test]
    fn rejects_invalid_fields_and_reserved_bytes() {
        let mut raw = pack_entry(0, &preset_kempston()).unwrap();
        raw[255] = 1;
        assert!(unpack_entry(&raw, 1).is_err());

        raw[255] = 0;
        raw[4] = 3; // scheme_count == 3
        assert!(unpack_entry(&raw, 1).is_err());

        let mut bad = preset_kempston();
        bad.schemes[0].name = "123456789012".into(); // 12 bytes > 11 max
        assert!(pack_entry(0, &bad).is_err());

        let mut bad_zx = preset_kempston();
        bad_zx.schemes[0].bindings[0] = ControlBind::zx(40);
        assert!(pack_entry(0, &bad_zx).is_err());
    }

    #[test]
    fn accepts_python_tuple_bindings_on_json_decode() {
        let py_json = r#"{
            "defaultScheme": 0,
            "schemes": [{
                "name": "QAOP+Spc",
                "bindings": [[1,0,10,0],[1,0,5,0],[1,0,26,0],[1,0,25,0],[1,0,35,0],[1,0,30,0],[1,0,20,0],[1,0,37,0],[4,0,0,0],[1,0,35,0]]
            }],
            "layerBinds": [[1,0,15,0],[1,0,16,0],[1,0,20,0],[1,0,30,0]],
            "macro": [],
            "radial": []
        }"#;
        assert_eq!(parse_json(py_json).unwrap(), preset_qaop_space());
    }
}
