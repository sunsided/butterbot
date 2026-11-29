//! From a captured burst to a signal that can be replayed, after `IRSignalProc` of the
//! C++ firmware.
//!
//! The receiver of the module does not demodulate, so a capture is the carrier itself,
//! cycle by cycle. The steps: merge the cycles into marks and spaces and measure the
//! carrier, drop noise, group frames that look alike, average the group that is the
//! command, and find out how a held button repeats.

use super::Symbol;

/// The most marks a signal may have.
pub const MAX_SYMBOLS: usize = 128;

/// The most carrier cycles one captured frame may have; a full buffer means the frame
/// was cut off.
pub const RAW_MAX_SYMBOLS: usize = 1_536;

/// The most frames one capture holds.
pub const MAX_FRAMES: usize = 8;

/// A space shorter than this, in microseconds, is the carrier and not a gap.
const CARRIER_GAP_MAX_US: u32 = 100;

/// How far two durations may differ and still be the same, in percent.
const TOLERANCE_PERCENT: u32 = 25;

/// The least difference two durations are allowed, in microseconds.
const TOLERANCE_FLOOR_US: u32 = 200;

/// How far a duration may be over the mean of its group, in percent.
const SNAP_PERCENT: u32 = 20;

/// The shortest duration a symbol may get; a zero inside a frame would end the
/// transmission.
const MIN_DURATION_US: u32 = 2;

/// The shortest time between two frames that counts as a repeat, in microseconds.
const MIN_PERIOD_US: i64 = 15_000;

/// The longest: beyond it the frames are two presses.
const MAX_PERIOD_US: i64 = 250_000;

/// How long the line has to be idle for a frame to end, in microseconds.
const FRAME_IDLE_US: i64 = 10_000;

/// No supported protocol has a command with fewer marks, unless it repeats.
const PLAUSIBLE_MIN_SYMBOLS: usize = 8;

/// A repeated frame this short is a repeat stub and not a command.
const STUB_MAX_SYMBOLS: usize = 4;

/// A mark shorter than this, in microseconds, is noise.
const MIN_MARK_US: u16 = 150;

/// A frame that differs from the command counts as its repeat only up to this length.
const MAX_DISTINCT_REPEAT_SYMBOLS: usize = 32;

/// How often a command is sent when the remote repeats it unchanged.
const IDENTICAL_REPEAT_SENDS: u8 = 5;

/// One frame as it was captured.
#[derive(Debug, Clone, Default)]
pub struct RawFrame {
    /// The carrier cycles.
    pub symbols: Vec<Symbol>,
    /// When the frame was complete, in microseconds on any clock.
    pub done_at_us: i64,
}

/// A signal that can be replayed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Signal {
    /// The marks and spaces of one frame; 1 to [`MAX_SYMBOLS`].
    pub frame: Vec<Symbol>,
    /// How many times the frame is sent for one press.
    pub send_count: u8,
    /// The time from one frame to the next, in microseconds; 0 if unknown.
    pub period_us: u32,
    /// The carrier in Hz; 0 if unknown.
    pub carrier_hz: u32,
    /// The part of a carrier cycle that is on, in percent; 0 if unknown.
    pub carrier_duty_percent: u8,
}

/// What the carrier cycles of a capture add up to.
#[derive(Debug, Clone, Copy, Default)]
struct Carrier {
    /// The sum of the cycle times, in microseconds.
    period_sum_us: u64,
    /// The sum of the on times, in microseconds.
    on_sum_us: u64,
    /// The number of cycles.
    cycles: u32,
}

impl Carrier {
    /// Adds the cycles of another frame.
    fn add(&mut self, other: Self) {
        self.period_sum_us += other.period_sum_us;
        self.on_sum_us += other.on_sum_us;
        self.cycles += other.cycles;
    }

    /// The carrier in Hz and its duty in percent; 0 for what is not plausible.
    fn measured(self) -> (u32, u8) {
        if self.period_sum_us == 0 {
            return (0, 0);
        }

        let hz = u64::from(self.cycles) * 1_000_000 / self.period_sum_us;

        if !(30_000..=60_000).contains(&hz) {
            return (0, 0);
        }

        let duty = self.on_sum_us * 100 / self.period_sum_us;
        let duty = if (20..=50).contains(&duty) { duty } else { 0 };

        (
            u32::try_from(hz).unwrap_or(0),
            u8::try_from(duty).unwrap_or(0),
        )
    }
}

/// A frame as marks and spaces, with where it came from.
struct Envelope {
    /// The marks and spaces.
    symbols: Vec<Symbol>,
    /// When the frame was complete.
    done_at_us: i64,
    /// The place of the frame in the capture.
    raw_index: usize,
}

impl Envelope {
    /// How long the frame is, in microseconds.
    fn duration_us(&self) -> i64 {
        self.symbols
            .iter()
            .map(|symbol| i64::from(symbol.first_us) + i64::from(symbol.second_us))
            .sum()
    }

    /// When the frame began. The capture reports a frame one idle time after its end.
    fn started_at_us(&self) -> i64 {
        self.done_at_us - FRAME_IDLE_US - self.duration_us()
    }
}

/// Merges carrier cycles into marks and spaces. `None` for an empty or cut-off frame and
/// for one with more marks than any supported protocol has.
fn demodulate(raw: &[Symbol]) -> Option<(Vec<Symbol>, Carrier)> {
    if raw.is_empty() || raw.len() >= RAW_MAX_SYMBOLS {
        return None;
    }

    let mut envelope = Vec::new();
    let mut carrier = Carrier::default();
    let mut mark_us = 0;

    for (index, cycle) in raw.iter().enumerate() {
        let on = u32::from(cycle.first_us);
        let off = u32::from(cycle.second_us);
        let last = index + 1 == raw.len() || off == 0;

        if !last && off < CARRIER_GAP_MAX_US {
            mark_us += on + off;
            carrier.period_sum_us += u64::from(on + off);
            carrier.on_sum_us += u64::from(on);
            carrier.cycles += 1;
            continue;
        }

        if envelope.len() >= MAX_SYMBOLS {
            return None;
        }

        envelope.push(Symbol::clamped(mark_us + on, if last { 0 } else { off }));
        mark_us = 0;

        if last {
            break;
        }
    }

    Some((envelope, carrier))
}

/// Whether two durations are the same within the tolerance.
fn durations_similar(a: u16, b: u16) -> bool {
    let (a, b) = (u32::from(a), u32::from(b));
    let tolerance = TOLERANCE_FLOOR_US.max(a.max(b) * TOLERANCE_PERCENT / 100);

    a.abs_diff(b) <= tolerance
}

/// Whether two frames are the same signal. The last space is cut off by the end of the
/// frame and does not count.
fn frames_similar(a: &[Symbol], b: &[Symbol]) -> bool {
    let Some(last) = a.len().checked_sub(1) else {
        return false;
    };

    a.len() == b.len()
        && a.iter().zip(b).enumerate().all(|(index, (a, b))| {
            durations_similar(a.first_us, b.first_us)
                && (index == last || durations_similar(a.second_us, b.second_us))
        })
}

/// Sorts the frames into groups of frames that look alike. Returns the group of each
/// frame and, for each group, its first frame.
fn cluster(frames: &[Envelope]) -> (Vec<usize>, Vec<usize>) {
    let mut cluster_of = Vec::with_capacity(frames.len());
    let mut first_of: Vec<usize> = Vec::new();

    for (index, frame) in frames.iter().enumerate() {
        let known = first_of
            .iter()
            .position(|&first| frames_similar(&frame.symbols, &frames[first].symbols));

        cluster_of.push(known.unwrap_or(first_of.len()));

        if known.is_none() {
            first_of.push(index);
        }
    }

    (cluster_of, first_of)
}

/// The mean of the frames of a group, duration by duration.
fn average(frames: &[Envelope], cluster_of: &[usize], cluster: usize) -> Vec<Symbol> {
    let members: Vec<&Envelope> = frames
        .iter()
        .zip(cluster_of)
        .filter(|&(_, &of)| of == cluster)
        .map(|(frame, _)| frame)
        .collect();
    let Some(first) = members.first() else {
        return Vec::new();
    };
    let count = u32::try_from(members.len()).unwrap_or(u32::MAX);
    let mut mean: Vec<Symbol> = (0..first.symbols.len())
        .map(|place| {
            let sum = |duration: fn(&Symbol) -> u16| -> u32 {
                members
                    .iter()
                    .map(|member| u32::from(duration(&member.symbols[place])))
                    .sum()
            };

            Symbol::clamped(
                sum(|symbol| symbol.first_us) / count,
                sum(|symbol| symbol.second_us) / count,
            )
        })
        .collect();

    // The last space was cut off by the end of the frame anyway.
    if let Some(last) = mean.last_mut() {
        last.second_us = 0;
    }

    mean
}

/// Durations that belong together.
struct Group {
    /// The shortest.
    min: u32,
    /// The longest.
    max: u32,
    /// Their sum.
    sum: u32,
    /// Their number.
    members: u32,
}

/// Sets every duration to the mean of the durations like it, so that the small errors
/// of the capture do not go into the replay.
fn snap(symbols: &mut [Symbol]) {
    let mut values: Vec<u32> = symbols
        .iter()
        .flat_map(|symbol| [symbol.first_us, symbol.second_us])
        .filter(|&duration| duration > 0)
        .map(u32::from)
        .collect();
    let mut groups: Vec<Group> = Vec::new();

    values.sort_unstable();

    for value in values {
        match groups.last_mut() {
            Some(group)
                if value
                    <= group.sum / group.members
                        + group.sum / group.members * SNAP_PERCENT / 100 =>
            {
                group.max = value;
                group.sum += value;
                group.members += 1;
            }
            _ => groups.push(Group {
                min: value,
                max: value,
                sum: value,
                members: 1,
            }),
        }
    }

    let snapped = |duration: u16| -> u16 {
        let value = u32::from(duration);
        let group = groups
            .iter()
            .find(|group| value != 0 && (group.min..=group.max).contains(&value));

        group.map_or(duration, |group| {
            let mean = (group.sum / group.members).clamp(MIN_DURATION_US, Symbol::MAX_US);

            u16::try_from(mean).unwrap_or(duration)
        })
    };

    for symbol in symbols {
        symbol.first_us = snapped(symbol.first_us);
        symbol.second_us = snapped(symbol.second_us);
    }
}

/// The time from one frame to the next, in microseconds: the median over neighbours in
/// the capture. 0 if there is none or it is no plausible repeat.
fn period_us(frames: &[Envelope]) -> u32 {
    let mut deltas: Vec<i64> = frames
        .windows(2)
        // A step over a dropped frame would measure a multiple of the period.
        .filter(|pair| pair[1].raw_index == pair[0].raw_index + 1)
        .map(|pair| pair[1].started_at_us() - pair[0].started_at_us())
        .collect();

    deltas.sort_unstable();

    let Some(&median) = deltas.get(deltas.len().saturating_sub(1) / 2) else {
        return 0;
    };

    if (MIN_PERIOD_US..=MAX_PERIOD_US).contains(&median) {
        u32::try_from(median).unwrap_or(0)
    } else {
        0
    }
}

/// Turns a captured burst into a signal that can be replayed. `None` if the capture
/// looks like noise or like a protocol that is not supported.
#[must_use]
pub fn process(capture: &[RawFrame]) -> Option<Signal> {
    let mut carrier = Carrier::default();
    let mut frames = Vec::new();

    // The carrier is measured on the frames that survive, so that noise does not skew it.
    for (raw_index, raw) in capture.iter().enumerate() {
        let Some((symbols, cycles)) = demodulate(&raw.symbols) else {
            continue;
        };

        if symbols.iter().any(|symbol| symbol.first_us < MIN_MARK_US) {
            continue;
        }

        carrier.add(cycles);
        frames.push(Envelope {
            symbols,
            done_at_us: raw.done_at_us,
            raw_index,
        });
    }

    let (cluster_of, first_of) = cluster(&frames);
    let size = |cluster: usize| cluster_of.iter().filter(|&&of| of == cluster).count();

    // The command is the earliest group that can be one. Not the largest: where only the
    // first frame has a header, the repeats without it outnumber the command.
    let main = (0..first_of.len()).find(|&cluster| {
        let symbols = frames[first_of[cluster]].symbols.len();

        symbols >= PLAUSIBLE_MIN_SYMBOLS || (size(cluster) >= 2 && symbols > STUB_MAX_SYMBOLS)
    })?;
    let mut frame = average(&frames, &cluster_of, main);

    snap(&mut frame);

    // The repeat is the group with the most frames after the first frame of the command.
    // Only a short one counts as a repeat of its own kind.
    let after_main = &cluster_of[first_of[main] + 1..];
    let size_after = |cluster: usize| after_main.iter().filter(|&&of| of == cluster).count();
    let repeat = (0..first_of.len())
        .rev()
        .max_by_key(|&cluster| size_after(cluster))
        .filter(|&cluster| size_after(cluster) > 0)
        .unwrap_or(main);
    let distinct_repeat =
        repeat != main && frames[first_of[repeat]].symbols.len() <= MAX_DISTINCT_REPEAT_SYMBOLS;
    let (carrier_hz, carrier_duty_percent) = carrier.measured();

    Some(Signal {
        frame,
        // One frame is a press where the repeat differs or there is none; a remote that
        // repeats the same frame wants a burst.
        send_count: if distinct_repeat || frames.len() == 1 {
            1
        } else {
            IDENTICAL_REPEAT_SENDS
        },
        period_us: period_us(&frames),
        carrier_hz,
        carrier_duty_percent,
    })
    .filter(|signal| !signal.frame.is_empty())
}
