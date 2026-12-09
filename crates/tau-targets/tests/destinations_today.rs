//! Records where the target drivers put a ROM when the card says nothing about the core (D-035).

use std::path::Path;
use tau_engine::device::DeviceKind;
use tau_targets::driver_for;

#[test]
fn fallback_destinations_are_unchanged() {
    let card = Path::new("/nonexistent-card");
    let at = |d: DeviceKind, platform: &str| {
        driver_for(d)
            .resolve_rom_destination(card, "x.Y", platform)
            .map(|r| (r.base_rel, r.user_chooses_folder))
    };
    let pocket = DeviceKind::AnaloguePocket;
    assert_eq!(at(pocket, "gba"), Some(("Assets/gba/common".into(), false)));
    assert_eq!(at(pocket, "ps1"), Some(("Assets/psx/common".into(), false)));
    assert_eq!(at(pocket, "spectrumdeck"), None);
    let bub = DeviceKind::GameBub;
    assert_eq!(at(bub, "gba"), Some(("roms/gba".into(), true)));
    assert_eq!(at(bub, "MegaDrive"), Some(("roms/genesis".into(), true)));
    assert_eq!(
        at(bub, "spectrumdeck"),
        Some(("roms/spectrumdeck".into(), true))
    );
}
