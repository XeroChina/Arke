//! GPUI tests for renaming mapped network drives and network places (`place_names.rs`,
//! `workspace/place_rename.rs`): the menu entry, the box in the sidebar and on Home, F2, and the
//! name showing wherever the drive's name does.

use std::sync::Arc;

use super::*;
use crate::settings::SettingsStore;
use crate::shell::{Place, PlaceKind};

const DRIVE: &str = r"Z:\";
const SHARE: &str = r"\\nas\docs";
/// The names the sidebar gives their rows by default.
const DRIVE_ROW: &str = r"docs (\\nas) (Z:)";
const SHARE_ROW: &str = "docs (nas)";

fn change(cx: &mut VisualTestContext, f: impl FnOnce(&mut crate::settings::Settings) + 'static) {
    cx.update(|_, cx| SettingsStore::global(cx).update(cx, |s, cx| s.update(f, cx)));
    cx.run_until_parked();
}

fn names(cx: &mut VisualTestContext) -> Vec<(String, String)> {
    cx.update(|_, cx| {
        SettingsStore::global(cx)
            .read(cx)
            .settings
            .place_names
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    })
}

/// A window on `C:\a`, with a mapped drive `Z:` (default name `docs (\\nas)`), a local drive and
/// the share `\\nas\docs` among the recent network places.
fn window(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    window_with(cx, Vec::new())
}

/// [`window`], with `more` among the places the shell lists too.
fn window_with(
    cx: &mut TestAppContext,
    more: Vec<Place>,
) -> (Entity<Workspace>, &mut VisualTestContext) {
    let fs = FakeFs::new();
    fs.insert_many(r"C:\a", 1);
    fs.insert_dir(DRIVE, Vec::new());
    fs.insert_dir(SHARE, Vec::new());
    let shell = Arc::new(FakeShell::default());
    shell.extra_places.lock().extend([
        Place {
            label: "Local Disk (C:)".into(),
            path: PathBuf::from(r"C:\"),
            kind: PlaceKind::Drive {
                remote: false,
                space: None,
            },
        },
        Place {
            label: r"docs (\\nas) (Z:)".into(),
            path: PathBuf::from(DRIVE),
            kind: PlaceKind::Drive {
                remote: true,
                space: None,
            },
        },
    ]);
    shell.extra_places.lock().extend(more);
    let (ws, cx) = setup_workspace_with(cx, fs, shell, r"C:\a");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", |v| {
        loaded(r"C:\a")(v) && v.places.len() > 2
    });
    change(cx, |st| st.net_places = vec![PathBuf::from(SHARE)]);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(900.)));
    refresh(cx);
    (ws, cx)
}

fn refresh(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

/// The sidebar draws a row with this label.
fn sidebar_shows(cx: &mut VisualTestContext, label: &str) -> bool {
    refresh(cx);
    let id: &'static str = Box::leak(format!("sidebar {label}").into_boxed_str());
    cx.debug_bounds(id).is_some()
}

/// Opens the menu of what is drawn as `selector` with a right click on it.
fn open_menu(cx: &mut VisualTestContext, selector: &str) {
    side_menus::right_click(cx, selector);
    // A menu still open from before may take the press to close.
    if side_menus::labels(cx).is_none() {
        side_menus::right_click(cx, selector);
    }
}

/// The labels of the menu of the sidebar row named `row`.
fn row_menu(cx: &mut VisualTestContext, row: &str) -> Vec<String> {
    open_menu(cx, &format!("sidebar {row}"));
    side_menus::labels(cx).expect("the row's menu opens")
}

/// The menu of the sidebar row named `row`, as drawn ([`side_menus::drawn`]).
fn row_menu_drawn(cx: &mut VisualTestContext, row: &str) -> Vec<String> {
    open_menu(cx, &format!("sidebar {row}"));
    side_menus::drawn(cx).expect("the row's menu opens")
}

/// Picks "Rename" in the menu of the sidebar row named `row`.
fn rename_from_menu(cx: &mut VisualTestContext, row: &str) {
    open_menu(cx, &format!("sidebar {row}"));
    side_menus::pick(cx, &t!("menu.rename"));
}

/// Opens This PC's drive `C:` with its chevron, so its folders have rows.
fn open_drive_c(cx: &mut VisualTestContext) {
    click_drawn(cx, r"chev-0-C:\");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !sidebar_shows(cx, "a") {
        assert!(Instant::now() < deadline, "C: never listed its folders");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Starts renaming the place at `path` from the menu of its sidebar row (named `row`), types
/// `name` and presses Enter.
fn rename(ws: &Entity<Workspace>, cx: &mut VisualTestContext, path: &str, row: &str, name: &str) {
    rename_from_menu(cx, row);
    let input = ws
        .update(cx, |ws, cx| {
            ws.sidebar().read(cx).place_rename_input(Path::new(path))
        })
        .expect("the box is open");
    input.update(cx, |input, cx| input.set_text(name.to_owned(), cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// Mapped drives and network places have "Rename" in their menu; local drives and folders don't.
#[gpui::test]
fn only_mapped_drives_and_network_places_can_be_renamed(cx: &mut TestAppContext) {
    let (_ws, cx) = window(cx);
    let rename = t!("menu.rename").to_string();
    let has = |cx: &mut VisualTestContext, row: &str| row_menu(cx, row).contains(&rename);
    // Before any menu is open, which would take the click.
    open_drive_c(cx);
    assert!(has(cx, DRIVE_ROW), "mapped drive");
    assert!(has(cx, SHARE_ROW), "recent network place");
    assert!(!has(cx, "Local Disk (C:)"), "local drive");
    assert!(!has(cx, "a"), "folder");
}

/// The box starts with the drive's own name (without its letter); the new name shows in the
/// sidebar with the letter, and Windows is not asked to change anything.
#[gpui::test]
fn a_mapped_drive_is_renamed_in_the_sidebar(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    assert!(sidebar_shows(cx, r"docs (\\nas) (Z:)"));
    rename_from_menu(cx, DRIVE_ROW);
    refresh(cx);
    let input = ws
        .update(cx, |ws, cx| {
            ws.sidebar().read(cx).place_rename_input(Path::new(DRIVE))
        })
        .expect("the box is open");
    assert_eq!(
        input.read_with(cx, |i, _| i.text().to_owned()),
        r"docs (\\nas)"
    );
    assert!(
        cx.debug_bounds("place-rename-box").is_some(),
        "the sidebar row turned into a box"
    );
    input.update(cx, |input, cx| input.set_text("Backup", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        names(cx),
        vec![("z:".to_owned(), "Backup".to_owned())],
        "kept in Arke's settings"
    );
    assert!(ws.update(cx, |ws, cx| {
        ws.sidebar()
            .read(cx)
            .place_rename_input(Path::new(DRIVE))
            .is_none()
    }));
    assert!(sidebar_shows(cx, "Backup (Z:)"));
    assert!(!sidebar_shows(cx, r"docs (\\nas) (Z:)"));
}

/// An empty name, or the default one, brings the default name back.
#[gpui::test]
fn an_empty_name_restores_the_default(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    rename(&ws, cx, DRIVE, DRIVE_ROW, "Backup");
    assert!(sidebar_shows(cx, "Backup (Z:)"));
    // The box starts with the custom name.
    rename_from_menu(cx, "Backup (Z:)");
    let input = ws
        .update(cx, |ws, cx| {
            ws.sidebar().read(cx).place_rename_input(Path::new(DRIVE))
        })
        .unwrap();
    assert_eq!(input.read_with(cx, |i, _| i.text().to_owned()), "Backup");
    input.update(cx, |input, cx| input.set_text("   ", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(names(cx).is_empty());
    assert!(sidebar_shows(cx, r"docs (\\nas) (Z:)"));
    assert!(!sidebar_shows(cx, "Backup (Z:)"));

    rename(&ws, cx, SHARE, SHARE_ROW, "Team");
    assert_eq!(names(cx).len(), 1);
    rename(&ws, cx, SHARE, "Team", "docs (nas)");
    assert!(names(cx).is_empty(), "typing the default name restores it");
}

/// Escape leaves the name as it was.
#[gpui::test]
fn escape_keeps_the_old_name(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    rename_from_menu(cx, DRIVE_ROW);
    let input = ws
        .update(cx, |ws, cx| {
            ws.sidebar().read(cx).place_rename_input(Path::new(DRIVE))
        })
        .unwrap();
    input.update(cx, |input, cx| input.set_text("Nope", cx));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(names(cx).is_empty());
    assert!(ws.update(cx, |ws, cx| {
        ws.sidebar()
            .read(cx)
            .place_rename_input(Path::new(DRIVE))
            .is_none()
    }));
    assert!(sidebar_shows(cx, r"docs (\\nas) (Z:)"));
}

/// A recent network place takes the name as it is; forgetting the place forgets the name.
#[gpui::test]
fn a_network_place_is_renamed_and_forgotten_with_its_name(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    assert!(sidebar_shows(cx, "docs (nas)"));
    rename(&ws, cx, SHARE, SHARE_ROW, "Team files");
    assert_eq!(
        names(cx),
        vec![(r"\\nas\docs".to_owned(), "Team files".to_owned())]
    );
    assert!(sidebar_shows(cx, "Team files"));
    change(cx, |st| st.forget_share(Path::new(SHARE)));
    assert!(names(cx).is_empty());
}

/// A Windows network location shortcut and a remembered visit to the same share are one place in
/// the Network list, not two.
#[gpui::test]
fn a_share_with_a_network_shortcut_is_listed_once(cx: &mut TestAppContext) {
    let shortcut = Place {
        label: "Team files".into(),
        path: PathBuf::from(r"\\NAS\Docs"),
        kind: PlaceKind::Drive {
            remote: true,
            space: None,
        },
    };
    let (_ws, cx) = window_with(cx, vec![shortcut]);
    assert!(sidebar_shows(cx, "Team files"), "the shortcut is listed");
    assert!(
        !sidebar_shows(cx, SHARE_ROW),
        "the visited share is the same place and is not listed again"
    );
}

/// A share the user removed stays removed when it is opened again.
#[gpui::test]
fn a_removed_share_stays_removed_when_visited(cx: &mut TestAppContext) {
    let (_ws, cx) = window(cx);
    assert!(sidebar_shows(cx, SHARE_ROW));
    change(cx, |st| st.forget_share(Path::new(SHARE)));
    change(cx, |st| st.remember_share(Path::new(r"\\nas\docs\sub")));
    assert!(!sidebar_shows(cx, SHARE_ROW));
}

/// #250: typing a removed share in the path bar is asking for it, so it is listed again.
#[gpui::test]
fn a_removed_share_comes_back_when_typed(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    change(cx, |st| st.forget_share(Path::new(SHARE)));
    refresh(cx);
    assert!(!sidebar_shows(cx, SHARE_ROW));
    cx.simulate_keystrokes("ctrl-l");
    cx.simulate_input(SHARE);
    cx.simulate_keystrokes("enter");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "the share", loaded(SHARE));
    refresh(cx);
    assert!(sidebar_shows(cx, SHARE_ROW));
}

/// The name is the drive's name everywhere: tab title, window title, breadcrumb root, and the
/// search scope chip.
#[gpui::test]
fn the_name_shows_wherever_the_drive_does(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    rename(&ws, cx, DRIVE, DRIVE_ROW, "Backup");
    // "Search in this folder" on the drive, from C:\a: the search box names the drive. Wide
    // enough for the box to show its whole placeholder, which a screen reader reads as its name.
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(900.)));
    let search_in_drive = |cx: &mut VisualTestContext| {
        view.update_in(cx, |v, window, cx| {
            v.search_in_folder(PathBuf::from(DRIVE), window, cx);
        });
        super::search::search_box_name(cx)
    };
    assert_eq!(
        search_in_drive(cx),
        t!("filter.search_in_placeholder", name = "Backup (Z:)")
    );
    view.update(cx, |v, cx| {
        v.navigate(PathBuf::from(DRIVE), NavKind::New, cx);
    });
    wait_until(cx, &view, "drive", loaded(DRIVE));
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.tab_title().to_string()),
        "Backup (Z:)"
    );
    assert_eq!(cx.window_title().as_deref(), Some("Backup (Z:) - Arke"));
    let crumbs = super::path_bar::crumbs(cx);
    assert_eq!(crumbs, ["Backup (Z:)"]);

    // Back to the default everywhere.
    rename(&ws, cx, DRIVE, "Backup (Z:)", "");
    assert_eq!(view.read_with(cx, |v, _| v.tab_title().to_string()), r"Z:\");
    assert_eq!(cx.window_title().as_deref(), Some(r"Z:\ - Arke"));
    let crumbs = super::path_bar::crumbs(cx);
    assert_eq!(crumbs, ["Z:"]);
    view.update(cx, |v, cx| {
        v.navigate(PathBuf::from(r"C:\a"), NavKind::New, cx);
    });
    wait_until(cx, &view, "back", loaded(r"C:\a"));
    assert_eq!(
        search_in_drive(cx),
        t!("filter.search_in_placeholder", name = r"Z:\")
    );

    // A network place: its share name becomes the name, folders below it keep theirs.
    rename(&ws, cx, SHARE, SHARE_ROW, "Team files");
    view.update(cx, |v, cx| {
        v.navigate(PathBuf::from(SHARE), NavKind::New, cx);
    });
    wait_until(cx, &view, "share", loaded(SHARE));
    assert_eq!(
        view.read_with(cx, |v, _| v.tab_title().to_string()),
        "Team files"
    );
    let crumbs = super::path_bar::crumbs(cx);
    assert_eq!(crumbs, ["nas", "Team files"]);
}

/// F2 with nothing to rename in the list renames the mapped drive that is open; in an ordinary
/// folder it does nothing.
#[gpui::test]
fn f2_renames_the_open_mapped_drive(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    assert!(
        ws.update(cx, |ws, cx| ws
            .sidebar()
            .read(cx)
            .place_rename_input(Path::new(r"C:\a"))
            .is_none()),
        "a plain folder has nothing to rename"
    );

    view.update(cx, |v, cx| {
        v.navigate(PathBuf::from(DRIVE), NavKind::New, cx);
    });
    wait_until(cx, &view, "drive", loaded(DRIVE));
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    let input = ws
        .update(cx, |ws, cx| {
            ws.sidebar().read(cx).place_rename_input(Path::new(DRIVE))
        })
        .expect("F2 opened the box");
    input.update(cx, |input, cx| input.set_text("Backup", cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(names(cx), vec![("z:".to_owned(), "Backup".to_owned())]);
}

/// On Home the drive's card is the box, and it shows the new name afterwards.
#[gpui::test]
fn a_mapped_drive_is_renamed_on_home(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    open_home(cx, false);
    refresh(cx);
    assert!(cx.debug_bounds(r"home-card docs (\\nas) (Z:)").is_some());
    // The card's menu, from a right click on it.
    open_menu(cx, r"home-card docs (\\nas) (Z:)");
    side_menus::pick(cx, &t!("menu.rename"));
    refresh(cx);
    assert!(
        cx.debug_bounds("place-rename-box").is_some(),
        "the card is the box"
    );
    let input = ws
        .update(cx, |ws, cx| {
            ws.sidebar().read(cx).place_rename_input(Path::new(DRIVE))
        })
        .unwrap();
    input.update(cx, |input, cx| input.set_text("Backup", cx));
    cx.simulate_keystrokes("enter");
    refresh(cx);
    assert!(cx.debug_bounds("home-card Backup (Z:)").is_some());
    assert!(cx.debug_bounds("place-rename-box").is_none());
}

/// The collapsed sidebar names the drive too.
#[gpui::test]
fn the_collapsed_sidebar_uses_the_name(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    rename(&ws, cx, DRIVE, DRIVE_ROW, "Backup");
    change(cx, |st| st.sidebar_collapsed = true);
    refresh(cx);
    assert!(cx.debug_bounds("rail Backup (Z:)").is_some());
}

/// A local drive's menu has the drive things (copy path, Terminal, File Explorer, Format, Disk
/// Cleanup, Properties); the drive Windows runs from can't be formatted; a folder has the folder
/// things too, but none of a drive's own.
#[gpui::test]
fn a_drive_menu_has_drive_things(cx: &mut TestAppContext) {
    let (_ws, cx) = window(cx);
    // Before any menu is open, which would take the click.
    open_drive_c(cx);
    let drive = row_menu(cx, "Local Disk (C:)");
    for key in [
        "menu.copy_path",
        "menu.open_terminal",
        "menu.open_in_explorer",
        "menu.disk_cleanup",
        "menu.properties",
    ] {
        assert!(drive.contains(&t!(key).to_string()), "{key}: {drive:?}");
    }
    let format = t!("menu.format_drive").to_string();
    let system = std::env::var("SystemDrive").unwrap_or_default();
    assert_eq!(
        drive.contains(&format),
        !system.eq_ignore_ascii_case("C:"),
        "no Format for the system drive"
    );
    let folder = row_menu(cx, "a");
    assert!(
        folder.contains(&t!("menu.properties").to_string()),
        "{folder:?}"
    );
    assert!(
        !folder.contains(&t!("menu.disk_cleanup").to_string()),
        "{folder:?}"
    );
    assert!(!folder.contains(&format), "{folder:?}");
}

/// An optical drive (a disc or a mounted image) has no Format or Disk Cleanup, as in File
/// Explorer.
#[gpui::test]
fn a_disc_menu_has_no_format_or_disk_cleanup(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_many(r"C:\a", 1);
    fs.insert_dir(r"E:\", Vec::new());
    let shell = Arc::new(FakeShell::default());
    shell.extra_places.lock().push(Place {
        label: "DVD Drive (E:)".into(),
        path: PathBuf::from(r"E:\"),
        kind: PlaceKind::Drive {
            remote: false,
            space: None,
        },
    });
    shell.blank_discs.lock().push(PathBuf::from(r"E:\"));
    let (ws, cx) = setup_workspace_with(cx, fs, shell, r"C:\a");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", |v| {
        loaded(r"C:\a")(v) && v.places.len() > 1
    });
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(900.)));
    refresh(cx);
    let disc = row_menu(cx, "DVD Drive (E:)");
    assert!(
        disc.contains(&t!("menu.properties").to_string()),
        "{disc:?}"
    );
    assert!(
        !disc.contains(&t!("menu.format_drive").to_string()),
        "{disc:?}"
    );
    assert!(
        !disc.contains(&t!("menu.disk_cleanup").to_string()),
        "{disc:?}"
    );
}

/// A mapped drive and a network place: the same rows as any folder, in the same order, with
/// their own (rename, disconnect, search, forget) in between, and lines between the groups.
#[gpui::test]
fn network_menus_keep_the_folder_order(cx: &mut TestAppContext) {
    let (_ws, cx) = window(cx);
    // Not added to PC search by themselves: whether a mapped drive is would depend on the
    // drives this PC has mapped (`platform::sys::network_drive_roots`).
    change(cx, |st| st.search_network_auto = false);
    let drawn = row_menu_drawn;
    let rows = |keys: &[&str]| -> Vec<String> {
        keys.iter()
            .map(|k| match *k {
                "-" => "-".to_owned(),
                "open" => format!(
                    "{} [{}]",
                    t!("sidebar.open_in_new_tab"),
                    t!("menu.ctrl_click")
                ),
                key => t!(key).into_owned(),
            })
            .collect()
    };
    assert_eq!(
        drawn(cx, DRIVE_ROW),
        rows(&[
            "open",
            "-",
            "sidebar.add_favorite",
            "menu.rename",
            "-",
            "sidebar.disconnect_drive",
            "sidebar.search_network",
            "-",
            "menu.open_terminal",
            "menu.open_in_explorer",
            "menu.copy_path",
            "menu.properties",
        ])
    );
    assert_eq!(
        drawn(cx, SHARE_ROW),
        rows(&[
            "open",
            "-",
            "sidebar.add_favorite",
            "menu.rename",
            "-",
            "sidebar.search_network",
            "sidebar.edit_credentials",
            "sidebar.forget_share",
            "-",
            "menu.open_terminal",
            "menu.open_in_explorer",
            "menu.copy_path",
            "menu.properties",
        ])
    );

    // Added by themselves (the default): the recent network place is searched already, so its
    // row takes it out instead.
    change(cx, |st| st.search_network_auto = true);
    let share = drawn(cx, SHARE_ROW);
    assert!(
        share.contains(&t!("sidebar.unsearch_network").into_owned()),
        "{share:?}"
    );
    assert!(
        !share.contains(&t!("sidebar.search_network").into_owned()),
        "{share:?}"
    );
}

/// With Network hidden, a mapped drive stays in reach: it is listed under This PC, as File Explorer
/// lists it, and goes back under Network when Network shows again (#387).
#[gpui::test]
fn a_mapped_drive_moves_under_this_pc_while_network_is_hidden(cx: &mut TestAppContext) {
    use crate::settings::SidebarSection;
    let (_ws, cx) = window(cx);
    let label = r"docs (\\nas) (Z:)";
    let row = |cx: &mut VisualTestContext| {
        refresh(cx);
        let id: &'static str = Box::leak(format!("sidebar {label}").into_boxed_str());
        cx.debug_bounds(id).expect("the drive is listed")
    };
    let under_network = row(cx);
    let network = cx.debug_bounds("network-header").expect("Network is shown");
    assert!(under_network.top() > network.top(), "under Network");

    change(cx, |st| st.set_hidden(SidebarSection::Network, true));
    let under_this_pc = row(cx);
    assert!(
        cx.debug_bounds("network-header").is_none(),
        "Network hidden"
    );
    let this_pc = cx.debug_bounds("this-pc-header").expect("This PC is shown");
    assert!(under_this_pc.top() > this_pc.top(), "under This PC");
    assert!(
        sidebar_shows(cx, "Local Disk (C:)"),
        "the local drive stays too"
    );

    change(cx, |st| st.set_hidden(SidebarSection::Network, false));
    assert!(row(cx).top() > cx.debug_bounds("network-header").unwrap().top());
}

/// Hiding the sidebar's Network section takes Home's "Network locations" block with it (#584): the
/// recent share goes, and the mapped drive stays in reach among the drives, as the sidebar keeps it
/// under This PC. Showing the section again brings the block back.
#[gpui::test]
fn home_follows_hidden_network(cx: &mut TestAppContext) {
    use crate::settings::SidebarSection;
    let (_ws, cx) = window(cx);
    open_home(cx, false);
    refresh(cx);
    let share_drawn =
        |cx: &mut VisualTestContext| cx.debug_bounds(r"home-card \\nas\docs").is_some();
    let drive = r"home-card docs (\\nas) (Z:)";
    assert!(share_drawn(cx), "the recent share is listed");
    let under_network = cx.debug_bounds(drive).expect("the mapped drive is listed");

    change(cx, |st| st.set_hidden(SidebarSection::Network, true));
    refresh(cx);
    assert!(!share_drawn(cx), "hidden in the sidebar: no share on Home");
    let among_drives = cx.debug_bounds(drive).expect("the mapped drive stays");
    assert!(
        among_drives.top() < under_network.top(),
        "now among the drives, above where the network block was"
    );

    change(cx, |st| st.set_hidden(SidebarSection::Network, false));
    refresh(cx);
    assert!(share_drawn(cx), "shown again: the share is back");
}

/// #795: F2 on a mapped drive in the sidebar opens the same rename box as its menu's Rename.
#[gpui::test]
fn f2_renames_a_mapped_drive_in_the_sidebar(cx: &mut TestAppContext) {
    let (ws, cx) = window(cx);
    let at = |cx: &mut VisualTestContext| ws.update(cx, |ws, cx| ws.sidebar().read(cx).cursor());
    cx.simulate_keystrokes("f6 home");
    cx.run_until_parked();
    let row = r"tree-0-Z:\";
    for _ in 0..40 {
        if at(cx).as_deref() == Some(row) {
            break;
        }
        cx.simulate_keystrokes("down");
        cx.run_until_parked();
    }
    assert_eq!(at(cx).as_deref(), Some(row));
    cx.simulate_keystrokes("f2");
    cx.run_until_parked();
    let input = ws
        .update(cx, |ws, cx| {
            ws.sidebar().read(cx).place_rename_input(Path::new(DRIVE))
        })
        .expect("F2 opened the rename box");
    input.update(cx, |input, cx| input.set_text("Backup".to_owned(), cx));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(sidebar_shows(cx, "Backup (Z:)"), "renamed");
}
