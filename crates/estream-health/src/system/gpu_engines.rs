//! Total GPU load from the adapters' own engine statistics: how long each 3D engine was busy,
//! for all processes together. These are the numbers Task Manager's GPU graphs use. Reading
//! them is a few kernel calls per adapter, where the `GPU Engine` performance counter has one
//! instance per process and engine (hundreds while a game runs) and costs far more CPU to
//! collect.

use std::time::Instant;
use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_ADAPTERINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2, D3DKMT_NODEMETADATA,
    D3DKMT_QUERYADAPTERINFO, D3DKMT_QUERYSTATISTICS, D3DKMT_QUERYSTATISTICS_ADAPTER,
    D3DKMT_QUERYSTATISTICS_NODE, D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo,
    D3DKMTQueryStatistics, DXGK_ENGINE_TYPE_3D, KMTQAITYPE_NODEMETADATA,
};
use windows::Win32::Foundation::LUID;

/// One adapter's 3D engines and their running time at the last sample.
struct Adapter {
    luid: LUID,
    /// (node id, running time in 100 ns units at the last sample).
    nodes: Vec<(u32, i64)>,
}

pub(super) struct Engines {
    adapters: Vec<Adapter>,
    at: Instant,
}

impl Engines {
    /// Finds every adapter's 3D engines. `None` if the statistics can't be read (then the
    /// caller uses the performance counter).
    pub fn open() -> Option<Self> {
        let infos = enumerate()?;
        let _close = Handles(infos.iter().map(|i| i.hAdapter).collect());
        let mut adapters = Vec::new();
        for info in &infos {
            let nodes: Vec<(u32, i64)> = (0..node_count(info.AdapterLuid)?)
                .filter(|&n| is_3d(info.hAdapter, n))
                .filter_map(|n| Some((n, running_time(info.AdapterLuid, n)?)))
                .collect();
            if !nodes.is_empty() {
                adapters.push(Adapter {
                    luid: info.AdapterLuid,
                    nodes,
                });
            }
        }
        (!adapters.is_empty()).then(|| Self {
            adapters,
            at: Instant::now(),
        })
    }

    /// Percent of the busiest 3D engine on the busiest adapter since the last call, or `None`
    /// if an engine can no longer be read.
    pub fn load(&mut self) -> Option<f64> {
        let now = Instant::now();
        // Running times are in 100 ns units.
        let wall = now.duration_since(self.at).as_secs_f64() * 1e7;
        self.at = now;
        let mut busiest: f64 = 0.0;
        for adapter in &mut self.adapters {
            for (node, before) in &mut adapter.nodes {
                let t = running_time(adapter.luid, *node)?;
                if wall > 0.0 {
                    busiest = busiest.max(t.saturating_sub(*before) as f64 / wall * 100.0);
                }
                *before = t;
            }
        }
        Some(busiest.clamp(0.0, 100.0))
    }
}

/// The adapters. Their handles are open: the caller closes them.
fn enumerate() -> Option<Vec<D3DKMT_ADAPTERINFO>> {
    let mut list = D3DKMT_ENUMADAPTERS2::default();
    // SAFETY: a null array asks for the count only.
    if unsafe { D3DKMTEnumAdapters2(&mut list) }.is_err() || list.NumAdapters == 0 {
        return None;
    }
    let mut infos = vec![D3DKMT_ADAPTERINFO::default(); list.NumAdapters as usize];
    list.pAdapters = infos.as_mut_ptr();
    // SAFETY: the array holds NumAdapters entries.
    if unsafe { D3DKMTEnumAdapters2(&mut list) }.is_err() {
        return None;
    }
    infos.truncate(list.NumAdapters as usize);
    Some(infos)
}

/// Closes the adapter handles [`enumerate`] opened, once the node metadata has been read.
struct Handles(Vec<u32>);

impl Drop for Handles {
    fn drop(&mut self) {
        for &h in &self.0 {
            // SAFETY: handles from D3DKMTEnumAdapters2, closed once.
            let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: h }) };
        }
    }
}

fn node_count(luid: LUID) -> Option<u32> {
    let mut q = query(luid);
    q.Type = D3DKMT_QUERYSTATISTICS_ADAPTER;
    // SAFETY: a zeroed query for this adapter; the result union is read for the type asked.
    unsafe {
        D3DKMTQueryStatistics(&q).ok().ok()?;
        Some(q.QueryResult.AdapterInformation.NodeCount)
    }
}

fn is_3d(adapter: u32, node: u32) -> bool {
    let mut meta = D3DKMT_NODEMETADATA {
        NodeOrdinalAndAdapterIndex: node,
        ..Default::default()
    };
    let mut info = D3DKMT_QUERYADAPTERINFO {
        hAdapter: adapter,
        Type: KMTQAITYPE_NODEMETADATA,
        pPrivateDriverData: (&mut meta as *mut D3DKMT_NODEMETADATA).cast(),
        PrivateDriverDataSize: std::mem::size_of::<D3DKMT_NODEMETADATA>() as u32,
    };
    // SAFETY: `info` points at `meta`, which outlives the call and has the size given.
    if unsafe { D3DKMTQueryAdapterInfo(&mut info) }.is_err() {
        return false;
    }
    // SAFETY: the struct is packed, so the field is read unaligned.
    let engine = unsafe { std::ptr::addr_of!(meta.NodeData.EngineType).read_unaligned() };
    engine == DXGK_ENGINE_TYPE_3D
}

/// A node's running time for all processes, in 100 ns units.
fn running_time(luid: LUID, node: u32) -> Option<i64> {
    let mut q = query(luid);
    q.Type = D3DKMT_QUERYSTATISTICS_NODE;
    q.Anonymous.QueryNode.NodeId = node;
    // SAFETY: a zeroed query for this adapter and node; the result union is read for the type
    // asked.
    unsafe {
        D3DKMTQueryStatistics(&q).ok().ok()?;
        Some(q.QueryResult.NodeInformation.GlobalInformation.RunningTime)
    }
}

fn query(luid: LUID) -> D3DKMT_QUERYSTATISTICS {
    // SAFETY: a plain C struct of integers and unions, for which all-zero is valid.
    let mut q: D3DKMT_QUERYSTATISTICS = unsafe { std::mem::zeroed() };
    q.AdapterLuid = luid;
    q
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_load_for_this_machines_gpus() {
        let Some(mut engines) = Engines::open() else {
            eprintln!("skipping: no GPU engine statistics");
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(200));
        let load = engines.load().expect("engines readable");
        assert!((0.0..=100.0).contains(&load), "{load}");
    }
}
