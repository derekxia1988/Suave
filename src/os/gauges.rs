//! What the bar may say beside the processor and the memory: how busy the graphics card is and what goes over the network. Asked every two
//! seconds on a thread that is there only while one of them is in the bar and the bar can be seen.
use super::{vitals, Post};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::LUID;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gauges {
    /// 0 to 1.
    pub graphics: f32,
    /// Bytes a second, in and out.
    pub down: f64,
    pub up: f64,
}
/// Which of the two are asked for: the graphics card, and the network.
static WANTED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
pub fn want(graphics: bool, network: bool) {
    WANTED[0].store(graphics, SeqCst);
    WANTED[1].store(network, SeqCst);
}

const EVERY: Duration = Duration::from_secs(2);
/// The first two looks lie close together, so that there is something to see soon.
const FIRST: Duration = Duration::from_millis(500);

/// Until the sender is dropped.
pub fn start(post: Post<Gauges>) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    super::spawn("gauges", move || {
        let (mut card, mut traffic, mut at) = (Gpu::default(), None, Instant::now());
        let mut pause = Duration::ZERO;
        while rx.recv_timeout(pause) == Err(RecvTimeoutError::Timeout) {
            let begun = pause.is_zero();
            pause = if begun { FIRST } else { EVERY };
            let [graphics, network] = [0, 1].map(|k: usize| WANTED[k].load(SeqCst));
            let mut g = Gauges::default();
            if graphics {
                g.graphics = card.sample().unwrap_or(0.0);
            } else {
                // Asked for again later, it begins anew.
                card = Gpu::default();
            }
            let secs = std::mem::replace(&mut at, Instant::now()).elapsed().as_secs_f64().max(0.001);
            let now = network.then(vitals::traffic);
            if let (Some(a), Some(b)) = (&traffic, &now) {
                (g.down, g.up) = vitals::flow(a, b, secs);
            }
            traffic = now;
            if !begun {
                post(g);
            }
        }
    });
    tx
}

/// How long the engine that draws of each card has run, as Windows counts it for the Task Manager too. Every engine asked about costs a tenth
/// of a millisecond or more, and a card has a dozen, so only the first of each is asked: the one for 3D. No handle is held between two looks.
#[derive(Default)]
struct Gpu {
    cards: Vec<LUID>,
    /// Running time of each at the last look, in tenths of a microsecond, and when that was.
    last: Vec<u64>,
    at: Option<Instant>,
}
/// Each card that Windows has. Software that draws is no card.
fn cards() -> Vec<LUID> {
    let mut list = [D3DKMT_ADAPTERINFO::default(); 16];
    let mut ask = D3DKMT_ENUMADAPTERS2 { NumAdapters: list.len() as u32, pAdapters: list.as_mut_ptr() };
    if unsafe { D3DKMTEnumAdapters2(&mut ask) }.is_err() {
        return vec![];
    }
    let mut all = vec![];
    for a in list.iter().take(ask.NumAdapters as usize) {
        let mut kind = D3DKMT_ADAPTERTYPE::default();
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: a.hAdapter,
            Type: KMTQAITYPE_ADAPTERTYPE,
            pPrivateDriverData: std::ptr::from_mut(&mut kind).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTERTYPE>() as u32,
        };
        // The first bit says that it can draw, the third that it is software. One that only shows, as at the end of a cable of its own, has no
        // engine to ask about.
        let known = unsafe { D3DKMTQueryAdapterInfo(&mut q) }.is_ok();
        if known && unsafe { kind.Anonymous.Value } & 5 == 1 {
            all.push(a.AdapterLuid);
        }
        let _ = unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: a.hAdapter }) };
    }
    all
}
/// The running time of the first engine of a card.
fn ran(card: LUID) -> Option<u64> {
    // All of it zero but the question; it is large, so it does not go on the stack.
    let mut q: Box<D3DKMT_QUERYSTATISTICS> = Box::new(unsafe { std::mem::zeroed() });
    (q.Type, q.AdapterLuid) = (D3DKMT_QUERYSTATISTICS_NODE, card);
    q.Anonymous.QueryNode = D3DKMT_QUERYSTATISTICS_QUERY_NODE { NodeId: 0 };
    // The answer is written into the same box, whatever the library says of it.
    unsafe { D3DKMTQueryStatistics(std::ptr::from_mut(q.as_mut())) }.is_ok().then(|| unsafe { q.QueryResult.NodeInformation.GlobalInformation.RunningTime } as u64)
}
impl Gpu {
    /// How busy the busiest card was since the last look. None at the first look, and where Windows does not say.
    fn sample(&mut self) -> Option<f32> {
        if self.cards.is_empty() {
            self.cards = cards();
            self.last.clear();
        }
        let now = Instant::now();
        let ran: Vec<u64> = self.cards.iter().filter_map(|c| ran(*c)).collect();
        if ran.len() != self.cards.len() {
            // A card has gone, or its driver has started anew: see again next time.
            self.cards.clear();
            return None;
        }
        let before = std::mem::replace(&mut self.last, ran);
        let was = self.at.replace(now)?;
        busiest(&before, &self.last, (now - was).as_nanos() as u64 / 100)
    }
}
/// The share of the time the busiest ran. None if the lists do not match or no time has passed.
fn busiest(before: &[u64], now: &[u64], passed: u64) -> Option<f32> {
    if before.len() != now.len() || passed == 0 {
        return None;
    }
    let most = before.iter().zip(now).map(|(a, b)| b.saturating_sub(*a)).max()?;
    Some((most as f64 / passed as f64).clamp(0.0, 1.0) as f32)
}
/// Shorter than in words, for the bar: "1.2 MB", "80 KB", "0 KB", and without a space where it stands upright.
pub fn short(n: f64, upright: bool) -> String {
    let all = vitals::bytes(n);
    if upright {
        all.replace(' ', "").trim_end_matches('B').to_owned()
    } else {
        all
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn the_busiest_card_counts() {
        assert_eq!(busiest(&[100, 0], &[150, 25], 100), Some(0.5));
        assert_eq!(busiest(&[100], &[900], 100), Some(1.0));
        assert_eq!(busiest(&[100], &[50], 100), Some(0.0), "a counter that began anew");
        assert_eq!((busiest(&[1], &[1, 2], 10), busiest(&[1], &[2], 0), busiest(&[], &[], 10)), (None, None, None));
    }
    #[test]
    fn it_is_said_shortly() {
        let mb = 1024.0 * 1024.0;
        assert_eq!([short(1.25 * mb, false), short(0.0, false)], ["1.2 MB", "0 KB"]);
        assert_eq!([short(1.25 * mb, true), short(81920.0, true), short(300.0 * mb, true)], ["1.2M", "80K", "300M"]);
    }
    /// Whatever card this computer has, if any.
    #[test]
    fn it_tells_until_nobody_listens() {
        want(true, true);
        let (tx, rx) = channel();
        let hold = start(std::sync::Arc::new(move |g: Gauges| _ = tx.send(g)));
        let g = rx.recv_timeout(Duration::from_secs(20)).unwrap();
        assert!((0.0..=1.0).contains(&g.graphics) && g.down >= 0.0 && g.up >= 0.0);
        drop(hold);
        while rx.recv_timeout(Duration::from_secs(20)).is_ok() {}
    }
}
