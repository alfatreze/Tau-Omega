//! Looking through chosen files and folders and planning what an import would do (D-042). Nothing here writes: the
//! files are only read.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use tau_engine::{
    filetypes::{self, Catalog, Choices},
    identity,
    intake::{
        self, Decision, Destination, Found, Group, Handling, ImportPlan, KeptOut, Refusal, Seen,
        Step, Why,
    },
    offline_intent::sha256_file_if_exists,
    platforms,
};

use crate::{ScanRules, evaluate, is_app_bundle, modified_unix, transfer};

/// Most files one import looks at.
pub const MAX_FILES: usize = 20_000;
/// Largest `.cue`, `.gdi` or `.m3u` that is read.
const MAX_DISC_FILE: u64 = 64 * 1024;

pub const CANCELLED: &str = "Import cancelled.";
const TOO_MANY: &str = "That is more than 20,000 files. Choose a smaller folder.";

/// A game the library holds already.
#[derive(Debug, Clone)]
pub struct Owned {
    pub path: PathBuf,
    pub bytes: u64,
    /// As recorded; read from the file when empty.
    pub sha256: Option<String>,
    /// How the user is told where it is.
    pub label: String,
}

/// How an import judges files.
#[derive(Debug, Clone)]
pub struct IntakeRules {
    pub catalog: Catalog,
    /// Systems the user gave to files in earlier imports, by full path.
    pub answers: BTreeMap<String, String>,
}

impl IntakeRules {
    fn plain(&self) -> ScanRules {
        ScanRules {
            catalog: self.catalog.clone(),
            choices: Choices::default(),
            matches: BTreeMap::new(),
            kept_out: BTreeSet::new(),
        }
    }
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

struct Walked {
    path: PathBuf,
    rel: String,
    root: Option<String>,
    bundle: bool,
}

fn walk(
    dir: &Path,
    rel: &str,
    root: &str,
    out: &mut Vec<Walked>,
    go_on: &dyn Fn() -> bool,
) -> Result<(), String> {
    if !go_on() {
        return Err(CANCELLED.into());
    }
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("Could not read {}: {e}", dir.display()))?
        .flatten()
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if name.starts_with('.') || meta.file_type().is_symlink() {
            continue;
        }
        let rel = format!("{rel}/{name}");
        if meta.is_dir() && !is_app_bundle(&name) {
            walk(&path, &rel, root, out, go_on)?;
            continue;
        }
        if out.len() >= MAX_FILES {
            return Err(TOO_MANY.into());
        }
        out.push(Walked {
            bundle: meta.is_dir(),
            path,
            rel,
            root: Some(root.to_string()),
        });
    }
    Ok(())
}

fn collect(chosen: &[PathBuf], go_on: &dyn Fn() -> bool) -> Result<Vec<Walked>, String> {
    let mut out = Vec::new();
    for path in chosen {
        let meta =
            fs::metadata(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        if meta.is_dir() && !is_app_bundle(&name_of(path)) {
            walk(path, &name_of(path), &slashed(path), &mut out, go_on)?;
        } else {
            let parent = path.parent().map(name_of).unwrap_or_default();
            out.push(Walked {
                rel: format!("{parent}/{}", name_of(path)),
                bundle: meta.is_dir(),
                path: path.clone(),
                root: None,
            });
        }
    }
    Ok(out)
}

/// Looks at every chosen file. `progress` gets how many are done of how many.
pub fn scan(
    rules: &IntakeRules,
    chosen: &[PathBuf],
    owned: &[Owned],
    go_on: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<Found>, String> {
    let walked = collect(chosen, go_on)?;
    let plain = rules.plain();
    let mut found = Vec::with_capacity(walked.len());
    let total = walked.len();
    for (i, file) in walked.into_iter().enumerate() {
        if !go_on() {
            return Err(CANCELLED.into());
        }
        progress(i, total);
        let path = slashed(&file.path);
        let meta = fs::metadata(&file.path).ok();
        let bytes = meta
            .as_ref()
            .filter(|m| m.is_file())
            .map_or(0, fs::Metadata::len);
        let mut entry = Found {
            id: i as u32,
            path: path.clone(),
            rel: file.rel,
            root: file.root,
            bytes,
            modified: meta.as_ref().map_or(0, modified_unix),
            system: None,
            group: Group::Other,
            why: Why::Unused,
            detail: None,
            with: None,
        };
        if !file.bundle {
            let judged = evaluate(&plain, &entry.rel, &file.path, bytes);
            let header = judged
                .header
                .as_ref()
                .and_then(|h| h.platform_id.as_deref())
                .map(platforms::canonical_id);
            let zip = filetypes::extension_of(&entry.rel) == "zip";
            let zip_system = judged
                .inside
                .as_deref()
                .and_then(|n| rules.catalog.from_archive(n));
            let (group, why) = intake::classify(&Seen {
                verdict: judged.verdict.clone(),
                left_out: judged.left_out,
                header: header.as_deref(),
                zip: zip && judged.inside.is_some(),
                zip_system: zip_system.as_deref(),
                system_file: filetypes::is_system_file(&entry.rel),
            });
            entry.system = judged.verdict.system;
            entry.group = group;
            entry.why = why;
            if why == Why::Disagrees {
                entry.detail = header.or(zip_system);
            }
            if let Some(system) = rules.answers.get(&path) {
                entry.system = Some(system.clone());
                entry.group = Group::Certain;
                entry.why = Why::Chosen;
                entry.detail = None;
            }
        }
        found.push(entry);
    }
    group_discs(&mut found);
    attach_companions(&mut found);
    mark_duplicates(&mut found, owned, go_on)?;
    progress(total, total);
    Ok(found)
}

fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn stem_of(path: &str) -> &str {
    let name = path.rsplit_once('/').map_or(path, |(_, n)| n);
    name.rsplit_once('.').map_or(name, |(s, _)| s)
}

fn group_discs(found: &mut [Found]) {
    let by_path: BTreeMap<String, usize> = found
        .iter()
        .enumerate()
        .map(|(i, f)| (f.path.to_lowercase(), i))
        .collect();
    // Playlists first, so a playlist claims its cue files and their tracks.
    let mut order: Vec<(u8, usize)> = found
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match filetypes::extension_of(&f.path).as_str() {
            "m3u" => Some((0, i)),
            "cue" | "gdi" => Some((1, i)),
            _ => None,
        })
        .collect();
    order.sort_unstable();
    for (_, i) in order {
        let extension = filetypes::extension_of(&found[i].path);
        if found[i].bytes > MAX_DISC_FILE {
            continue;
        }
        let mut text = Vec::new();
        if fs::File::open(&found[i].path)
            .and_then(|f| f.take(MAX_DISC_FILE).read_to_end(&mut text))
            .is_err()
        {
            continue;
        }
        let folder = parent_of(&found[i].path).to_string();
        let parts: Vec<usize> =
            intake::disc_references(&extension, &String::from_utf8_lossy(&text))
                .iter()
                .filter_map(|name| by_path.get(&format!("{folder}/{name}").to_lowercase()))
                .copied()
                .filter(|part| *part != i)
                .collect();
        // A playlist of music is not a disc.
        if extension == "m3u"
            && !parts.iter().any(|p| {
                matches!(
                    filetypes::extension_of(&found[*p].path).as_str(),
                    "cue" | "gdi" | "chd" | "iso" | "bin"
                )
            })
        {
            continue;
        }
        // A cue sheet of music (it names only MP3 or FLAC files) is not a disc either.
        if extension == "cue"
            && !parts.is_empty()
            && parts
                .iter()
                .all(|p| filetypes::is_playable_audio(&filetypes::extension_of(&found[*p].path)))
        {
            continue;
        }
        let head = found[i].with.map_or(i, |w| w as usize);
        let mut members = vec![i];
        members.extend(parts);
        let system = members.iter().find_map(|m| found[*m].system.clone());
        for m in members {
            found[m].group = Group::Disc;
            found[m].why = Why::DiscSet;
            found[m].detail = None;
            if found[m].system.is_none() {
                found[m].system.clone_from(&system);
            }
            if m != head {
                found[m].with = Some(head as u32);
            }
        }
    }
}

fn attach_companions(found: &mut [Found]) {
    let games: BTreeMap<(String, String), u32> = found
        .iter()
        .rev()
        .filter(|f| matches!(f.group, Group::Certain | Group::Likely | Group::NeedsYou))
        .map(|f| {
            (
                (
                    parent_of(&f.path).to_string(),
                    stem_of(&f.path).to_lowercase(),
                ),
                f.id,
            )
        })
        .collect();
    for f in found.iter_mut().filter(|f| f.group == Group::Other) {
        if !intake::is_companion_type(&filetypes::extension_of(&f.path)) {
            continue;
        }
        let key = (
            parent_of(&f.path).to_string(),
            stem_of(&f.path).to_lowercase(),
        );
        if let Some(game) = games.get(&key) {
            f.why = Why::Companion;
            f.with = Some(*game);
        }
    }
}

fn mark_duplicates(
    found: &mut [Found],
    owned: &[Owned],
    go_on: &dyn Fn() -> bool,
) -> Result<(), String> {
    let candidate = |f: &Found| {
        matches!(
            f.group,
            Group::Certain | Group::Likely | Group::NeedsYou | Group::SystemFile
        ) && f.bytes > 0
    };
    let mut sizes: BTreeMap<u64, u32> = BTreeMap::new();
    for f in found.iter().filter(|f| candidate(f)) {
        *sizes.entry(f.bytes).or_default() += 1;
    }
    let mut known: BTreeMap<String, String> = BTreeMap::new();
    for o in owned.iter().filter(|o| sizes.contains_key(&o.bytes)) {
        if !go_on() {
            return Err(CANCELLED.into());
        }
        let sha = o
            .sha256
            .clone()
            .or_else(|| sha256_file_if_exists(&o.path).2);
        if let Some(sha) = sha {
            known.entry(sha).or_insert_with(|| o.label.clone());
        }
    }
    let owned_sizes: BTreeSet<u64> = owned.iter().map(|o| o.bytes).collect();
    for f in found.iter_mut().filter(|f| candidate(f)) {
        if sizes.get(&f.bytes) < Some(&2) && !owned_sizes.contains(&f.bytes) {
            continue;
        }
        if !go_on() {
            return Err(CANCELLED.into());
        }
        let Some(sha) = sha256_file_if_exists(Path::new(&f.path)).2 else {
            continue;
        };
        if let Some(place) = known.get(&sha) {
            f.group = Group::AlreadyHave;
            f.why = Why::Duplicate;
            f.detail = Some(place.clone());
        } else {
            known.insert(sha, f.rel.clone());
        }
    }
    Ok(())
}

/// The folder a system's games go in: the one the library already uses, else one named after the system.
pub fn system_folder(catalog: &Catalog, library: &Path, system: &str) -> String {
    let mut names: Vec<String> = fs::read_dir(library)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
        .into_iter()
        .find(|n| catalog.folder_system(n).as_deref() == Some(system))
        .unwrap_or_else(|| system.to_string())
}

/// Whether the rules alone would file the contents of `path` as `system` once it is known as `rel`.
fn would_say(plain: &ScanRules, rel: &str, path: &Path, bytes: u64, system: &str) -> bool {
    evaluate(plain, rel, path, bytes).verdict.system.as_deref() == Some(system)
}

/// The path of a found file inside its chosen folder.
fn in_root(f: &Found) -> Option<String> {
    let root = f.root.as_deref()?;
    f.path
        .strip_prefix(root)
        .map(|r| r.trim_start_matches('/').to_string())
}

/// What the decisions would do. `library` is the destination folder, when anything is copied or moved.
pub fn plan(
    rules: &IntakeRules,
    found: &[Found],
    decisions: &[Decision],
    destination: Option<(&Destination, &Path)>,
) -> Result<ImportPlan, String> {
    let plain = rules.plain();
    let by_id: BTreeMap<u32, &Found> = found.iter().map(|f| (f.id, f)).collect();
    // What goes with a ticked file goes the same way.
    let mut wanted: BTreeMap<u32, Decision> = BTreeMap::new();
    for d in decisions {
        wanted.insert(d.id, d.clone());
    }
    for d in decisions {
        for f in found.iter().filter(|f| f.with == Some(d.id)) {
            let system = d.system.clone();
            wanted.entry(f.id).or_insert(Decision {
                id: f.id,
                handling: d.handling,
                system,
            });
        }
    }
    let mut steps = Vec::new();
    let mut refused = Vec::new();
    // Names this import gives out, so two of its own files do not take the same one.
    let mut taken: BTreeMap<String, String> = BTreeMap::new();
    let mut bytes_to_write = 0;
    // Games first, so a companion can follow its game's folder and name.
    let mut order: Vec<&Decision> = wanted.values().collect();
    order.sort_by_key(|d| {
        (
            by_id.get(&d.id).is_some_and(|f| f.why == Why::Companion),
            d.id,
        )
    });
    for d in order {
        let f = *by_id
            .get(&d.id)
            .ok_or("The list has changed. Look through the files again.")?;
        let companion = f.why == Why::Companion;
        let game = f.with.and_then(|w| by_id.get(&w).copied());
        let system = d
            .system
            .as_deref()
            .map(platforms::canonical_id)
            .or_else(|| f.system.clone())
            .or_else(|| game.filter(|_| companion).and_then(|g| g.system.clone()));
        let mut refuse = |reason: &str| {
            refused.push(Refusal {
                id: f.id,
                path: f.path.clone(),
                reason: reason.to_string(),
            });
        };
        if Path::new(&f.path).is_dir() {
            refuse("That is a program, not a game.");
            continue;
        }
        let source = Path::new(&f.path);
        if d.handling == Handling::Link {
            let Some(rel) = in_root(f) else {
                refuse("Only files inside a chosen folder can be left in place.");
                continue;
            };
            let remember = !companion
                && system
                    .as_deref()
                    .is_some_and(|s| !would_say(&plain, &rel, source, f.bytes, s));
            steps.push(Step {
                id: f.id,
                from: f.path.clone(),
                handling: d.handling,
                system,
                to: rel,
                root: f.root.clone(),
                bytes: f.bytes,
                renamed: false,
                already: false,
                remember,
            });
            continue;
        }
        let Some((_, library)) = destination else {
            return Err("Choose a library folder for the copied games.".into());
        };
        if f.group == Group::Disc {
            refuse("Disc files stay together: for now they can only be left in place.");
            continue;
        }
        let name = name_of(source);
        let (folder, wanted_name) = if companion {
            // Beside its game, under its game's new name.
            let Some(step) = game.and_then(|g| steps.iter().find(|s: &&Step| s.id == g.id)) else {
                refuse("Its game is not being brought in.");
                continue;
            };
            let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
            (
                parent_of(&step.to).to_string(),
                format!("{}.{extension}", stem_of(&step.to)),
            )
        } else if f.group == Group::SystemFile && system.is_none() {
            ("bios".to_string(), name.clone())
        } else {
            let Some(system) = system.as_deref() else {
                refuse("Choose a system first.");
                continue;
            };
            (system_folder(&rules.catalog, library, system), name.clone())
        };
        let Some(sha) = sha256_file_if_exists(source).2 else {
            refuse("The file could not be read.");
            continue;
        };
        let mut n = 1;
        let (to, already) = loop {
            let candidate = transfer::numbered(&wanted_name, n);
            let rel = format!("{folder}/{candidate}");
            let on_disk = library.join(&rel);
            match taken.get(&rel.to_lowercase()) {
                Some(other) if *other == sha => break (rel, true),
                Some(_) => {}
                None if fs::symlink_metadata(&on_disk).is_err() => break (rel, false),
                None if sha256_file_if_exists(&on_disk).2.as_deref() == Some(&sha) => {
                    break (rel, true);
                }
                None => {}
            }
            n += 1;
        };
        taken.insert(to.to_lowercase(), sha);
        if !already {
            bytes_to_write += f.bytes;
        }
        let remember = !companion
            && system
                .as_deref()
                .is_some_and(|s| !would_say(&plain, &to, source, f.bytes, s));
        steps.push(Step {
            id: f.id,
            from: f.path.clone(),
            handling: d.handling,
            system,
            renamed: n > 1,
            to,
            root: None,
            bytes: f.bytes,
            already,
            remember,
        });
    }
    let kept_out = kept_out(&plain, found, &steps);
    steps.sort_by_key(|s| s.id);
    refused.sort_by_key(|r| r.id);
    let destination_used =
        destination.filter(|_| steps.iter().any(|s| s.handling != Handling::Link));
    let mut plan = ImportPlan {
        token: String::new(),
        destination: destination_used.map(|(d, _)| d.clone()),
        folder: destination_used.map(|(_, path)| slashed(path)),
        steps,
        refused,
        kept_out,
        bytes_to_write,
    };
    plan.token = token(&plan, found);
    Ok(plan)
}

/// What a linked folder would list but the user did not leave in place: not taken, copied or moved.
fn kept_out(plain: &ScanRules, found: &[Found], steps: &[Step]) -> Vec<KeptOut> {
    let linked: BTreeSet<&str> = steps
        .iter()
        .filter(|s| s.handling == Handling::Link)
        .filter_map(|s| s.root.as_deref())
        .collect();
    let stay: BTreeSet<u32> = steps
        .iter()
        .filter(|s| s.handling == Handling::Link)
        .map(|s| s.id)
        .collect();
    found
        .iter()
        .filter(|f| !stay.contains(&f.id))
        .filter_map(|f| {
            let root = f.root.as_deref().filter(|r| linked.contains(r))?;
            let rel_path = in_root(f)?;
            let listed = evaluate(plain, &rel_path, Path::new(&f.path), f.bytes)
                .left_out
                .is_none();
            listed.then(|| KeptOut {
                root: root.to_string(),
                rel_path,
            })
        })
        .collect()
}

fn token(plan: &ImportPlan, found: &[Found]) -> String {
    let by_id: BTreeMap<u32, &Found> = found.iter().map(|f| (f.id, f)).collect();
    let mut text = format!("{:?}{:?}{:?}", plan.destination, plan.folder, plan.kept_out);
    for step in &plan.steps {
        let seen = by_id.get(&step.id).map(|f| (f.bytes, f.modified));
        text.push_str(&format!("\n{step:?}{seen:?}"));
    }
    identity::compute_identity(text.as_bytes(), None).raw_sha256
}
