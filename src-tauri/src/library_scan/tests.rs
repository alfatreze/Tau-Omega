//! Scans of real folders in a temporary place.

use super::*;
use std::{path::PathBuf, time::SystemTime};
use tau_engine::{library_source::LibrarySourceKind, staging::ApprovedTempRoot};
use tau_host::HostStore;

struct Folder {
    root: ApprovedTempRoot,
    state: HostState,
    source: LibrarySourceConfig,
}

impl Folder {
    fn new(name: &str) -> Self {
        let root = ApprovedTempRoot::new_in_system_temp(name).unwrap();
        let source: LibrarySourceConfig = serde_json::from_value(serde_json::json!({
            "id": "s", "kind": "local_vault", "name": "Games",
            "location": root.path().to_string_lossy(), "enabled": true,
            "capabilities": {"offline_available": true, "supports_collections": false,
                "supports_saves_sync": false, "requires_auth": false}
        }))
        .unwrap();
        assert_eq!(source.kind, LibrarySourceKind::LocalVault);
        let state = HostState::new(HostStore::open_in_memory().unwrap());
        state.store.library_source_upsert(&source).unwrap();
        Self {
            root,
            state,
            source,
        }
    }

    /// Writes a file last changed `ago` seconds ago.
    fn put(&self, rel: &str, bytes: &[u8], ago: u64) -> PathBuf {
        let path = self.root.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        let when = SystemTime::now() - Duration::from_secs(ago);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(when)
            .unwrap();
        path
    }

    fn scan(&self, options: ScanOptions) -> Result<Vec<VaultItemRecord>, TauError> {
        run(
            &self.state,
            &self.source,
            options,
            &VaultScanControl::new(),
            |_| {},
        )
    }

    /// Scans and gives how many files had their fingerprints taken.
    fn read_in(&self, options: ScanOptions) -> u64 {
        let mut read = 0;
        run(
            &self.state,
            &self.source,
            options,
            &VaultScanControl::new(),
            |stage| {
                if let Stage::Fingerprints { files, .. } = stage {
                    read = files.1;
                }
            },
        )
        .unwrap();
        read
    }
}

const FINGERPRINTS: ScanOptions = ScanOptions {
    fingerprints: true,
    fresh: false,
    accept_fewer: false,
};

/// A Mega Drive game only its header can file.
fn mega_drive() -> Vec<u8> {
    let mut rom = vec![0u8; 1024];
    rom[0x100..0x110].copy_from_slice(b"SEGA MEGA DRIVE ");
    rom[0x150..0x15b].copy_from_slice(b"SOME GAME  ");
    rom[0x180..0x18e].copy_from_slice(b"GM 00001009-00");
    rom
}

#[cfg(unix)]
#[test]
fn an_unchanged_folder_is_scanned_again_without_opening_a_file() {
    use std::os::unix::fs::PermissionsExt;
    let folder = Folder::new("scan-unopened");
    let game = folder.put("loose/some.md", &mega_drive(), 100);
    folder.put("gb/A.gb", b"a game", 100);
    let first = folder.scan(FINGERPRINTS).unwrap();
    let filed = first.iter().find(|i| i.rel_path == "loose/some.md").unwrap();
    assert_eq!(filed.platform_id.as_deref(), Some("genesis"));
    assert!(filed.raw_sha256.is_some());

    // Now nothing can be opened: only what was kept can file it.
    for path in [&game, &folder.root.path().join("gb/A.gb")] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(fs::File::open(path).is_err(), "run as a normal user");
    }
    let quick = folder.scan(ScanOptions::default()).unwrap();
    let same = |items: &[VaultItemRecord]| -> Vec<_> {
        items
            .iter()
            .map(|i| (i.rel_path.clone(), i.platform_id.clone(), i.raw_sha256.clone(), i.internal_id.clone()))
            .collect()
    };
    assert_eq!(same(&quick), same(&first), "a quick scan keeps the fingerprints");

    // Asked to read everything again, it has to open them.
    let fresh = folder
        .scan(ScanOptions {
            fresh: true,
            accept_fewer: true,
            ..ScanOptions::default()
        })
        .unwrap();
    assert!(fresh.iter().all(|i| i.raw_sha256.is_none()));
}

#[test]
fn only_new_and_changed_files_are_read_and_the_rules_apply_afresh() {
    let folder = Folder::new("scan-changed");
    for name in ["A", "B", "C"] {
        folder.put(&format!("gb/{name}.gb"), name.as_bytes(), 100);
    }
    assert_eq!(folder.read_in(FINGERPRINTS), 3);
    assert_eq!(folder.read_in(FINGERPRINTS), 0);

    // The same size with another date is another file.
    folder.put("gb/B.gb", b"Z", 50);
    folder.put("gb/D.gb", b"D", 100);
    assert_eq!(folder.read_in(FINGERPRINTS), 2);
    let b = folder.scan(ScanOptions::default()).unwrap().remove(1);
    assert_eq!(
        b.raw_sha256,
        Some(identity::compute_identity(b"Z", None).raw_sha256)
    );

    // Changed just now: its date could hide another change, so it is read every time.
    folder.put("gb/E.gb", b"E", 0);
    for _ in 0..2 {
        assert_eq!(folder.read_in(FINGERPRINTS), 1);
    }

    // What the user says about a system holds at once, and the fingerprint with it.
    folder
        .state
        .store
        .file_system_choice_set("s", "gb/A.gb", Some("gbc"))
        .unwrap();
    let a = folder.scan(ScanOptions::default()).unwrap().remove(0);
    assert_eq!(a.platform_id.as_deref(), Some("gbc"));
    assert!(a.raw_sha256.is_some());
}

#[test]
fn a_system_that_strips_a_header_takes_the_fingerprint_again() {
    let folder = Folder::new("scan-header");
    let dump = vec![1u8; 1024 * 8 + 512];
    folder.put("gb/dump.sfc", &dump, 100);
    folder
        .state
        .store
        .file_system_choice_set("s", "gb/dump.sfc", Some("gb"))
        .unwrap();
    let one = folder.scan(FINGERPRINTS).unwrap().remove(0);
    assert_eq!(one.normalized_sha256, one.raw_sha256);
    folder
        .state
        .store
        .file_system_choice_set("s", "gb/dump.sfc", Some("snes"))
        .unwrap();
    let quick = folder.scan(ScanOptions::default()).unwrap().remove(0);
    assert_eq!(quick.raw_sha256, None, "the old one would be wrong now");
    let again = folder.scan(FINGERPRINTS).unwrap().remove(0);
    let right = identity::compute_identity(&dump, Some("snes"));
    assert_eq!(again.normalized_sha256, Some(right.normalized_sha256));
}

#[test]
fn a_folder_that_suddenly_is_empty_is_asked_about() {
    let folder = Folder::new("scan-empty");
    for n in 0..30 {
        folder.put(&format!("gb/{n:02}.gb"), &[n], 100);
    }
    assert_eq!(folder.scan(ScanOptions::default()).unwrap().len(), 30);
    let count = || listed(&folder.state, "s").unwrap().len();
    for n in 0..16 {
        fs::remove_file(folder.root.path().join(format!("gb/{n:02}.gb"))).unwrap();
    }
    let refused = folder.scan(ScanOptions::default()).unwrap_err();
    assert_eq!(refused.code, ErrorCode::LibraryShrank);
    assert!(refused.message.contains("had 30 games"), "{}", refused.message);
    assert_eq!(count(), 30);
    let yes = ScanOptions {
        accept_fewer: true,
        ..ScanOptions::default()
    };
    assert_eq!(folder.scan(yes).unwrap().len(), 14);
    // A small change in a small folder is nothing to ask about; an empty one always is.
    fs::remove_file(folder.root.path().join("gb/20.gb")).unwrap();
    assert_eq!(folder.scan(ScanOptions::default()).unwrap().len(), 13);
    fs::remove_dir_all(folder.root.path().join("gb")).unwrap();
    assert!(folder.scan(ScanOptions::default()).is_err());
    assert_eq!(count(), 13);
}

#[test]
fn a_cancelled_scan_changes_no_list_and_keeps_the_fingerprints_it_took() {
    let folder = Folder::new("scan-cancel");
    for n in 0..40 {
        folder.put(&format!("gb/{n:02}.gb"), &[n; 64], 100);
    }
    let control = VaultScanControl::new();
    let stopped = run(&folder.state, &folder.source, FINGERPRINTS, &control, |stage| {
        if let Stage::Fingerprints { files, .. } = stage
            && files.0 >= 3
        {
            control.cancel();
        }
    });
    assert_eq!(stopped.unwrap_err().code, ErrorCode::Cancelled);
    assert!(listed(&folder.state, "s").unwrap().is_empty());
    let kept = folder.state.store.file_facts("s").unwrap();
    assert!(kept.len() >= 3);
    assert!(kept.values().all(|f| f.identity.is_some()));
}
