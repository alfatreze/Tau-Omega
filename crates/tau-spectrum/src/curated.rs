//! Curated metadata (`details` strings) and per-game `CTL1` control profiles for classic ZX Spectrum titles.

use crate::{
    catalog::sort_alias,
    controls::{
        self, BindBehavior, BindKind, ControlBind, ControlScheme, GameControls, MacroStep,
        RadialSlot, default_layer_binds,
    },
};

/// Curated concise Pocket Game Details copy and ready-to-play `CTL1` profile for a known ZX Spectrum game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CuratedGame {
    pub details: &'static str,
    pub controls: GameControls,
}

fn normalize_key(title: &str) -> String {
    sort_alias(title)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn dual_scheme(primary: GameControls, secondary: GameControls) -> GameControls {
    let mut out = primary;
    if let Some(sec) = secondary.schemes.into_iter().next() {
        out.schemes.push(sec);
    }
    out
}

fn with_radial(mut ctl: GameControls, slots: &[(&str, ControlBind)]) -> GameControls {
    ctl.radial = slots
        .iter()
        .map(|(label, bind)| RadialSlot {
            label: (*label).to_string(),
            bind: *bind,
        })
        .collect();
    ctl
}

fn common_radial(primary: GameControls) -> GameControls {
    with_radial(
        primary,
        &[
            ("1", ControlBind::zx(15)),
            ("2", ControlBind::zx(16)),
            ("3", ControlBind::zx(17)),
            ("4", ControlBind::zx(18)),
            ("Enter", ControlBind::zx(30)),
            ("Space", ControlBind::zx(35)),
        ],
    )
}

fn macadam_bumper_controls() -> GameControls {
    // Macadam Bumper default ZX controls:
    // C = insert coin, N = players, CAPS SHIFT = left flipper, SPACE = right flipper, both flippers = plunger.
    let pinball = ControlScheme {
        name: "Pinball".into(),
        bindings: [
            ControlBind::zx(3),    // Up -> C (Insert Coin)
            ControlBind::zx(38),   // Down -> N (Players)
            ControlBind::zx(0),    // Left -> CAPS SHIFT (Left Flipper)
            ControlBind::zx(35),   // Right -> SPACE (Right Flipper)
            ControlBind::zx(35),   // A -> SPACE (Right Flipper)
            ControlBind::zx(0),    // B -> CAPS SHIFT (Left Flipper)
            ControlBind::zx(3),    // X -> C (Insert Coin)
            ControlBind::zx(38),   // Y -> N (Players)
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE (Right Flipper)
        ],
    };
    let kempston = controls::preset_kempston()
        .schemes
        .into_iter()
        .next()
        .unwrap();
    GameControls {
        default_scheme: 0,
        schemes: vec![pinball, kempston],
        layer_binds: [
            ControlBind::zx(3),  // A -> C (Coin)
            ControlBind::zx(38), // B -> N (Players)
            ControlBind::zx(30), // X -> ENTER
            ControlBind::zx(25), // Y -> P (Pause/Hi-score)
        ],
        macro_steps: vec![
            MacroStep {
                code: 3, // C: insert coin
                flags: 0,
                hold_ms: 120,
                gap_ms: 120,
            },
            MacroStep {
                code: 38, // N: 1 player
                flags: 0,
                hold_ms: 120,
                gap_ms: 0,
            },
        ],
        radial: vec![
            RadialSlot {
                bind: ControlBind::zx(3),
                label: "Coin".into(),
            },
            RadialSlot {
                bind: ControlBind::zx(38),
                label: "Players".into(),
            },
            RadialSlot {
                bind: ControlBind::zx(0),
                label: "L-Flip".into(),
            },
            RadialSlot {
                bind: ControlBind::zx(35),
                label: "R-Flip".into(),
            },
            RadialSlot {
                bind: ControlBind::zx(30),
                label: "Enter".into(),
            },
            RadialSlot {
                bind: ControlBind::zx(15),
                label: "1".into(),
            },
            RadialSlot {
                bind: ControlBind::zx(16),
                label: "2".into(),
            },
            RadialSlot {
                bind: ControlBind::zx(25),
                label: "Pause".into(),
            },
        ],
    }
}

fn manic_miner_controls() -> GameControls {
    // Matthew Smith's 48K layout: O/P = left/right, SPACE = jump, A = pause, H = music toggle.
    let keys = ControlScheme {
        name: "Keys".into(),
        bindings: [
            ControlBind::zx(35),   // Up -> SPACE (Jump)
            ControlBind::zx(5),    // Down -> A (Pause)
            ControlBind::zx(26),   // Left -> O
            ControlBind::zx(25),   // Right -> P
            ControlBind::zx(35),   // A -> SPACE (Jump)
            ControlBind::zx(30),   // B -> ENTER
            ControlBind::zx(34),   // X -> H (Music)
            ControlBind::zx(5),    // Y -> A (Pause)
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE (Jump)
        ],
    };
    let kempston = controls::preset_kempston()
        .schemes
        .into_iter()
        .next()
        .unwrap();
    with_radial(
        GameControls {
            default_scheme: 0,
            schemes: vec![keys, kempston],
            layer_binds: default_layer_binds(),
            macro_steps: vec![MacroStep {
                code: 30, // ENTER starts game
                flags: 0,
                hold_ms: 100,
                gap_ms: 0,
            }],
            radial: Vec::new(),
        },
        &[
            ("Start", ControlBind::zx(30)),
            ("Jump", ControlBind::zx(35)),
            ("Pause", ControlBind::zx(5)),
            ("Music", ControlBind::zx(34)),
            ("1", ControlBind::zx(15)),
            ("0", ControlBind::zx(20)),
        ],
    )
}

fn zaxxon_controls() -> GameControls {
    // U.S. Gold ZX Zaxxon default keys: Z=Climb, Q=Dive, I=Left, P=Right, N=Fire.
    let keys = ControlScheme {
        name: "Zaxxon".into(),
        bindings: [
            ControlBind::zx(1),    // Up -> Z (Climb)
            ControlBind::zx(10),   // Down -> Q (Dive)
            ControlBind::zx(27),   // Left -> I
            ControlBind::zx(25),   // Right -> P
            ControlBind::zx(38),   // A -> N (Fire)
            ControlBind::zx(30),   // B -> ENTER
            ControlBind::zx(15),   // X -> 1
            ControlBind::zx(16),   // Y -> 2
            ControlBind::radial(), // L -> Quick Wheel
            ControlBind::zx(35),   // R -> SPACE
        ],
    };
    let kempston = controls::preset_kempston()
        .schemes
        .into_iter()
        .next()
        .unwrap();
    with_radial(
        GameControls {
            default_scheme: 0,
            schemes: vec![keys, kempston],
            layer_binds: default_layer_binds(),
            macro_steps: Vec::new(),
            radial: Vec::new(),
        },
        &[
            ("1", ControlBind::zx(15)),
            ("2", ControlBind::zx(16)),
            ("Fire", ControlBind::zx(38)),
            ("Enter", ControlBind::zx(30)),
            ("Space", ControlBind::zx(35)),
        ],
    )
}

fn kempston_plus_qaop() -> GameControls {
    common_radial(dual_scheme(
        controls::preset_kempston(),
        controls::preset_qaop_space(),
    ))
}

fn kempston_plus_opqa_m() -> GameControls {
    common_radial(dual_scheme(
        controls::preset_kempston(),
        controls::preset_opqa_m(),
    ))
}

fn sinclair1_plus_qaop() -> GameControls {
    common_radial(dual_scheme(
        controls::preset_sinclair1(),
        controls::preset_qaop_space(),
    ))
}

fn cursor_plus_kempston() -> GameControls {
    common_radial(dual_scheme(
        controls::preset_cursor(),
        controls::preset_kempston(),
    ))
}

fn qaop_plus_kempston() -> GameControls {
    common_radial(dual_scheme(
        controls::preset_qaop_space(),
        controls::preset_kempston(),
    ))
}

/// Looks up curated game details and control mappings by normalized ZX Spectrum title.
pub fn lookup(title: &str) -> Option<CuratedGame> {
    let key = normalize_key(title);
    let (details, controls) = match key.as_str() {
        "macadam bumper" => (
            "ERE Informatique (1985). Classic 48K pinball table with customizable bumpers, multi-level flippers, and ball physics.",
            macadam_bumper_controls(),
        ),
        "manic miner" => (
            "Bug-Byte / Matthew Smith (1983). Iconic 48K 20-cavern platformer guiding Miner Willy past hazards before air runs out.",
            manic_miner_controls(),
        ),
        "dynamite dan" => (
            "Mirrorsoft / Rod Bowkett (1985). 48K mansion platform-adventure collecting dynamite sticks to crack Dr. Blitzen's safe.",
            kempston_plus_qaop(),
        ),
        "zaxxon" | "zaxxon 2" => (
            "U.S. Gold / Datasoft (1985). Isometric 48K arcade shooter flying over fortress walls, fuel tanks, and defense turrets.",
            zaxxon_controls(),
        ),
        "auf wiedersehen monty" => (
            "Gremlin Graphics (1987). Globetrotting 48K/128K platformer as Monty Mole escapes across Europe collecting cash.",
            kempston_plus_qaop(),
        ),
        "chase h q" | "chase hq" => (
            "Ocean Software / Taito (1989). High-speed 128K arcade pursuit racer ramming fleeing criminals before time expires.",
            kempston_plus_qaop(),
        ),
        "cybernoid" => (
            "Hewson Consultants (1988). Flip-screen arcade shooter piloting an armed Cybernoid craft through pirate asteroid bases.",
            kempston_plus_qaop(),
        ),
        "f 16 combat pilot" | "f16 combat pilot" => (
            "Digital Integration (1989). Deep multi-theatre 48K/128K F-16 combat flight simulator with radar, HUD, and tactical missions.",
            kempston_plus_qaop(),
        ),
        "jack the nipper" => (
            "Gremlin Graphics (1986). Mischievous 48K arcade adventure causing maximum havoc around town without getting caught.",
            kempston_plus_qaop(),
        ),
        "lotus esprit turbo challenge" => (
            "Gremlin Graphics (1990). 128K split-screen turbo arcade racer tearing across varied circuit and weather stages.",
            kempston_plus_qaop(),
        ),
        "space crusade" => (
            "Gremlin Graphics (1992). 128K turn-based tactical squad strategy adapting the Games Workshop sci-fi board game.",
            kempston_plus_qaop(),
        ),
        "jetpac" | "jet pac" => (
            "Ultimate Play the Game (1983). 16K/48K jetpack arcade classic assembling and fueling a rocket under alien fire.",
            kempston_plus_qaop(),
        ),
        "atic atac" => (
            "Ultimate Play the Game (1983). Top-down 48K haunted-castle arcade adventure hunting the Golden Key of ACG.",
            kempston_plus_qaop(),
        ),
        "jet set willy" => (
            "Software Projects (1984). Sprawling 48K mansion platformer collecting scattered items after a wild house party.",
            qaop_plus_kempston(),
        ),
        "sabre wulf" => (
            "Ultimate Play the Game (1984). Jungle maze arcade adventure recovering the four pieces of a shattered amulet.",
            kempston_plus_qaop(),
        ),
        "knight lore" => (
            "Ultimate Play the Game (1984). Pioneering Filmation isometric arcade adventure seeking a cure before the full moon.",
            kempston_plus_qaop(),
        ),
        "underwurlde" => (
            "Ultimate Play the Game (1984). Vertical subterranean arcade adventure fighting past castle guardians with a slingshot.",
            kempston_plus_qaop(),
        ),
        "chuckie egg" => (
            "A&F Software (1983). Crisp 48K ladder-and-platform classic gathering eggs and birdseed ahead of Mother Hen.",
            qaop_plus_kempston(),
        ),
        "elite" => (
            "Firebird Software (1985). Open-ended 3D wireframe space trading and combat simulation across eight galaxies.",
            qaop_plus_kempston(),
        ),
        "r type" | "rtype" => (
            "Electric Dreams / Irem (1988). Acclaimed horizontal arcade shoot-em-up featuring the Force pod weapon system.",
            kempston_plus_qaop(),
        ),
        "head over heels" => (
            "Ocean Software (1987). Isometric puzzle-platform masterpiece commanding two spies with complementary abilities.",
            kempston_plus_qaop(),
        ),
        "skool daze" => (
            "Microsphere (1984). Open-world classroom comedy sneaking your report card out of the headmaster's safe.",
            qaop_plus_kempston(),
        ),
        "bubble bobble" => (
            "Firebird / Taito (1987). Cooperative single-screen bubble-trapping arcade platformer across 100 monster-filled caves.",
            kempston_plus_qaop(),
        ),
        "rainbow islands" => (
            "Ocean Software / Taito (1990). Vertical arcade platformer climbing with solid rainbows to rescue seven islands.",
            kempston_plus_qaop(),
        ),
        "exolon" => (
            "Hewson Consultants (1987). Vibrant run-and-gun alien fortress assault balancing laser bolts and heavy missiles.",
            kempston_plus_qaop(),
        ),
        "commando" => (
            "Elite Systems / Capcom (1985). Vertical overhead run-and-gun military assault armed with machine gun and grenades.",
            kempston_plus_qaop(),
        ),
        "bomb jack" => (
            "Elite Systems / Tehkan (1986). High-flying superhero arcade game defusing sequential bombs around world landmarks.",
            kempston_plus_qaop(),
        ),
        "paperboy" => (
            "Elite Systems / Atari (1986). Isometric bicycle paper-delivery arcade challenge dodging hazards along the street.",
            kempston_plus_qaop(),
        ),
        "nebulus" => (
            "Hewson Consultants (1987). Rotating 3D-illusion tower climber scaling underwater structures before time runs out.",
            kempston_plus_qaop(),
        ),
        "dizzy" => (
            "Codemasters (1987). Cartoon egg-hero arcade adventure solving inventory puzzles across Yolkfolk Island.",
            kempston_plus_qaop(),
        ),
        "renegade" => (
            "Imagine Software / Technos (1987). Street-brawling belt-scroller fighting gangs across subways, docks, and alleys.",
            kempston_plus_opqa_m(),
        ),
        "target renegade" => (
            "Imagine Software (1988). 128K street brawler sequel battling through five urban stages to confront Mr. Big.",
            kempston_plus_opqa_m(),
        ),
        "saboteur" | "saboteur 2" => (
            "Durell Software (1985). Stealth ninja infiltration sneaking through guarded warehouses and laser grids before detonation.",
            kempston_plus_qaop(),
        ),
        "horace goes skiing" => (
            "Melbourne House / Beam (1982). Iconic early Spectrum arcade crossing busy traffic to reach the alpine slalom.",
            cursor_plus_kempston(),
        ),
        "ant attack" => (
            "Quicksilva (1983). Early 3D isometric rescue adventure tossing grenades to clear giant ants from Antescher.",
            cursor_plus_kempston(),
        ),
        "3d deathchase" | "deathchase" => (
            "Micromega (1983). Blistering first-person wireframe forest motorbike chase hunting down fleeing patrol bikes.",
            sinclair1_plus_qaop(),
        ),
        "chaos" | "chaos the battle of wizards" => (
            "Games Workshop / Julian Gollop (1985). Turn-based arena wizard battle summoning creatures and casting alignment spells.",
            with_radial(
                controls::preset_qaop_space(),
                &[
                    (
                        "Select",
                        ControlBind {
                            kind: BindKind::Zx,
                            behavior: BindBehavior::Hold,
                            code: 15,
                            flags: 0,
                        },
                    ),
                    ("Cast", ControlBind::zx(35)),
                    ("End", ControlBind::zx(20)),
                ],
            ),
        ),
        "laser squad" => (
            "Blade Software / Target Games (1988). Turn-based sci-fi squad tactics with line-of-sight and action-point combat.",
            kempston_plus_qaop(),
        ),
        "quazatron" => (
            "Hewson Consultants (1986). Isometric robot-hacking stealth strategy inspired by Paradroid inside a subterranean city.",
            kempston_plus_qaop(),
        ),
        "uridium" => (
            "Hewson Consultants (1986). Ultra-smooth horizontal scrolling dreadnought trench fighter flipping direction on demand.",
            kempston_plus_qaop(),
        ),
        "dan dare" | "dan dare pilot of the future" => (
            "Virgin Games (1986). Comic-strip arcade adventure boarding the Mekon's hollowed-out asteroid Treen stronghold.",
            kempston_plus_qaop(),
        ),
        "robocop" => (
            "Ocean Software (1988). Side-scrolling movie tie-in shooter patrolling Old Detroit with digitized speech and visor drills.",
            kempston_plus_qaop(),
        ),
        "batman" => (
            "Ocean Software (1986). Isometric Batcave and Gotham arcade puzzle quest gathering pieces of the Batcraft.",
            kempston_plus_qaop(),
        ),
        "arkanoid" => (
            "Imagine Software / Taito (1987). Crisp Vaus paddle-and-ball brick breaker packed with laser and catch capsules.",
            kempston_plus_qaop(),
        ),
        "pyjamarama" => (
            "Mikro-Gen (1984). Surreal dreamworld arcade adventure helping Wally Week wake up in time for work.",
            kempston_plus_qaop(),
        ),
        _ => return None,
    };
    Some(CuratedGame { details, controls })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::pack_entry;

    #[test]
    fn all_curated_entries_have_valid_ctl1_and_concise_details() {
        let titles = [
            "Macadam Bumper",
            "Manic Miner",
            "Dynamite Dan",
            "ZAXXON 2",
            "Zaxxon",
            "Auf Wiedersehen Monty",
            "Chase H.Q.",
            "Cybernoid",
            "F-16 Combat Pilot",
            "Jack the Nipper",
            "Lotus Esprit Turbo Challenge",
            "Space Crusade",
            "Jetpac",
            "Atic Atac",
            "Jet Set Willy",
            "Sabre Wulf",
            "Knight Lore",
            "Underwurlde",
            "Chuckie Egg",
            "Elite",
            "R-Type",
            "Head Over Heels",
            "Skool Daze",
            "Bubble Bobble",
            "Rainbow Islands",
            "Exolon",
            "Commando",
            "Bomb Jack",
            "Paperboy",
            "Nebulus",
            "Dizzy",
            "Renegade",
            "Target: Renegade",
            "Saboteur",
            "Horace Goes Skiing",
            "Ant Attack",
            "3D Deathchase",
            "Chaos",
            "Laser Squad",
            "Quazatron",
            "Uridium",
            "Dan Dare",
            "Robocop",
            "Batman",
            "Arkanoid",
            "Pyjamarama",
        ];
        for title in titles {
            let entry =
                lookup(title).unwrap_or_else(|| panic!("missing curated entry for {title}"));
            assert!(
                !entry.details.is_empty() && entry.details.len() <= 280,
                "{title}: invalid details len {}",
                entry.details.len()
            );
            let canonical = entry
                .controls
                .canonicalize()
                .unwrap_or_else(|e| panic!("{title}: invalid controls: {e}"));
            pack_entry(0, &canonical)
                .unwrap_or_else(|e| panic!("{title}: failed to pack CTL1 entry: {e}"));
        }
        assert!(lookup("Orbit Station").is_none());
    }
}
