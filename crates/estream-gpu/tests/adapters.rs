//! Picking the GPU by the user's choice, on whatever GPUs this machine has.

use estream_gpu::{AdapterPick, GpuContext, GpuOptions, Selection, adapters};

fn automatic() -> Option<GpuContext> {
    GpuContext::new_headless(&GpuOptions::default()).ok()
}

#[test]
fn automatic_reports_its_reason_and_the_gpus() {
    let Some(gpu) = automatic() else { return };
    println!("GPUs: {:?}", gpu.gpus);
    println!("using {} ({:?})", gpu.info.name, gpu.selection);
    assert!(matches!(gpu.selection, Selection::Automatic(_)));
    assert!(!gpu.gpus.is_empty());
    assert_eq!(adapters::list(), *gpu.gpus);
}

#[test]
fn every_listed_gpu_can_be_chosen() {
    if automatic().is_none() {
        return;
    }
    for g in adapters::list().iter().filter(|g| !g.software) {
        let gpu = GpuContext::new_headless(&GpuOptions {
            adapter: Some(AdapterPick::of(g)),
            ..Default::default()
        })
        .expect("a listed GPU opens");
        assert_eq!(gpu.selection, Selection::Chosen, "{}", g.name);
        assert_eq!(gpu.info.name, g.name);
    }
}

#[test]
fn a_missing_choice_falls_back_to_automatic() {
    if automatic().is_none() {
        return;
    }
    let gpu = GpuContext::new_headless(&GpuOptions {
        adapter: Some(AdapterPick {
            name: "A GPU that was taken out".into(),
            vendor: 0x10de,
            device: 0xffff,
        }),
        ..Default::default()
    })
    .expect("Automatic opens");
    assert!(matches!(gpu.selection, Selection::Missing(_)));
}
