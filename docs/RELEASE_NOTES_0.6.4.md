# Tau Omega 0.6.4

This release reorganizes core-specific features into an **extensible Core Plugin architecture**, upgrades the **Core & Game views** with 3D Coverflow, GitHub release notes, and local issue notes, and simplifies sidebar navigation around **Favorites**.

## New and improved features

### Core plugins & Tau Music inside Cores
- **Core-specific plugin tabs.** Music, Playlists, Meter Lab, Halcyon EQ, and Appearance now live directly inside supported cores as tabs ordered ahead of Files, Saves, Screenshots, Settings, and Core. Music cores open onto the **Music** tab by default.
- **Auto-detected Music Core flags.** Support for Tau Alpha and HarpMudd `Mp3Player` cores detects automatically from the card and can be overridden (`Auto`, `Always on`, `Always off`) in **Settings → General**.

### Game details & 3D Coverflow
- **Full-page Game view.** Selecting any game opens a Coverflow carousel with live drag focus, title/region/revision variation grouping, save data filtering, media gallery, ROM patcher preview, and persistent host-side game notes.
- **Accurate ROM selection & Grid polish.** Fixed Coverflow scrolling so clicking any game always opens that exact ROM, kept Grid selection checkboxes hidden until **Select** is active, and unified Grid selection around borders, color, and a single multiselect bar with **Cancel**.

### Faster Core view, release notes & original-color artwork
- **Non-blocking Core loading.** Selecting a core opens immediately from local card data while icons, banners, and Marketplace metadata enrich cleanly in the background.
- **Per-version GitHub release details & earlier versions.** View GitHub release notes per version right inside the **Core** tab and install or roll back to earlier releases from the Marketplace catalog.
- **Core Notes & Issues.** Track core-specific issues and notes locally from the Core tab without modifying card files.
- **True-color artwork & live preview picker.** Core and platform artwork always displays in original uninverted colors on a pure black background across Light and Dark themes. The Artwork Picker previews changes live on the page with **Reset**, **Cancel**, and **Save**.

### Streamlined sidebar & UI polish
- **Favorites-only Cores sidebar.** Removed disabled cores and clutter from the main sidebar; star cores on overview cards/rows or drag cards onto the sidebar to pin favorites, and start with all menu accordions collapsed by default.
- **Unified `@ui` components.** Standardized buttons, badges, tabs, switches, modals, view toggles, and Phosphor icons across every screen.

## Good to know
- The installers are not signed. On macOS, choose Open Anyway the first time. Windows may show a warning.
