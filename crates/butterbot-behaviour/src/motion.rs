//! What happens to the robot while it is off the ground: picked up, shaken, fallen over,
//! turned upside down. Worked out from batches of accelerometer samples, after
//! `MotionService` of the C++ firmware.
//!
//! A [`Lifted`] covers one time off the ground: it starts when the sensor under the robot
//! no longer sees the ground, and ends when the robot stands still and upright again.

use butterbot_phrases::Phrase;

/// An acceleration in g, as x, y and z of the accelerometer. Upright, x is 1.
pub type Sample = [f32; 3];

/// Something that happened to the robot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// It lies on a side.
    Fall,
    /// It is upside down.
    UpsideDown,
    /// It was picked up.
    Pickup,
    /// It was shaken.
    Shake,
}

impl Motion {
    /// What the robot says about it.
    #[must_use]
    pub fn phrase(self) -> Phrase {
        match self {
            Self::Fall => Phrase::Fall,
            Self::UpsideDown => Phrase::UpsideDown,
            Self::Pickup => Phrase::PickedUp,
            Self::Shake => Phrase::Shake,
        }
    }
}

/// How the robot is oriented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pose {
    /// Upright.
    Straight,
    /// On its left side.
    Left,
    /// On its right side.
    Right,
    /// On its front.
    Forward,
    /// On its back.
    Backward,
    /// Upside down.
    UpsideDown,
    /// No clear orientation: it moves, or it is tilted between two orientations.
    Moving,
}

impl Pose {
    /// The orientation a sample shows. The acceleration must be about 1 g in total, and
    /// more than 0.65 g of it along the strongest axis.
    #[must_use]
    pub fn of(sample: Sample) -> Self {
        let [x, y, z] = sample;
        let strength = x * x + y * y + z * z;

        if !(0.7 * 0.7..=1.3 * 1.3).contains(&strength) {
            return Self::Moving;
        }

        let (value, positive, negative) = if x.abs() > y.abs() && x.abs() > z.abs() {
            (x, Self::Straight, Self::UpsideDown)
        } else if y.abs() > x.abs() && y.abs() > z.abs() {
            (y, Self::Left, Self::Right)
        } else if z.abs() > x.abs() && z.abs() > y.abs() {
            (z, Self::Backward, Self::Forward)
        } else {
            return Self::Moving;
        };

        if value > AXIS_LIMIT {
            positive
        } else if value < -AXIS_LIMIT {
            negative
        } else {
            Self::Moving
        }
    }
}

/// How much of 1 g the strongest axis must show for a clear orientation.
const AXIS_LIMIT: f32 = 0.65;

/// How long the robot must stay in an orientation before it counts, in milliseconds.
const HOLD_MS: u64 = 2_000;

/// From which spread of an axis within one batch the robot counts as moved, in g.
const MOTION_RANGE: f32 = 0.3;

/// How far the mean of a batch may be from a reference and still count as the same
/// position, in g.
const MEAN_TOLERANCE: f32 = 0.02;

/// After how many still, upright batches in a row the robot counts as put down.
const STILL_BATCHES: u8 = 6;

/// The variance of an axis from which the robot counts as shaken, in g².
const SHAKE_VARIANCE: f32 = 0.4;

/// Over how many samples the variance is taken.
const SHAKE_WINDOW: usize = 64;

/// Finds shaking: the variance of an axis over the last samples is high.
#[derive(Debug, Clone)]
struct Shake {
    /// The last samples; a ring.
    window: [Sample; SHAKE_WINDOW],
    /// Where the next sample goes.
    next: usize,
    /// How many samples the window holds.
    count: usize,
    /// The sum of the samples in the window, per axis.
    sum: Sample,
    /// The sum of the squares of the samples in the window, per axis.
    sum_of_squares: Sample,
    /// Whether the robot is being shaken; one shaking is reported once.
    shaking: bool,
}

impl Shake {
    /// A detector without samples.
    fn new() -> Self {
        Self {
            window: [[0.0; 3]; SHAKE_WINDOW],
            next: 0,
            count: 0,
            sum: [0.0; 3],
            sum_of_squares: [0.0; 3],
            shaking: false,
        }
    }

    /// Takes a sample into the window, in place of the oldest one when it is full.
    fn add(&mut self, sample: Sample) {
        if self.count == SHAKE_WINDOW {
            let oldest = self.window[self.next];

            for axis in 0..3 {
                self.sum[axis] -= oldest[axis];
                self.sum_of_squares[axis] -= oldest[axis] * oldest[axis];
            }
        } else {
            self.count += 1;
        }

        self.window[self.next] = sample;
        self.next = (self.next + 1) % SHAKE_WINDOW;

        for axis in 0..3 {
            self.sum[axis] += sample[axis];
            self.sum_of_squares[axis] += sample[axis] * sample[axis];
        }
    }

    /// Whether a shaking just began.
    fn began(&mut self) -> bool {
        if self.count == 0 {
            return false;
        }

        #[expect(clippy::cast_precision_loss, reason = "at most 64")]
        let count = self.count as f32;
        let high = (0..3).any(|axis| {
            let mean = self.sum[axis] / count;

            self.sum_of_squares[axis] / count - mean * mean > SHAKE_VARIANCE
        });
        let began = high && !self.shaking;

        self.shaking = high;

        began
    }
}

/// What a batch of samples showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The robot was shaken; comes before [`Self::motion`].
    pub shaken: bool,
    /// Something else happened to the robot.
    pub motion: Option<Motion>,
    /// The robot stands still and upright: it was put down, and this time off the ground
    /// is over.
    pub put_down: bool,
}

/// One time off the ground.
#[derive(Debug, Clone)]
pub struct Lifted {
    /// Whether the sensor under the robot is trusted fully. If not, standing still and
    /// upright ends the time off the ground, and a pick-up needs movement.
    bottom_sensor_trusted: bool,
    /// Finds shaking.
    shake: Shake,
    /// The orientation the candidate started with.
    last_pose: Pose,
    /// What was reported last.
    last_reported: Option<Motion>,
    /// What the robot seems to undergo; reported when it holds for [`HOLD_MS`].
    candidate: Motion,
    /// When the candidate started, in milliseconds.
    candidate_since_ms: u64,
    /// Whether a pick-up was reported already; a fall allows the next one.
    picked_up: bool,
    /// How many still, upright batches came in a row.
    still_batches: u8,
    /// Whether the robot moved at all.
    moved: bool,
    /// The mean of the first batch.
    first_mean: Option<Sample>,
    /// The mean of the first batch of the still streak.
    streak_mean: Sample,
}

impl Lifted {
    /// The robot left the ground at `now_ms`.
    #[must_use]
    pub fn new(now_ms: u64, bottom_sensor_trusted: bool) -> Self {
        Self {
            bottom_sensor_trusted,
            shake: Shake::new(),
            last_pose: Pose::Moving,
            last_reported: None,
            candidate: Motion::Shake,
            candidate_since_ms: now_ms,
            picked_up: false,
            still_batches: 0,
            moved: false,
            first_mean: None,
            streak_mean: [0.0; 3],
        }
    }

    /// Takes the samples of about a third of a second, read at `now_ms`.
    pub fn batch(&mut self, samples: &[Sample], now_ms: u64) -> Outcome {
        let Some(&first) = samples.first() else {
            return Outcome::default();
        };

        let pose = Pose::of(first);
        let mut outcome = Outcome::default();

        for &sample in samples {
            self.shake.add(sample);
        }

        if self.shake.began() {
            self.last_pose = Pose::Moving;
            self.candidate = Motion::Shake;
            self.last_reported = Some(Motion::Shake);
            self.candidate_since_ms = now_ms;
            outcome.shaken = true;
        }

        if !self.bottom_sensor_trusted && self.stands_still(samples, pose) {
            outcome.put_down = true;
            return outcome;
        }

        outcome.motion = self.held(pose, now_ms);

        outcome
    }

    /// Whether the robot has been standing still and upright for long enough. Also notes
    /// whether it moved at all.
    fn stands_still(&mut self, samples: &[Sample], pose: Pose) -> bool {
        let range = range(samples);
        let mean = mean(samples);
        let first_mean = *self.first_mean.get_or_insert(mean);

        if range >= MOTION_RANGE || distance(mean, first_mean) >= MEAN_TOLERANCE {
            self.moved = true;
        }

        let drift = if self.still_batches == 0 {
            0.0
        } else {
            distance(mean, self.streak_mean)
        };

        if pose == Pose::Straight && range < MOTION_RANGE && drift <= MEAN_TOLERANCE {
            if self.still_batches == 0 {
                self.streak_mean = mean;
            }

            self.still_batches += 1;
        } else {
            self.still_batches = 0;
        }

        self.still_batches >= STILL_BATCHES
    }

    /// What has held long enough to be reported, given the orientation of this batch.
    fn held(&mut self, pose: Pose, now_ms: u64) -> Option<Motion> {
        let current = match pose {
            Pose::Moving | Pose::Straight => Motion::Pickup,
            Pose::UpsideDown => Motion::UpsideDown,
            Pose::Left | Pose::Right | Pose::Forward | Pose::Backward => Motion::Fall,
        };
        let other_side = current == Motion::Fall && self.last_pose != pose;

        if current != self.candidate || other_side {
            self.candidate_since_ms = now_ms;
            self.last_pose = pose;
            self.candidate = current;
            return None;
        }

        let pickup = current == Motion::Pickup;
        let skip = now_ms - self.candidate_since_ms < HOLD_MS
            || self.last_reported == Some(current)
            || (pickup && !self.bottom_sensor_trusted && !self.moved)
            || (pickup && self.picked_up);

        if skip {
            return None;
        }

        self.picked_up = pickup;
        self.last_reported = Some(current);

        Some(current)
    }
}

/// The largest spread of one axis over the samples.
fn range(samples: &[Sample]) -> f32 {
    (0..3)
        .map(|axis| {
            let values = samples.iter().map(|sample| sample[axis]);
            let (low, high) = values.fold((f32::MAX, f32::MIN), |(low, high), value| {
                (low.min(value), high.max(value))
            });

            high - low
        })
        .fold(0.0, f32::max)
}

/// The mean of the samples, per axis. `samples` is not empty.
fn mean(samples: &[Sample]) -> Sample {
    #[expect(clippy::cast_precision_loss, reason = "a batch has at most 64 samples")]
    let count = samples.len() as f32;

    core::array::from_fn(|axis| samples.iter().map(|sample| sample[axis]).sum::<f32>() / count)
}

/// The largest difference of one axis between two samples.
fn distance(a: Sample, b: Sample) -> f32 {
    (0..3)
        .map(|axis| (a[axis] - b[axis]).abs())
        .fold(0.0, f32::max)
}
