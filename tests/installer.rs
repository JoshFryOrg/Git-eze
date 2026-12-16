//! The Windows installer's screens, checked as source: `packaging/windows/git-eze.wxs` (built by
//! wixl) and the native MSI tables `finalize-msi.sh` imports (`packaging/windows/tables/*.idt`),
//! since wixl 0.101 cannot compile UI. Clicking through the built `.msi` still needs a person.

use std::path::Path;

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// An `.idt` table's rows (after its three header lines), each split on tabs.
fn table(name: &str) -> Vec<Vec<String>> {
    read(&format!("packaging/windows/tables/{name}.idt"))
        .lines()
        .skip(3)
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            l.trim_end_matches('\r')
                .split('\t')
                .map(String::from)
                .collect()
        })
        .collect()
}

fn row<'a>(rows: &'a [Vec<String>], key: &[&str]) -> Option<&'a Vec<String>> {
    rows.iter().find(|r| {
        key.iter()
            .enumerate()
            .all(|(i, k)| r.get(i).map(String::as_str) == Some(k))
    })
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
    let dialogs = table("Dialog");
    for d in DIALOGS {
        assert!(row(&dialogs, &[d]).is_some(), "dialog {d} missing");
    }
    let seq = table("InstallUISequence");
    let at = |a: &str| -> i32 {
        row(&seq, &[a])
            .unwrap_or_else(|| panic!("{a} not in InstallUISequence"))
            .get(2)
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("{a} has no sequence"))
    };
    // The end-of-install screens are the negative sequence numbers MSI reserves for them.
    assert_eq!(at("DoneDlg"), -1, "finished");
    assert_eq!(at("CancelledDlg"), -2, "cancelled");
    assert_eq!(at("FailedDlg"), -3, "failed");
    let execute = at("ExecuteAction");
    assert!(at("PathOptions") > 0 && at("PathOptions") < execute);
    assert!(
        at("ProgressDlg") > 0 && at("ProgressDlg") < execute,
        "progress before execute"
    );
    assert_eq!(
        row(&seq, &["PathOptions"]).unwrap()[1],
        "NOT Installed",
        "the options screen only on a first install"
    );
}

#[test]
fn every_screen_button_is_wired_and_progress_is_reported() {
    let events = table("ControlEvent");
    for (dialog, control, arg) in [
        ("PathOptions", "Install", "Return"),
        ("PathOptions", "Cancel", "Exit"),
        ("ProgressDlg", "Cancel", "Exit"),
        ("DoneDlg", "Finish", "Return"),
        ("CancelledDlg", "Finish", "Return"),
        ("FailedDlg", "Finish", "Return"),
    ] {
        let r = row(&events, &[dialog, control, "EndDialog"])
            .unwrap_or_else(|| panic!("{dialog}.{control} publishes no EndDialog"));
        assert_eq!(r[3], arg, "{dialog}.{control}");
    }
    let mapping = table("EventMapping");
    assert!(row(&mapping, &["ProgressDlg", "Bar", "SetProgress"]).is_some());
    assert!(row(&mapping, &["ProgressDlg", "ActionText", "ActionText"]).is_some());
    let controls = table("Control");
    for (dialog, control) in [
        ("ProgressDlg", "Bar"),
        ("DoneDlg", "Finish"),
        ("CancelledDlg", "Finish"),
        ("FailedDlg", "Finish"),
        ("PathOptions", "AddPath"),
    ] {
        assert!(
            row(&controls, &[dialog, control]).is_some(),
            "{dialog}.{control}"
        );
    }
    let failed = row(&controls, &["FailedDlg", "Body"]).expect("failure text");
    assert!(
        failed[9].contains("[MsiLogFileLocation]"),
        "the failure screen shows where the log is"
    );
}

#[test]
fn logging_is_on_and_the_path_feature_is_present_and_on_by_default() {
    let wxs = read("packaging/windows/git-eze.wxs");
    assert!(
        wxs.contains(r#"<Property Id="MsiLogging" Value="#),
        "MsiLogging writes a log on every run"
    );
    assert!(
        wxs.contains(r#"<Property Id="ADD_CLI_TO_PATH" Value="1" />"#),
        "on by default"
    );
    assert!(wxs.contains(r#"<Component Id="CliPath""#));
    let feature = &wxs[wxs.find("<Feature ").expect("a feature")..];
    let feature = &feature[..feature.find("</Feature>").expect("feature end")];
    assert!(feature.contains(r#"Level="1""#), "installed by default");
    assert!(feature.contains(r#"<ComponentRef Id="CliPath" />"#));

    let checkbox = table("CheckBox");
    assert_eq!(
        row(&checkbox, &["ADD_CLI_TO_PATH"]).expect("checkbox")[1],
        "1"
    );
    let env = table("Environment");
    let path = row(&env, &["CliPathEntry"]).expect("PATH entry");
    assert!(path[1].ends_with("PATH") && path[2].contains("[INSTALLDIR]"));
    assert_eq!(path[3], "CliPath");
    let finalize = read("packaging/windows/finalize-msi.sh");
    assert!(
        finalize.contains("SET \\`Condition\\` = 'ADD_CLI_TO_PATH = 1'")
            && finalize.contains("= 'CliPath'")
    );
    assert!(finalize.contains("WriteEnvironmentStrings"));
    assert!(finalize.contains("RemoveEnvironmentStrings"));
}
