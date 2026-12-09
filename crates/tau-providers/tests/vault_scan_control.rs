use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tau_engine::{
    library_source::{LibrarySourceAdapter, LibrarySourceConfig, LibrarySourceKind},
    staging::ApprovedTempRoot,
};
use tau_providers::{
    LocalVaultAdapter, LocalVaultWalkProgress, ScanRules, VAULT_SCAN_CANCELLED, VaultScanControl,
};

fn make_local_config(root: &Path) -> LibrarySourceConfig {
    LibrarySourceConfig {
        id: "local-test-vault".into(),
        kind: LibrarySourceKind::LocalVault,
        name: "Test Vault".into(),
        location: root.to_string_lossy().into_owned(),
        enabled: true,
        capabilities: LocalVaultAdapter.capabilities(),
    }
}

fn seed_nested_vault(root: &ApprovedTempRoot) -> std::path::PathBuf {
    let gba_dir = root.resolve_rel(Path::new("vault/gba")).unwrap();
    let gba_sub = root.resolve_rel(Path::new("vault/gba/hacks")).unwrap();
    let snes_dir = root.resolve_rel(Path::new("vault/snes")).unwrap();
    let hidden_dir = root.resolve_rel(Path::new("vault/.hidden")).unwrap();

    fs::create_dir_all(&gba_sub).unwrap();
    fs::create_dir_all(&snes_dir).unwrap();
    fs::create_dir_all(&hidden_dir).unwrap();

    fs::write(gba_dir.join("Golden Sun.gba"), b"GBA_GOLDEN!").unwrap(); // 11 bytes
    fs::write(gba_sub.join("Mario Hack.gba"), b"HACK1").unwrap(); // 5 bytes
    fs::write(snes_dir.join("Chrono.sfc"), b"CHRONO").unwrap(); // 6 bytes
    fs::write(snes_dir.join("readme.txt"), b"ignore me").unwrap();
    fs::write(hidden_dir.join("Ignored.gb"), b"HIDDEN").unwrap();

    root.resolve_rel(Path::new("vault")).unwrap()
}

#[test]
fn list_items_with_progress_tracks_top_dirs_roms_and_bytes_for_nested_folders() {
    let root = ApprovedTempRoot::new_in_system_temp("vault-progress").unwrap();
    let vault_path = seed_nested_vault(&root);
    let cfg = make_local_config(&vault_path);

    let mut snapshots: Vec<LocalVaultWalkProgress> = Vec::new();
    let items = LocalVaultAdapter
        .list_items_with_progress(&cfg, None, &ScanRules::default(), |p| {
            snapshots.push(p.clone())
        })
        .expect("scan should succeed");

    assert_eq!(items.len(), 3);
    assert_eq!(items[0].rel_path, "gba/Golden Sun.gba");
    assert_eq!(items[1].rel_path, "gba/hacks/Mario Hack.gba");
    assert_eq!(items[2].rel_path, "snes/Chrono.sfc");

    assert!(
        snapshots.len() >= 3,
        "expected initial + per-top-dir forced snapshots, got {}",
        snapshots.len()
    );

    let first = snapshots.first().unwrap();
    assert_eq!(first.top_dirs_total, 2);
    assert_eq!(first.top_dirs_done, 0);
    assert_eq!(first.dirs_scanned, 1);

    let last = snapshots.last().unwrap();
    assert_eq!(last.top_dirs_total, 2);
    assert_eq!(last.top_dirs_done, 2);
    assert_eq!(last.roms_found, 3);
    assert_eq!(last.bytes_found, 22);
    assert!(last.files_seen >= 4);
    assert!(last.dirs_scanned >= 4);

    // Ensure progress counters never move backwards across emitted snapshots.
    for win in snapshots.windows(2) {
        assert!(win[1].top_dirs_done >= win[0].top_dirs_done);
        assert!(win[1].roms_found >= win[0].roms_found);
        assert!(win[1].bytes_found >= win[0].bytes_found);
    }
}

#[test]
fn vault_scan_control_pauses_blocks_and_resumes_from_background_thread() {
    let root = ApprovedTempRoot::new_in_system_temp("vault-pause-resume").unwrap();
    let vault_path = seed_nested_vault(&root);
    let cfg = make_local_config(&vault_path);

    let ctrl = Arc::new(VaultScanControl::new());
    let ctrl_worker = Arc::clone(&ctrl);
    let finished = Arc::new(AtomicBool::new(false));
    let finished_worker = Arc::clone(&finished);

    let (paused_tx, paused_rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let mut paused_once = false;
        let res = LocalVaultAdapter.list_items_with_progress(
            &cfg,
            Some(&ctrl_worker),
            &ScanRules::default(),
            |_| {
                if !paused_once {
                    paused_once = true;
                    ctrl_worker.set_paused(true);
                    let _ = paused_tx.send(());
                }
            },
        );
        finished_worker.store(true, Ordering::Release);
        res
    });

    paused_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("worker should emit initial progress and pause");
    assert!(ctrl.is_paused());

    // Give the worker thread a moment to hit `wait_if_paused` and verify it stays blocked.
    thread::sleep(Duration::from_millis(60));
    assert!(
        !finished.load(Ordering::Acquire),
        "scan must remain blocked while paused"
    );

    ctrl.set_paused(false);
    assert!(!ctrl.is_paused());

    let items = handle
        .join()
        .expect("worker thread should not panic")
        .expect("resumed scan should complete cleanly");
    assert!(finished.load(Ordering::Acquire));
    assert_eq!(items.len(), 3);
}

#[test]
fn vault_scan_control_cancel_aborts_running_or_paused_scan_with_sentinel() {
    let root = ApprovedTempRoot::new_in_system_temp("vault-cancel").unwrap();
    let vault_path = seed_nested_vault(&root);
    let cfg = make_local_config(&vault_path);

    // 1. Cancelling mid-scan from progress callback aborts with VAULT_SCAN_CANCELLED.
    let ctrl = Arc::new(VaultScanControl::new());
    let err = LocalVaultAdapter
        .list_items_with_progress(&cfg, Some(&ctrl), &ScanRules::default(), |_| {
            ctrl.cancel();
        })
        .expect_err("cancelled scan must return Err");
    assert_eq!(err, VAULT_SCAN_CANCELLED);
    assert!(ctrl.is_cancelled());
    // Cancelled state is terminal: set_paused(false) does not un-cancel.
    ctrl.set_paused(false);
    assert!(ctrl.is_cancelled());

    // 2. Cancelling while paused on a background thread unblocks and returns VAULT_SCAN_CANCELLED.
    let ctrl_paused = Arc::new(VaultScanControl::new());
    ctrl_paused.set_paused(true);
    let ctrl_worker = Arc::clone(&ctrl_paused);
    let cfg_clone = cfg.clone();

    let handle = thread::spawn(move || {
        LocalVaultAdapter.list_items_with_progress(
            &cfg_clone,
            Some(&ctrl_worker),
            &ScanRules::default(),
            |_| {},
        )
    });

    thread::sleep(Duration::from_millis(40));
    ctrl_paused.cancel();

    let err2 = handle
        .join()
        .expect("worker thread should exit cleanly")
        .expect_err("cancelled paused scan must return Err");
    assert_eq!(err2, VAULT_SCAN_CANCELLED);
}
