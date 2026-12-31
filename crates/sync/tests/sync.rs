//! Offline tests: every page is an include_str! fixture, no live HTTP.

use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sync::egazette::{self, Category, Section};
use sync::{indiacode, Context, Paths, SyncReport};

const CENTRAL: &str = include_str!("fixtures/indiacode-central.html");
const BIHAR: &str = include_str!("fixtures/indiacode-bihar.html");
const REGISTRY: &str = include_str!("fixtures/act-id-registry.json");
const HF_TREE: &str = include_str!("fixtures/hf-tree.json");
const EGAZETTE_1: &str = include_str!("fixtures/egazette-section-1.html");
const EGAZETTE_3: &str = include_str!("fixtures/egazette-section-3.html");
const EGAZETTE_DEFAULT: &str = include_str!("fixtures/egazette-default.html");

fn temp_root(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("bharatlaw-sync-{tag}-{}-{id}", std::process::id()));
    fs::create_dir_all(root.join("data")).unwrap();
    root
}

#[test]
fn egazette_commencement_classification_and_dedupe() {
    assert!(egazette::is_commencement(
        "Notification appointing 01-12-2026 as the date of commencement"
    ));
    assert!(egazette::is_commencement(
        "The Act shall come into force on such date as may be appointed"
    ));
    assert!(egazette::is_commencement(
        "In exercise of the powers conferred by sub-section (2) of section 1"
    ));
    assert!(!egazette::is_commencement("The Sample Act, 2026"));

    let parsed = egazette::parse_listing(EGAZETTE_3, Section::PartIiSection3);
    assert_eq!(parsed.len(), 2, "only commencement rows survive section 3");
    assert!(parsed
        .iter()
        .all(|entry| entry.category == Category::Commencement));
    assert_eq!(parsed[0].publish_date, "2026-11-30");
    assert!(parsed[0].pdf_url.ends_with(".pdf"));

    let seen = BTreeSet::from(["CG-DL-E-30112026-222222".to_string()]);
    let fresh = egazette::dedupe(parsed, &seen);
    assert_eq!(fresh.len(), 1);
    assert_eq!(fresh[0].gazette_id, "CG-DL-E-30112026-444444");

    let acts = egazette::parse_listing(EGAZETTE_1, Section::PartIiSection1);
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0].category, Category::PartIiSection1);
    assert_eq!(acts[0].publish_date, "2026-11-29");
}

#[test]
fn egazette_session_path_and_viewstate_are_detected() {
    assert_eq!(
        egazette::session_path("https://egazette.gov.in/(S(abc123xyz))/default.aspx"),
        Some("/(S(abc123xyz))/".to_string())
    );
    assert_eq!(egazette::session_path("https://egazette.gov.in/default.aspx"), None);
    assert_eq!(
        egazette::viewstate(EGAZETTE_DEFAULT),
        Some("dDwtMTIzNDU2Nzg5".to_string())
    );
}

#[test]
fn indiacode_reports_new_handle_without_touching_registry() {
    let root = temp_root("indiacode");
    let paths = Paths::from_root(&root);
    fs::write(&paths.registry, REGISTRY).unwrap();
    let fixtures = root.join("fixtures");
    fs::create_dir_all(&fixtures).unwrap();
    fs::write(fixtures.join("indiacode-central.html"), CENTRAL).unwrap();
    fs::write(fixtures.join("indiacode-bihar.html"), BIHAR).unwrap();

    let ctx = Context::new(paths.clone(), Some(fixtures), false);
    let mut report = SyncReport::default();
    indiacode::check(&ctx, &mut report).unwrap();
    assert!(!report.partial);

    let path = paths.inbox.join(format!("indiacode-{}.json", sync::local_date()));
    let rows: Vec<Value> = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(rows.len(), 2, "the registry handle is already canonical");
    assert_eq!(rows[0]["handle"], "11111");
    assert_eq!(rows[0]["act_id"], "ind-central-11111");
    assert_eq!(rows[0]["status"], "new");
    assert_eq!(rows[1]["handle"], "22222");
    assert_eq!(rows[1]["act_id"], "ind-bihar-22222");
    assert_eq!(fs::read_to_string(&paths.registry).unwrap(), REGISTRY);

    let state = sync::load_state(&paths.state).unwrap();
    assert!(state.indiacode_handles.contains_key("11111"));
    assert!(!state.indiacode_handles.contains_key("11008"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn one_timed_out_source_yields_partial_warnings_not_a_failure() {
    let root = temp_root("partial");
    let fixtures = root.join("fixtures");
    fs::create_dir_all(&fixtures).unwrap();
    // Only HF + India Code central + eGazette section 1 are available; the
    // missing fixtures stand in for two sources timing out.
    fs::write(fixtures.join("hf-tree.json"), HF_TREE).unwrap();
    fs::write(fixtures.join("indiacode-central.html"), CENTRAL).unwrap();
    fs::write(fixtures.join("egazette-default.html"), EGAZETTE_DEFAULT).unwrap();
    fs::write(fixtures.join("egazette-section-1.html"), EGAZETTE_1).unwrap();

    let ctx = Context::new(Paths::from_root(&root), Some(fixtures), true);
    let report = sync::run(&ctx, sync::Sources::all());

    assert!(report.partial);
    assert_eq!(report.warnings.len(), 2);
    let sources: Vec<&str> = report.warnings.iter().map(|w| w.source.as_str()).collect();
    assert!(sources.contains(&"indiacode"));
    assert!(sources.contains(&"egazette"));
    assert_eq!(report.sources["hf"].status, "dry-run");

    let saved: SyncReport =
        serde_json::from_str(&fs::read_to_string(&ctx.paths.report).unwrap()).unwrap();
    assert!(saved.partial);
    assert!(!ctx.paths.state.exists(), "dry run never writes persistent state");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn indiacode_parses_dspace_json_items() {
    let payload = r#"{
        "_embedded": {
            "items": [
                { "handle": "123456789/619586", "name": "The Kerala (Alteration of Name) Act, 2026" },
                { "handle": "123456789/619586", "name": "Duplicate should be skipped" },
                {
                    "handle": "123456789/619582",
                    "name": "",
                    "metadata": { "dc.title": [{ "value": "The Tribunals Reforms Act, 2026" }] }
                }
            ]
        }
    }"#;
    let parsed = indiacode::parse_dspace_items(payload).unwrap();
    assert_eq!(
        parsed,
        vec![
            ("619586".to_string(), "The Kerala (Alteration of Name) Act, 2026".to_string()),
            ("619582".to_string(), "The Tribunals Reforms Act, 2026".to_string()),
        ]
    );
}

#[test]
fn egazette_parses_recent_uploads_table() {
    let html = r#"<table id="gvGazetteList">
        <tr>
            <td><span id="gvGazetteList_lbl_Subject_0">The Sample Act, 2026</span></td>
            <td><span id="gvGazetteList_lbl_PartSection_0">Part II-Section 1</span></td>
            <td><span id="gvGazetteList_lbl_PublishDate_0">04-Dec-2026</span></td>
            <td><span id="gvGazetteList_lbl_UGID_0">CG-DL-E-04122026-100001</span></td>
        </tr>
        <tr>
            <td><span id="gvGazetteList_lbl_Subject_1">Notification appointing 01-01-2027 as the date on which the Act shall come into force</span></td>
            <td><span id="gvGazetteList_lbl_PartSection_1">Part II-Section 3-Sub-Section (i)</span></td>
            <td><span id="gvGazetteList_lbl_PublishDate_1">03-Dec-2026</span></td>
            <td><span id="gvGazetteList_lbl_UGID_1">CG-DL-E-03122026-100002</span></td>
        </tr>
        <tr>
            <td><span id="gvGazetteList_lbl_Subject_2">Income tax (Eleventh Amendment) Rules, 2026</span></td>
            <td><span id="gvGazetteList_lbl_PartSection_2">Part II-Section 3-Sub-Section (i)</span></td>
            <td><span id="gvGazetteList_lbl_PublishDate_2">04-Dec-2026</span></td>
            <td><span id="gvGazetteList_lbl_UGID_2">CG-DL-E-04122026-278426</span></td>
        </tr>
        <tr>
            <td><span id="gvGazetteList_lbl_Subject_3">Appointment of 05 Law Officers</span></td>
            <td><span id="gvGazetteList_lbl_PartSection_3">Part IV</span></td>
            <td><span id="gvGazetteList_lbl_PublishDate_3">04-Dec-2026</span></td>
            <td><span id="gvGazetteList_lbl_UGID_3">CG-DL-E-04122026-278417</span></td>
        </tr>
    </table>"#;
    let parsed = egazette::parse_recent_uploads(html);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].gazette_id, "CG-DL-E-04122026-100001");
    assert_eq!(parsed[0].category, Category::PartIiSection1);
    assert_eq!(parsed[0].publish_date, "2026-12-04");
    assert_eq!(parsed[1].gazette_id, "CG-DL-E-03122026-100002");
    assert_eq!(parsed[1].category, Category::Commencement);
    assert_eq!(parsed[1].publish_date, "2026-12-03");
}

fn summary_fixture_root(tag: &str) -> (PathBuf, Context) {
    let root = temp_root(tag);
    let paths = Paths::from_root(&root);
    fs::write(&paths.registry, REGISTRY).unwrap();
    let fixtures = root.join("fixtures");
    fs::create_dir_all(&fixtures).unwrap();
    fs::write(fixtures.join("indiacode-central.html"), CENTRAL).unwrap();
    fs::write(fixtures.join("indiacode-bihar.html"), "<html></html>").unwrap();
    fs::write(fixtures.join("egazette-default.html"), EGAZETTE_DEFAULT).unwrap();
    fs::write(fixtures.join("egazette-section-1.html"), "<html></html>").unwrap();
    fs::write(fixtures.join("egazette-section-3.html"), "<html></html>").unwrap();
    (root, Context::new(paths, Some(fixtures), false))
}

#[test]
fn sync_summary_includes_india_code_when_gazette_is_empty() {
    let (root, ctx) = summary_fixture_root("summary");
    let sources = sync::Sources { hf: false, indiacode: true, egazette: true };
    let report = sync::run(&ctx, sources);
    assert!(!report.partial);
    let path = ctx.paths.inbox.join("LATEST_SUMMARY.md");
    let summary = fs::read_to_string(&path).unwrap();
    assert!(summary.contains("## eGazette\n\n0 new gazette item(s) from 2 listing(s)"));
    assert!(summary.contains("## India Code\n\n1 new/modified handle(s) across 2 listing(s)"));
    assert!(summary.contains("The Sample Central Act, 2026"));
    assert!(summary.contains("handle `11111`"));
    assert!(summary.contains("`ind-central-11111` (provisional)"));
    assert!(summary.contains("## Hugging Face\n\nNot checked."));
    assert!(summary.contains("No source warnings."));
    assert_eq!(fs::read_to_string(&ctx.paths.registry).unwrap(), REGISTRY);

    // A rerun should not copy previous findings out of the dated inbox.
    let report = sync::run(&ctx, sources);
    assert!(!report.partial);
    let summary = fs::read_to_string(path).unwrap();
    assert!(summary.contains("0 new/modified handle(s)"));
    assert!(!summary.contains("handle `11111`"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sync_summary_keeps_india_code_when_gazette_is_unavailable() {
    let (root, ctx) = summary_fixture_root("summary-partial");
    for file in ["egazette-default.html", "egazette-section-1.html", "egazette-section-3.html"] {
        fs::remove_file(ctx.fixture_dir.as_ref().unwrap().join(file)).unwrap();
    }
    let report = sync::run(&ctx, sync::Sources { hf: false, indiacode: true, egazette: true });
    assert!(report.partial);
    let summary = fs::read_to_string(ctx.paths.inbox.join("LATEST_SUMMARY.md")).unwrap();
    assert!(summary.contains("## eGazette\n\n**Partial check**"));
    assert!(summary.contains("0 new gazette item(s) from 0 listing(s)"));
    assert!(summary.contains("handle `11111`"));
    assert!(summary.contains("## Warnings"));
    assert!(summary.contains("listing failed"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn dry_run_does_not_replace_summary_or_persist_findings() {
    let (root, mut ctx) = summary_fixture_root("summary-dry");
    ctx.dry_run = true;
    fs::create_dir_all(&ctx.paths.inbox).unwrap();
    let path = ctx.paths.inbox.join("LATEST_SUMMARY.md");
    fs::write(&path, "previous summary").unwrap();
    let report = sync::run(&ctx, sync::Sources { hf: false, indiacode: true, egazette: true });
    assert!(!report.partial);
    assert_eq!(fs::read_to_string(&path).unwrap(), "previous summary");
    assert!(!ctx.paths.state.exists());
    assert_eq!(fs::read_dir(&ctx.paths.inbox).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&root);
}
