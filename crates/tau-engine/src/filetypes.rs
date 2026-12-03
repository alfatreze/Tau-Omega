//! What system is this file, and what can a core take? The one place that answers (D-040,
//! `docs/FILE_TYPES_AND_CAPABILITIES.md`). Knowledge comes from the system table, plugin manifests, cores seen on the
//! user's cards and the user's own choices. Pure: paths and header findings in, answers out.

use std::collections::{BTreeMap, BTreeSet};

use crate::platforms::{self, PLATFORMS};

/// Audio Omega can put on a card, as it is or as the end of a conversion.
pub const PLAYABLE_AUDIO: &[&str] = &["mp3", "flac"];

/// Audio files at large. A music folder is not full of unknown games.
const AUDIO: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "m4a", "aac", "opus", "aif", "aiff", "alac", "wma",
];

/// Never games: documents, pictures, saves, patches, playlists and settings.
const NOT_GAMES: &[&str] = &[
    "txt", "nfo", "pdf", "jpg", "jpeg", "png", "bmp", "webp", "gif", "svg", "json", "xml", "dat",
    "sav", "srm", "sta", "rtc", "ips", "bps", "ups", "xdelta", "delta", "vcdiff", "ppf", "aps",
    "rup", "m3u", "log", "html", "css", "js", "db", "ds_store", "cfg", "ini",
];

/// Names that hold anything, so only a folder, the contents or the user can say what they are.
const CONTAINERS: &[&str] = &["zip", "7z"];

/// Extensions used for too many things to settle a system by themselves.
const GENERIC: &[&str] = &["bin", "iso", "rom", "chd", "cue", "img", "vhd", "md"];

/// Extensions whose files are looked into before the name is believed, besides those several systems claim.
const LOOK_INSIDE: &[&str] = &["iso", "bin", "rom", "chd", "cue", "img", "gb"];

/// The system that usually owns an extension the table also lists elsewhere.
const USUAL_OWNER: &[(&str, &str)] = &[
    ("trd", "zxspectrum"),
    ("scl", "zxspectrum"),
    ("szx", "zxspectrum"),
    ("pzx", "zxspectrum"),
    ("rzx", "zxspectrum"),
    ("lnx", "lynx"),
    ("ngp", "ngp"),
    ("pce", "pce"),
    ("sgx", "sgx"),
    ("gg", "gg"),
    ("gba", "gba"),
    ("gbc", "gbc"),
    ("gb", "gb"),
    ("nds", "nds"),
    ("min", "poke_mini"),
    ("sfc", "snes"),
    ("smc", "snes"),
    ("nes", "nes"),
    ("fds", "nes"),
    ("adf", "amiga"),
    ("z64", "n64"),
    ("n64", "n64"),
    ("sms", "sms"),
    ("md", "genesis"),
    ("gen", "genesis"),
    ("32x", "32x"),
    ("a26", "2600"),
    ("a52", "5200"),
    ("a78", "7800"),
    ("j64", "jaguar"),
    ("sv", "supervision"),
    ("neo", "ng"),
    ("wsc", "wonderswan"),
    ("vec", "vectrex"),
    ("p8", "pico8"),
    ("mra", "arcade"),
    ("st", "atarist"),
    ("atr", "atari800"),
    ("woz", "apple2"),
    ("d88", "pc88"),
    ("dim", "x68000"),
];

/// True for audio Omega can put on a card; the extension may be in any case.
pub fn is_playable_audio(extension: &str) -> bool {
    PLAYABLE_AUDIO
        .iter()
        .any(|a| a.eq_ignore_ascii_case(extension))
}

pub fn usual_owner(extension: &str) -> Option<&'static str> {
    USUAL_OWNER
        .iter()
        .find(|(e, _)| *e == extension)
        .map(|(_, id)| *id)
}

/// The lower-case extension of the last part of a path.
pub fn extension_of(rel_path: &str) -> String {
    let name = rel_path.rsplit(['/', '\\']).next().unwrap_or(rel_path);
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// The extensions a core loads from files the user picks: not its saves, nor files it names itself such as a BIOS.
/// Takes `(extensions, fixed file name, is a save)` for each slot.
pub fn loadable<'a>(slots: impl IntoIterator<Item = (&'a [String], &'a str, bool)>) -> Vec<String> {
    slots
        .into_iter()
        .filter(|(_, fixed, save)| fixed.is_empty() && !save)
        .flat_map(|(extensions, _, _)| extensions)
        .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// File types and folder names a plugin adds to a system.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Declared {
    pub system: String,
    pub extensions: Vec<String>,
    pub folders: Vec<String>,
}

/// What a core seen on one of the user's cards loads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Observed {
    pub system: String,
    pub extensions: Vec<String>,
}

/// The user's own say: a system for a file (`dir/name.ext`), a folder (`dir/`) or a whole source (empty).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices(pub BTreeMap<String, String>);

impl Choices {
    /// The choice for the file, else for the nearest folder above it, else for the source.
    pub fn of(&self, rel_path: &str) -> Option<&str> {
        if let Some(system) = self.0.get(rel_path) {
            return Some(system);
        }
        let mut rest = rel_path;
        while let Some((folder, _)) = rest.rsplit_once('/') {
            if let Some(system) = self.0.get(&format!("{folder}/")) {
                return Some(system);
            }
            rest = folder;
        }
        self.0.get("").map(String::as_str)
    }
}

/// Why a file was filed where it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Choice,
    Contents,
    Folder,
    Extension,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verdict {
    /// `None` when it cannot be told.
    pub system: Option<String>,
    pub basis: Option<Basis>,
}

impl Verdict {
    fn is(system: impl Into<String>, basis: Basis) -> Self {
        Self {
            system: Some(system.into()),
            basis: Some(basis),
        }
    }
}

type Claims = BTreeMap<String, BTreeSet<String>>;

/// Everything that claims file types.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    table: Claims,
    plugins: Claims,
    observed: Claims,
    /// Extra folder names, squashed.
    folders: BTreeMap<String, String>,
}

impl Catalog {
    /// The system table alone.
    pub fn builtin() -> Self {
        let mut catalog = Self::default();
        for p in PLATFORMS {
            for e in p.extensions {
                catalog
                    .table
                    .entry((*e).to_string())
                    .or_default()
                    .insert(p.id.to_string());
            }
        }
        catalog
    }

    pub fn declare(&mut self, declared: &Declared) {
        let system = platforms::canonical_id(&declared.system);
        for e in &declared.extensions {
            self.plugins
                .entry(e.to_ascii_lowercase())
                .or_default()
                .insert(system.clone());
        }
        for folder in &declared.folders {
            self.folders.insert(squash(folder), system.clone());
        }
    }

    pub fn observe(&mut self, observed: &Observed) {
        let system = platforms::canonical_id(&observed.system);
        if system.is_empty() {
            return;
        }
        for e in &observed.extensions {
            let e = e.to_ascii_lowercase();
            // What a core calls audio, documents or settings says nothing about games.
            if !AUDIO.contains(&e.as_str()) && !NOT_GAMES.contains(&e.as_str()) {
                self.observed.entry(e).or_default().insert(system.clone());
            }
        }
        self.folders
            .entry(squash(&system))
            .or_insert_with(|| system.clone());
    }

    /// The systems that claim an extension. What is declared comes first; cores only speak where nothing else does.
    pub fn claimants(&self, extension: &str) -> BTreeSet<&str> {
        let declared: BTreeSet<&str> = [&self.table, &self.plugins]
            .iter()
            .filter_map(|c| c.get(extension))
            .flatten()
            .map(String::as_str)
            .collect();
        if declared.is_empty() {
            self.observed
                .get(extension)
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect()
        } else {
            declared
        }
    }

    /// The system a folder is named after, by id, spelling, name, Libretro system name or a plugin's folder name.
    pub fn folder_system(&self, folder: &str) -> Option<String> {
        platforms::find(folder)
            .map(|p| p.id.to_string())
            .or_else(|| {
                let name = squash(folder);
                if name.is_empty() {
                    return None;
                }
                platforms::find(&name)
                    .or_else(|| {
                        PLATFORMS.iter().find(|p| {
                            squash(p.name) == name
                                || p.libretro_systems.iter().any(|s| squash(s) == name)
                        })
                    })
                    .map(|p| p.id.to_string())
                    .or_else(|| self.folders.get(&name).cloned())
            })
    }

    /// The usual owner of an extension, unless a plugin gives it to somebody else too.
    fn owner(&self, extension: &str) -> Option<&'static str> {
        let owner = usual_owner(extension)?;
        self.plugins
            .get(extension)
            .is_none_or(|systems| systems.iter().all(|s| s == owner))
            .then_some(owner)
    }

    /// The system the folders and extension point to, without looking inside.
    pub fn from_path(&self, rel_path: &str) -> Option<(String, Basis)> {
        let ext = extension_of(rel_path);
        let container = CONTAINERS.contains(&ext.as_str());
        let claim = self.claimants(&ext);
        if claim.is_empty() && !container {
            return None;
        }
        for folder in rel_path.rsplit(['/', '\\']).skip(1) {
            if let Some(system) = self.folder_system(folder)
                && (container || claim.contains(system.as_str()))
            {
                return Some((system, Basis::Folder));
            }
        }
        if container || GENERIC.contains(&ext.as_str()) || AUDIO.contains(&ext.as_str()) {
            return None;
        }
        if let Some(owner) = self.owner(&ext) {
            return Some((owner.into(), Basis::Extension));
        }
        match claim.into_iter().collect::<Vec<_>>().as_slice() {
            [only] => Some(((*only).to_string(), Basis::Extension)),
            _ => None,
        }
    }

    /// True when what the file contains should outrank what its name suggests.
    fn needs_contents(&self, rel_path: &str) -> bool {
        let ext = extension_of(rel_path);
        LOOK_INSIDE.contains(&ext.as_str())
            || (self.owner(&ext).is_none() && self.claimants(&ext).len() > 1)
    }

    /// The system to expect when reading a file's header; `None` lets every header reader try.
    pub fn header_hint(&self, rel_path: &str) -> Option<String> {
        if self.needs_contents(rel_path) {
            None
        } else {
            self.from_path(rel_path).map(|(system, _)| system)
        }
    }

    /// The system of a file from the user's choices, what its header says and its path.
    pub fn resolve(&self, rel_path: &str, header: Option<&str>, choices: &Choices) -> Verdict {
        if let Some(system) = choices.of(rel_path) {
            return Verdict::is(system, Basis::Choice);
        }
        let header = header.map(platforms::canonical_id);
        let path = self.from_path(rel_path);
        let verdict = match (path, &header) {
            (_, Some(found)) if self.needs_contents(rel_path) => {
                Verdict::is(found.clone(), Basis::Contents)
            }
            (Some((system, basis)), _) => Verdict::is(system, basis),
            (None, Some(found)) => Verdict::is(found.clone(), Basis::Contents),
            (None, None) => Verdict::default(),
        };
        // `.md` is also a text file: only a Mega Drive folder or header makes it a game.
        if extension_of(rel_path) == "md"
            && !(verdict.basis == Some(Basis::Folder)
                && verdict.system.as_deref() == Some("genesis"))
            && !matches!(header.as_deref(), Some("genesis" | "32x"))
        {
            return Verdict::default();
        }
        verdict
    }

    /// Whether a file belongs in a list of games at all.
    pub fn is_listed(&self, rel_path: &str, verdict: &Verdict) -> bool {
        let ext = extension_of(rel_path);
        let quiet = AUDIO.contains(&ext.as_str()) || ext == "md";
        !NOT_GAMES.contains(&ext.as_str()) && (verdict.system.is_some() || !quiet)
    }
}

/// Whether earlier versions could have filed a file under this system by their own rules. Used once, to tell the
/// user's old moves apart from guesses when their choices started being stored (D-040).
pub fn once_guessable(rel_path: &str, system: &str) -> bool {
    let catalog = Catalog::builtin();
    let ext = extension_of(rel_path);
    let claim = catalog.claimants(&ext);
    let named = rel_path
        .rsplit(['/', '\\'])
        .skip(1)
        .any(|f| catalog.folder_system(f).as_deref() == Some(system));
    named
        || usual_owner(&ext) == Some(system)
        || (ext == "md" && system == "genesis")
        || (claim.len() == 1 && claim.contains(system))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spectrum() -> Catalog {
        let mut catalog = Catalog::builtin();
        catalog.declare(&Declared {
            system: "zxspectrum".into(),
            extensions: ["tap", "csw", "wav", "mgt", "img", "vhd", "dsk"]
                .map(String::from)
                .to_vec(),
            folders: vec!["SpectrumDeck".into()],
        });
        catalog
    }

    fn system(catalog: &Catalog, rel: &str) -> Option<String> {
        catalog.resolve(rel, None, &Choices::default()).system
    }

    #[test]
    fn a_plugins_types_are_found_in_its_folders_and_never_guessed_where_shared() {
        let c = spectrum();
        for ext in ["csw", "wav", "mgt", "img", "vhd", "dsk", "zip", "tap"] {
            let rel = format!("ZX Spectrum/game.{ext}");
            assert_eq!(system(&c, &rel).as_deref(), Some("zxspectrum"), "{rel}");
        }
        assert_eq!(
            system(&c, "SpectrumDeck/a.tap").as_deref(),
            Some("zxspectrum")
        );
        assert_eq!(system(&c, "loose/a.csw").as_deref(), Some("zxspectrum"));
        for ext in [
            "wav", "mgt", "img", "vhd", "dsk", "zip", "tap", "bin", "xyz",
        ] {
            assert_eq!(system(&c, &format!("loose/a.{ext}")), None, "{ext}");
        }
        assert_eq!(system(&c, "mame/pacman.zip").as_deref(), Some("arcade"));
    }

    #[test]
    fn audio_is_only_listed_where_something_puts_it_in_a_system() {
        let c = spectrum();
        let listed = |rel: &str| c.is_listed(rel, &c.resolve(rel, None, &Choices::default()));
        assert!(!listed("Music/a.mp3"));
        assert!(!listed("Music/a.wav"));
        assert!(!listed("zx/cover.png"));
        assert!(listed("zx/tape.wav"));
        assert!(listed("loose/a.xyz"));
    }

    #[test]
    fn cores_only_speak_where_nothing_else_does() {
        let mut c = spectrum();
        c.observe(&Observed {
            system: "sgb".into(),
            extensions: vec!["gb".into(), "sgbx".into(), "mp3".into(), "json".into()],
        });
        assert_eq!(system(&c, "loose/a.gb").as_deref(), Some("gb"));
        assert_eq!(system(&c, "loose/a.sgbx").as_deref(), Some("sgb"));
        assert_eq!(system(&c, "SGB/a.sgbx").as_deref(), Some("sgb"));
        assert_eq!(system(&c, "loose/a.mp3"), None);
        c.observe(&Observed {
            system: "other".into(),
            extensions: vec!["sgbx".into()],
        });
        assert_eq!(system(&c, "loose/a.sgbx"), None);
        assert_eq!(system(&c, "sgb/a.sgbx").as_deref(), Some("sgb"));
    }

    #[test]
    fn the_users_choice_wins_nearest_first() {
        let c = spectrum();
        let choices = Choices(
            [("", "amstrad"), ("a/b/", "oric"), ("a/b/c.tap", "msx")]
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .into(),
        );
        let of = |rel: &str| c.resolve(rel, Some("genesis"), &choices);
        assert_eq!(of("a/b/c.tap").system.as_deref(), Some("msx"));
        assert_eq!(of("a/b/d/e.tap").system.as_deref(), Some("oric"));
        assert_eq!(of("a/e.xyz").system.as_deref(), Some("amstrad"));
        assert_eq!(of("a/e.xyz").basis, Some(Basis::Choice));
    }

    #[test]
    fn contents_outrank_names_only_where_names_cannot_settle() {
        let c = spectrum();
        let of = |rel: &str, header| c.resolve(rel, Some(header), &Choices::default()).system;
        assert_eq!(of("psx/x.bin", "genesis").as_deref(), Some("genesis"));
        assert_eq!(of("loose/x.nes", "genesis").as_deref(), Some("nes"));
        assert_eq!(of("notes/readme.md", "snes"), None);
    }

    #[test]
    fn a_core_loads_what_its_open_slots_name() {
        let tape = vec!["TAP".to_string(), ".tzx".to_string()];
        let rom = vec!["rom".to_string()];
        let save = vec!["sav".to_string()];
        let got = loadable([
            (tape.as_slice(), "", false),
            (rom.as_slice(), "boot.rom", false),
            (save.as_slice(), "", true),
        ]);
        assert_eq!(got, ["tap", "tzx"]);
    }

    #[test]
    fn old_moves_can_be_told_from_old_guesses() {
        assert!(once_guessable("loose/a.zip", "arcade"));
        assert!(once_guessable("zx/a.mgt", "samcoupe"));
        assert!(once_guessable("psx/a.bin", "psx"));
        assert!(!once_guessable("loose/a.tap", "zxspectrum"));
        assert!(!once_guessable("loose/a.xyz", "gba"));
        assert!(!once_guessable("loose/a.mgt", "zxspectrum"));
    }
}
