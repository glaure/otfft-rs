//! The download of the C++ OTFFT library (UI-21), against canned answers: no network, no real file.

use otfft_bench_core::fetch::{self, FetchError, Http, plan, plan_from_manifest};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::HashMap;

const MANIFEST: &[u8] = include_bytes!("data/manifest-v11.6.0-rc3.json");
const TAG: &str = "v11.6.0-rc3";

struct Fake {
    answers: HashMap<String, Vec<u8>>,
    asked: RefCell<Vec<String>>,
}

impl Http for Fake {
    fn get(&self, url: &str, limit: u64) -> Result<Vec<u8>, FetchError> {
        self.asked.borrow_mut().push(url.to_string());
        let body = self.answers.get(url).ok_or_else(|| FetchError::Network(format!("no answer for {url}")))?;
        assert!(body.len() as u64 <= limit, "the limit is the size of the manifest");
        Ok(body.clone())
    }
}

fn releases(json: &str) -> Fake {
    let mut answers = HashMap::new();
    answers.insert("https://api.github.com/repos/DEWETRON/otfft/releases?per_page=30".to_string(), json.as_bytes().to_vec());
    answers.insert(format!("https://github.com/DEWETRON/otfft/releases/download/{TAG}/manifest.json"), MANIFEST.to_vec());
    Fake { answers, asked: RefCell::new(Vec::new()) }
}

const LIST: &str = r#"[
  {"tag_name": "v12.0.0", "prerelease": false, "draft": true, "assets": [{"name": "manifest.json"}]},
  {"tag_name": "v11.6.0-rc3", "prerelease": true, "draft": false, "assets": [{"name": "manifest.json"}, {"name": "x"}]},
  {"tag_name": "v11.5.0", "prerelease": false, "draft": false, "assets": []}
]"#;

fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// A manifest of `tag` with one Windows library whose content is `bytes`, and a licence for all.
fn small_manifest(tag: &str, bytes: &[u8], abi: i32) -> Vec<u8> {
    format!(
        r#"{{"schema":1,"tag":"{tag}","prerelease":true,"library_version":"1.0","abi_version":{abi},"files":[
          {{"name":"lib-win.dll","install_name":"otfft_c.dll","role":"library","os":"windows","arch":"x86_64","sha256":"{}","size":{}}},
          {{"name":"LICENSE.txt","install_name":"LICENSE.txt","role":"license","os":"all","arch":"all","sha256":"{}","size":3}},
          {{"name":"big.pdb","install_name":"otfft_c.pdb","role":"symbols","os":"windows","arch":"x86_64","sha256":"00","size":9}}]}}"#,
        sha(bytes),
        bytes.len(),
        sha(b"mit")
    )
    .into_bytes()
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("otfft-bench-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// D132: the downloaded libraries are offered newest release first; a folder without this system's
/// library is left out, one whose name is no version comes last.
#[test]
fn downloaded_libraries_come_newest_release_first() {
    let dir = temp_dir("downloaded");
    assert!(fetch::downloaded(&dir).is_empty(), "no folder, no library");
    let name = format!("{}otfft_c{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    for tag in ["v11.5.0", "v11.6.0-rc3", "v11.6.0-rc10", "v11.6.0", "v11.10.0-rc1", "local", "v11.6.0-rc4"] {
        let d = dir.join("cpp").join(tag);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(&name), b"").unwrap();
    }
    std::fs::create_dir_all(dir.join("cpp").join("v12.0.0")).unwrap();
    let tags: Vec<String> = fetch::downloaded(&dir)
        .iter()
        .map(|p| p.parent().unwrap().file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(tags, ["v11.10.0-rc1", "v11.6.0", "v11.6.0-rc10", "v11.6.0-rc4", "v11.6.0-rc3", "v11.5.0", "local"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn only_a_prerelease_is_found_when_that_is_all_there_is_and_it_is_not_asked_for() {
    let http = releases(LIST);
    let e = plan(&http, "windows", "x86_64", false).unwrap_err();
    assert!(matches!(e, FetchError::NoRelease { prerelease_allowed: false }), "{e}");
    let p = plan(&http, "windows", "x86_64", true).expect("with pre-releases allowed");
    assert_eq!(p.tag, TAG);
    assert!(p.prerelease);
}

/// The newest release (rc4, C++ D93: `AUTO` picks AVX-512) has the same files per system as rc3 (D126).
const MANIFEST_RC4: &[u8] = include_bytes!("data/manifest-v11.6.0-rc4.json");

#[test]
fn the_files_are_chosen_by_os_arch_and_role_and_the_symbols_stay_out() {
    for (manifest, tag) in [(MANIFEST, TAG), (MANIFEST_RC4, "v11.6.0-rc4")] {
        for (os, arch, library, others) in [
            ("windows", "x86_64", "otfft_c.dll", vec!["LICENSE.txt"]),
            ("linux", "x86_64", "libotfft_c.so", vec!["LICENSE.txt"]),
            ("macos", "aarch64", "libotfft_c.dylib", vec!["libomp.dylib", "LICENSE-libomp.txt", "LICENSE.txt"]),
        ] {
            let p = plan_from_manifest(manifest, tag, os, arch).unwrap();
            assert_eq!(p.library().install_name, library);
            let mut names: Vec<&str> = p.files.iter().map(|f| f.install_name.as_str()).filter(|n| *n != library).collect();
            names.sort_unstable();
            let mut want = others;
            want.sort_unstable();
            assert_eq!(names, want, "{os} {arch}");
            assert!(p.files.iter().all(|f| f.role != "symbols"), "no pdb");
            let base = format!("https://github.com/DEWETRON/otfft/releases/download/{tag}/");
            assert!(p.files.iter().all(|f| f.url.starts_with(&base)), "{tag}");
            assert!(p.total_size() > 0);
        }
    }
}

#[test]
fn a_system_without_a_library_is_named_in_the_error() {
    let e = plan_from_manifest(MANIFEST, TAG, "linux", "aarch64").unwrap_err();
    assert!(matches!(e, FetchError::NoTarget { .. }), "{e}");
    assert!(e.to_string().contains("linux aarch64"));
}

#[test]
fn another_interface_version_or_schema_or_tag_is_refused() {
    let e = plan_from_manifest(&small_manifest(TAG, b"x", 2), TAG, "windows", "x86_64").unwrap_err();
    assert!(matches!(e, FetchError::Abi { found: 2, known: 1, .. }), "{e}");
    let e = plan_from_manifest(&small_manifest("v9", b"x", 1), TAG, "windows", "x86_64").unwrap_err();
    assert!(matches!(e, FetchError::Format(_)), "{e}");
    let text = String::from_utf8(small_manifest(TAG, b"x", 1)).unwrap().replace("\"schema\":1", "\"schema\":2");
    assert!(plan_from_manifest(text.as_bytes(), TAG, "windows", "x86_64").is_err());
}

#[test]
fn a_file_name_with_a_path_in_it_is_refused() {
    let text = String::from_utf8(small_manifest(TAG, b"x", 1)).unwrap().replace("otfft_c.dll", "..\\\\evil.dll");
    let e = plan_from_manifest(text.as_bytes(), TAG, "windows", "x86_64").unwrap_err();
    assert!(matches!(e, FetchError::Format(_)), "{e}");
}

#[test]
fn the_requests_are_the_list_the_manifest_and_the_files_by_name_only() {
    let http = releases(LIST);
    plan(&http, "windows", "x86_64", true).unwrap();
    assert_eq!(
        *http.asked.borrow(),
        vec![
            "https://api.github.com/repos/DEWETRON/otfft/releases?per_page=30".to_string(),
            "https://github.com/DEWETRON/otfft/releases/download/v11.6.0-rc3/manifest.json".to_string(),
        ]
    );
}

#[test]
fn a_checked_file_is_stored_under_its_install_name_and_not_fetched_twice() {
    let lib = b"library bytes";
    let manifest = small_manifest(TAG, lib, 1);
    let p = plan_from_manifest(&manifest, TAG, "windows", "x86_64").unwrap();
    let mut http = Fake { answers: HashMap::new(), asked: RefCell::new(Vec::new()) };
    http.answers.insert(p.files[0].url.clone(), lib.to_vec());
    http.answers.insert(p.files[1].url.clone(), b"mit".to_vec());
    let dir = temp_dir("ok");
    let mut seen = Vec::new();
    let path = fetch::download(&http, &p, &dir, &mut |i, n| seen.push((i, n.to_string()))).unwrap();
    assert_eq!(path, dir.join("cpp").join(TAG).join("otfft_c.dll"));
    assert_eq!(std::fs::read(&path).unwrap(), lib);
    assert_eq!(std::fs::read(dir.join("cpp").join(TAG).join("LICENSE.txt")).unwrap(), b"mit");
    assert_eq!(seen.last().unwrap().0, 2);
    assert_eq!(http.asked.borrow().len(), 2);
    fetch::download(&http, &p, &dir, &mut |_, _| {}).unwrap();
    assert_eq!(http.asked.borrow().len(), 2, "files that match are kept");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_with_another_hash_or_size_is_refused_and_nothing_is_left() {
    let lib = b"library bytes";
    let p = plan_from_manifest(&small_manifest(TAG, lib, 1), TAG, "windows", "x86_64").unwrap();
    for wrong in [b"library bytez".to_vec(), b"short".to_vec()] {
        let mut http = Fake { answers: HashMap::new(), asked: RefCell::new(Vec::new()) };
        http.answers.insert(p.files[0].url.clone(), wrong);
        let dir = temp_dir("bad");
        let e = fetch::download(&http, &p, &dir, &mut |_, _| {}).unwrap_err();
        assert!(matches!(e, FetchError::Mismatch { .. }), "{e}");
        let folder = dir.join("cpp").join(TAG);
        let left: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
        assert!(left.is_empty(), "nothing stored, not even a temporary file: {left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_stored_file_that_was_changed_is_fetched_again() {
    let lib = b"library bytes";
    let p = plan_from_manifest(&small_manifest(TAG, lib, 1), TAG, "windows", "x86_64").unwrap();
    let mut http = Fake { answers: HashMap::new(), asked: RefCell::new(Vec::new()) };
    http.answers.insert(p.files[0].url.clone(), lib.to_vec());
    http.answers.insert(p.files[1].url.clone(), b"mit".to_vec());
    let dir = temp_dir("changed");
    let path = fetch::download(&http, &p, &dir, &mut |_, _| {}).unwrap();
    std::fs::write(&path, b"tampered").unwrap();
    fetch::download(&http, &p, &dir, &mut |_, _| {}).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), lib);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_data_folder_is_the_apps_own() {
    if let Some(d) = fetch::data_dir() {
        assert!(d.ends_with("otfft-bench"));
    }
}
