//! The Windows installer's screens and options, checked as source: `packaging/windows/git-eze.wxs`
//! (WiX v3 schema), built by wixl in `packaging/windows/msi.sh`. Each element is found by its tag
//! and `Id` and its attributes read, so a renamed dialog, an unwired button or a lost option fails
//! here. The built `.msi`'s tables are checked by `msi.sh` itself; clicking through it still needs a
//! person.

use std::path::Path;

fn wxs() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/windows/git-eze.wxs"),
    )
    .expect("git-eze.wxs")
}

/// The text of the first `<tag ...>` start tag (attributes only) after `from` whose attributes
/// contain every `needle`, and its offset.
fn find_tag(src: &str, from: usize, tag: &str, needles: &[&str]) -> Option<(usize, String)> {
    let open = format!("<{tag} ");
    let mut at = from;
    while let Some(i) = src[at..].find(&open) {
        let start = at + i;
        let end = start + src[start..].find('>')?;
        let attrs = &src[start + open.len()..end];
        if needles.iter().all(|n| attrs.contains(n)) {
            return Some((start, attrs.to_string()));
        }
        at = end;
    }
    None
}

/// An attribute's value in a start tag's text.
fn attr(attrs: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let i = attrs.find(&key)? + key.len();
    Some(attrs[i..i + attrs[i..].find('"')?].to_string())
}

/// The source of the element `<tag ... Id="id"...>` up to its closing tag.
fn element(src: &str, tag: &str, id: &str) -> String {
    let (start, _) = find_tag(src, 0, tag, &[&format!("Id=\"{id}\"")])
        .unwrap_or_else(|| panic!("<{tag} Id=\"{id}\"> missing"));
    let close = format!("</{tag}>");
    let rest = &src[start..];
    let self_closed = rest.find("/>").unwrap_or(usize::MAX) < rest.find('>').map_or(0, |i| i + 1);
    let end = if self_closed {
        rest.find("/>").unwrap() + 2
    } else {
        rest.find(&close).expect("closing tag") + close.len()
    };
    rest[..end].to_string()
}

const DIALOGS: &[&str] = &[
    "PathOptions",
    "ProgressDlg",
    "DoneDlg",
    "CancelledDlg",
    "FailedDlg",
];

#[test]
fn every_installer_screen_exists_and_is_in_the_ui_sequence() {
    let src = wxs();
    for d in DIALOGS {
        element(&src, "Dialog", d);
    }
    let seq = &src[src.find("<InstallUISequence>").expect("InstallUISequence")..];
    let seq = &seq[..seq.find("</InstallUISequence>").expect("its end")];
    let show = |d: &str| {
        find_tag(seq, 0, "Show", &[&format!("Dialog=\"{d}\"")])
            .unwrap_or_else(|| panic!("{d} not in InstallUISequence"))
            .1
    };
    // The end-of-install screens are the ones MSI shows on success, cancel and failure (-1, -2, -3).
    assert_eq!(attr(&show("DoneDlg"), "OnExit").as_deref(), Some("success"));
    assert_eq!(
        attr(&show("CancelledDlg"), "OnExit").as_deref(),
        Some("cancel")
    );
    assert_eq!(attr(&show("FailedDlg"), "OnExit").as_deref(), Some("error"));
    let options = show("PathOptions");
    assert_eq!(attr(&options, "After").as_deref(), Some("FileCost"));
    assert!(
        seq.contains(
            r#"<Show Dialog="PathOptions" After="FileCost">NOT Installed AND NOT GITEZE_UPDATE</Show>"#
        ),
        "the options screen only on a first install, never for an update"
    );
    assert_eq!(
        attr(&show("ProgressDlg"), "Before").as_deref(),
        Some("ExecuteAction"),
        "progress before execute"
    );
    assert_eq!(
        attr(
            &find_tag(&src, 0, "Dialog", &["Id=\"ProgressDlg\""])
                .unwrap()
                .1,
            "Modeless"
        )
        .as_deref(),
        Some("yes"),
        "the progress screen stays up while the install runs"
    );
}

#[test]
fn every_screen_button_is_wired_and_progress_is_reported() {
    let src = wxs();
    for (dialog, control, arg) in [
        ("PathOptions", "Install", "Return"),
        ("PathOptions", "Cancel", "Exit"),
        ("ProgressDlg", "Cancel", "Exit"),
        ("DoneDlg", "Finish", "Return"),
        ("CancelledDlg", "Finish", "Return"),
        ("FailedDlg", "Finish", "Return"),
    ] {
        let d = element(&src, "Dialog", dialog);
        let c = element(&d, "Control", control);
        let (_, publish) = find_tag(&c, 0, "Publish", &["Event=\"EndDialog\""])
            .unwrap_or_else(|| panic!("{dialog}.{control} publishes no EndDialog"));
        assert_eq!(
            attr(&publish, "Value").as_deref(),
            Some(arg),
            "{dialog}.{control}"
        );
    }
    let progress = element(&src, "Dialog", "ProgressDlg");
    let bar = element(&progress, "Control", "Bar");
    assert!(bar.contains("Type=\"ProgressBar\""));
    assert!(
        find_tag(
            &bar,
            0,
            "Subscribe",
            &["Event=\"SetProgress\"", "Attribute=\"Progress\""]
        )
        .is_some()
    );
    let action = element(&progress, "Control", "ActionText");
    assert!(
        find_tag(
            &action,
            0,
            "Subscribe",
            &["Event=\"ActionText\"", "Attribute=\"Text\""]
        )
        .is_some()
    );
    let failed = element(&src, "Dialog", "FailedDlg");
    assert!(
        find_tag(&failed, 0, "Control", &["[MsiLogFileLocation]"]).is_some(),
        "the failure screen shows where the log is"
    );
}

#[test]
fn every_screen_has_the_header_and_its_pictures_are_there() {
    let src = wxs();
    for d in DIALOGS {
        let dialog = element(&src, "Dialog", d);
        for (control, picture) in [
            ("HeaderIcon", "HeaderIconBmp"),
            ("Header", "HeaderBmp"),
            ("Accent", "AccentBmp"),
        ] {
            let (_, c) = find_tag(&dialog, 0, "Control", &[&format!("Id=\"{control}\"")])
                .unwrap_or_else(|| panic!("{d} has no {control}"));
            assert_eq!(attr(&c, "Type").as_deref(), Some("Bitmap"));
            assert_eq!(attr(&c, "Text").as_deref(), Some(picture), "{d}.{control}");
        }
    }
    for file in ["header-icon.bmp", "header.bmp", "accent.bmp"] {
        assert!(src.contains(&format!("SourceFile=\"$(var.Art)/{file}\"")));
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/windows");
        let bytes = std::fs::read(path.join(file)).expect(file);
        assert!(bytes.starts_with(b"BM"), "{file} is a BMP");
    }
}

#[test]
fn the_finished_screen_launches_the_app_when_its_box_is_ticked() {
    let src = wxs();
    assert!(
        src.contains(r#"<Property Id="LAUNCH_APP" Value="1" />"#),
        "ticked"
    );
    let done = element(&src, "Dialog", "DoneDlg");
    let (_, launch) = find_tag(&done, 0, "Control", &["Id=\"Launch\""]).expect("the box");
    assert_eq!(attr(&launch, "Type").as_deref(), Some("CheckBox"));
    assert_eq!(attr(&launch, "Property").as_deref(), Some("LAUNCH_APP"));
    let finish = element(&done, "Control", "Finish");
    let (run_at, run) = find_tag(&finish, 0, "Publish", &["Event=\"DoAction\""]).expect("runs it");
    assert_eq!(attr(&run, "Value").as_deref(), Some("LaunchApp"));
    assert!(attr(&run, "Condition").is_some_and(|c| c.starts_with("LAUNCH_APP = 1")));
    let (close_at, _) = find_tag(&finish, 0, "Publish", &["Event=\"EndDialog\""]).unwrap();
    assert!(run_at < close_at, "launched before the screen closes");
    let (_, action) = find_tag(&src, 0, "CustomAction", &["Id=\"LaunchApp\""]).expect("action");
    assert_eq!(attr(&action, "FileKey").as_deref(), Some("AppExe"));
    assert_eq!(
        attr(&action, "Return").as_deref(),
        Some("asyncNoWait"),
        "the installer never waits for the app to close"
    );
    assert!(
        !src.contains("<Custom Action=\"LaunchApp\""),
        "in no sequence, so a silent install starts nothing"
    );
}

#[test]
fn logging_is_on_and_the_path_feature_is_present_and_on_by_default() {
    let src = wxs();
    assert!(
        src.contains(r#"<Property Id="MsiLogging" Value="#),
        "MsiLogging writes a log on every run"
    );
    assert!(
        src.contains(r#"<Property Id="ADD_CLI_TO_PATH" Value="1" />"#),
        "on by default"
    );
    let package = find_tag(&src, 0, "Package", &["InstallScope="])
        .expect("package")
        .1;
    assert_eq!(
        attr(&package, "InstallScope").as_deref(),
        Some("perUser"),
        "no admin prompt"
    );
    let product = find_tag(&src, 0, "Product", &["Name=\"Git-eze\""])
        .expect("product")
        .1;
    assert_eq!(
        attr(&product, "UpgradeCode").as_deref(),
        Some("6B0F2E7A-4C1D-4E8B-9A57-3D2C1B0E9F41"),
        "the UpgradeCode never changes, so a new version replaces the old"
    );

    let feature = element(&src, "Feature", "Main");
    assert!(feature.contains(r#"Level="1""#), "installed by default");
    for c in ["App", "Pdfium", "Shortcut", "CliPath"] {
        assert!(
            feature.contains(&format!(r#"<ComponentRef Id="{c}" />"#)),
            "{c}"
        );
    }

    let options = element(&src, "Dialog", "PathOptions");
    let checkbox = element(&options, "Control", "AddPath");
    assert_eq!(
        attr(&checkbox, "Property").as_deref(),
        Some("ADD_CLI_TO_PATH")
    );
    assert_eq!(attr(&checkbox, "CheckBoxValue").as_deref(), Some("1"));

    let cli = element(&src, "Component", "CliPath");
    assert!(
        cli.contains("<Condition>ADD_CLI_TO_PATH = 1</Condition>"),
        "unticked skips only the PATH entry"
    );
    let (_, env) = find_tag(&cli, 0, "Environment", &["Id=\"CliPathEntry\""]).expect("PATH entry");
    for (k, v) in [
        ("Name", "PATH"),
        ("Value", "[INSTALLDIR]"),
        ("Action", "set"),
        ("Part", "last"),
        ("System", "no"),
        ("Permanent", "no"),
    ] {
        assert_eq!(
            attr(&env, k).as_deref(),
            Some(v),
            "PATH entry {k}: one user segment, removed on uninstall"
        );
    }
}

#[test]
fn pdfium_ships_beside_the_app_with_its_licence() {
    let src = wxs();
    let pdfium = element(&src, "Component", "Pdfium");
    let (_, dll) = find_tag(&pdfium, 0, "File", &["Id=\"PdfiumDll\""]).expect("pdfium.dll");
    assert_eq!(
        attr(&dll, "Name").as_deref(),
        Some("pdfium.dll"),
        "the name pdf_render loads"
    );
    assert!(find_tag(&pdfium, 0, "File", &["Name=\"LICENSE-pdfium.txt\""]).is_some());
    let app = element(&src, "Component", "App");
    assert!(app.contains("Name=\"git-eze.exe\""));
    // Both components install into the same folder, so the library sits beside the program.
    let dir = element(&src, "DirectoryRef", "INSTALLDIR");
    assert!(dir.contains(r#"<Component Id="App""#) && dir.contains(r#"<Component Id="Pdfium""#));
}
