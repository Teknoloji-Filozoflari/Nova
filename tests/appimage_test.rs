//! AppImage'ların gerçekten indirilip kurulması ve kaldırılması.
//!
//! İnternetten yüzlerce megabayt indirir ve hesaba uygulama kurar; bu yüzden
//! kendiliğinden çalışmaz. CI, atılacak bir makinede çağırır:
//! `cargo test --test appimage_test -- --ignored --nocapture`

#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use nova::content::desktop as listed;
use nova::desktop::{install, programs, removal, Program, Source};
use nova::machine::System;
use nova::settings::Here;
use nova::store::step::{run, Step};
use nova::store::way::InstallHost;
use std::sync::atomic::AtomicBool;

fn copy_of(id: &str) -> Option<Program> {
    let found = programs(&Here, System::Arch, "tr").into_iter();
    let mut own = found.filter(|program| program.source == Source::AppImage);
    own.find(|program| program.app.as_deref() == Some(id))
}

fn all_done(steps: &[Step]) {
    let never = AtomicBool::new(false);
    for step in steps {
        let done = run(step, &mut |line| println!("    {line}"), &never);
        assert!(done.is_ok(), "{step:?}: {done:?}");
    }
}

/// Biri özetlerini `SHA256SUMS.txt` adıyla yayımlar, öbürünün yalnızca
/// önizlemesi vardır. Arch gibi davranılır: orada paketleri yoktur.
#[test]
#[ignore = "yüzlerce megabayt indirir, hesaba uygulama kurar"]
fn appimages_are_fetched_installed_found_and_removed() {
    let host = InstallHost::elsewhere(System::Arch);
    for id in ["piksel-nonogram", "veri-ufku"] {
        println!("== {id}");
        let (_, steps) = install(listed().app(id).unwrap(), &host).unwrap();
        all_done(&steps);
        let program = copy_of(id).expect("kuruldu ama tanınmadı");
        println!("  {program:?}");
        all_done(&removal(&program, &host).unwrap());
        assert_eq!(copy_of(id), None);
    }
}
