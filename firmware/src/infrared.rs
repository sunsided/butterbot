//! The infrared module at work: capturing the burst of a remote control and sending a
//! learned signal, both with the RMT peripheral of the chip, after `RM_IRModule` of the
//! C++ firmware.
//!
//! The channels exist only for one capture or one send, so the two pins stay free for
//! the other modules in between.

use butterbot_behaviour::infrared::{MAX_FRAMES, RAW_MAX_SYMBOLS, RawFrame, Signal, Symbol};
use esp_idf_svc::sys::{self, EspError, esp};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// GPIO of the receiver (`CTRL_1`). The LED and the alarm module use the same pin.
const RECEIVER_PIN: i32 = 39;

/// GPIO of the transmitter (`CTRL_2`). The alarm module uses the same pin.
const TRANSMITTER_PIN: i32 = 38;

/// The clock of the RMT peripheral: one tick is a microsecond.
const RESOLUTION_HZ: u32 = 1_000_000;

/// Memory of the receiving channel, in symbols.
const RECEIVE_BLOCK_SYMBOLS: usize = 128;

/// Memory of the sending channel, in symbols.
const SEND_BLOCK_SYMBOLS: usize = 64;

/// Pulses shorter than this, in nanoseconds, are glitches.
const GLITCH_NS: u32 = 2_500;

/// A gap this long, in nanoseconds, ends a frame.
const FRAME_END_NS: u32 = 10_000_000;

/// After the last frame, the burst counts as over when no frame follows this soon.
const NEXT_FRAME_WITHIN: Duration = Duration::from_millis(300);

/// The carrier, in Hz, for a signal whose carrier is not known.
const DEFAULT_CARRIER_HZ: u32 = 38_000;

/// The on part of the carrier for a signal whose duty is not known.
const DEFAULT_DUTY: f32 = 0.33;

/// The time from frame to frame, in microseconds, for a signal whose period is not known.
const DEFAULT_PERIOD_US: u32 = 45_000;

/// The shortest pause between two frames.
const MIN_GAP: Duration = Duration::from_millis(10);

/// How long one frame may take to send, in milliseconds.
const SEND_TIMEOUT_MS: i32 = 500;

/// The size of the buffer of one frame, in bytes.
const FRAME_BYTES: usize = RAW_MAX_SYMBOLS * size_of::<sys::rmt_symbol_word_t>();

/// How long the frames of one press are collected after the first one.
const BURST: Duration = Duration::from_secs(2);

/// What the interrupt of a capture works with.
struct Burst {
    /// Where the frames go: [`MAX_FRAMES`] buffers of [`RAW_MAX_SYMBOLS`] symbols, one
    /// after the other.
    buffers: *mut sys::rmt_symbol_word_t,
    /// How many symbols each finished frame has.
    counts: [usize; MAX_FRAMES],
    /// When each finished frame was complete, in microseconds since the start.
    done_at_us: [i64; MAX_FRAMES],
    /// How many frames are finished. Written last, so that what it covers is complete.
    done: AtomicUsize,
    /// How the peripheral tells frames apart.
    config: sys::rmt_receive_config_t,
}

/// Notes a finished frame and starts receiving the next one.
///
/// # Safety
///
/// Called by the RMT driver from its interrupt, with the [`Burst`] that
/// [`capture`] registered and keeps alive until the channel is gone.
unsafe extern "C" fn frame_done(
    channel: sys::rmt_channel_handle_t,
    event: *const sys::rmt_rx_done_event_data_t,
    context: *mut core::ffi::c_void,
) -> bool {
    // SAFETY: see the function. Only the interrupt writes the burst while the channel is
    // enabled; the thread reads what `done` already covers.
    let burst = unsafe { &mut *context.cast::<Burst>() };
    let index = burst.done.load(Ordering::Relaxed);

    if index >= MAX_FRAMES {
        return false;
    }

    // SAFETY: the driver hands a valid event; the timer may be read in an interrupt.
    burst.counts[index] = unsafe { (*event).num_symbols };
    burst.done_at_us[index] = unsafe { sys::esp_timer_get_time() };
    burst.done.store(index + 1, Ordering::Release);

    if index + 1 < MAX_FRAMES {
        // SAFETY: the next buffer is inside the allocation and nothing else uses it.
        unsafe {
            sys::rmt_receive(
                channel,
                burst.buffers.add((index + 1) * RAW_MAX_SYMBOLS).cast(),
                FRAME_BYTES,
                &raw const burst.config,
            );
        }
    }

    false
}

/// Captures the burst of a remote control whose button is held: waits up to
/// `first_within` for the first frame, then collects frames for up to [`BURST`].
///
/// Returns the frames as raw carrier cycles; none if nothing came.
///
/// # Errors
///
/// Fails if the RMT peripheral cannot be set up.
pub fn capture(first_within: Duration) -> Result<Vec<RawFrame>, EspError> {
    // 49 KB on the heap, which puts a block of this size in external RAM. One flat
    // block: an array of arrays would pass over the stack of the caller on its way.
    let mut buffers = vec![sys::rmt_symbol_word_t { val: 0 }; MAX_FRAMES * RAW_MAX_SYMBOLS];
    let mut burst = Box::new(Burst {
        buffers: buffers.as_mut_ptr(),
        counts: [0; MAX_FRAMES],
        done_at_us: [0; MAX_FRAMES],
        done: AtomicUsize::new(0),
        config: sys::rmt_receive_config_t {
            signal_range_min_ns: GLITCH_NS,
            signal_range_max_ns: FRAME_END_NS,
            ..Default::default()
        },
    });
    let config = sys::rmt_rx_channel_config_t {
        gpio_num: RECEIVER_PIN,
        clk_src: sys::soc_periph_rmt_clk_src_t_RMT_CLK_SRC_DEFAULT,
        resolution_hz: RESOLUTION_HZ,
        mem_block_symbols: RECEIVE_BLOCK_SYMBOLS,
        ..Default::default()
    };
    let callbacks = sys::rmt_rx_event_callbacks_t {
        on_recv_done: Some(frame_done),
    };
    let mut channel: sys::rmt_channel_handle_t = core::ptr::null_mut();

    // SAFETY: plain driver calls with valid arguments. The burst and its buffers outlive
    // the channel, which is deleted before this function returns.
    let started = unsafe {
        sys::gpio_reset_pin(RECEIVER_PIN);

        if let Err(error) = esp!(sys::rmt_new_rx_channel(&raw const config, &raw mut channel)) {
            sys::gpio_set_direction(RECEIVER_PIN, sys::gpio_mode_t_GPIO_MODE_INPUT);
            return Err(error);
        }

        esp!(sys::rmt_rx_register_event_callbacks(
            channel,
            &raw const callbacks,
            (&raw mut *burst).cast(),
        ))
        .and_then(|()| esp!(sys::rmt_enable(channel)))
        .and_then(|()| {
            esp!(sys::rmt_receive(
                channel,
                burst.buffers.cast(),
                FRAME_BYTES,
                &raw const burst.config,
            ))
        })
    };

    if started.is_ok() {
        wait_for_burst(&burst.done, first_within);
    }

    // SAFETY: the channel is valid; after this the interrupt no longer runs, so the
    // burst can be read and dropped. The pin goes back to a plain input.
    unsafe {
        sys::rmt_disable(channel);
        sys::rmt_del_channel(channel);
        sys::gpio_reset_pin(RECEIVER_PIN);
        sys::gpio_set_direction(RECEIVER_PIN, sys::gpio_mode_t_GPIO_MODE_INPUT);
    }

    started?;

    let done = burst.done.load(Ordering::Acquire).min(MAX_FRAMES);

    Ok((0..done)
        .map(|index| RawFrame {
            symbols: buffers[index * RAW_MAX_SYMBOLS..][..burst.counts[index].min(RAW_MAX_SYMBOLS)]
                .iter()
                // SAFETY: every bit pattern is a valid value of the union.
                .map(|word| Symbol::from_word(unsafe { word.val }))
                .collect(),
            done_at_us: burst.done_at_us[index],
        })
        .collect())
}

/// Waits for the frames of a burst: up to `first_within` for the first one, then until
/// the capture is full, [`BURST`] is over, or no frame follows the last one soon.
fn wait_for_burst(done: &AtomicUsize, first_within: Duration) {
    let started = Instant::now();
    let frames = || done.load(Ordering::Acquire);

    while frames() == 0 {
        if started.elapsed() >= first_within {
            return;
        }

        thread::sleep(Duration::from_millis(1));
    }

    let first = Instant::now();
    let mut seen = frames();
    let mut last = first;

    while seen < MAX_FRAMES && first.elapsed() < BURST && last.elapsed() < NEXT_FRAME_WITHIN {
        thread::sleep(Duration::from_millis(1));

        if frames() > seen {
            seen = frames();
            last = Instant::now();
        }
    }
}

/// Sends a learned signal.
///
/// # Errors
///
/// Fails if the RMT peripheral cannot be set up or does not send.
pub fn send(signal: &Signal) -> Result<(), EspError> {
    let words: Vec<sys::rmt_symbol_word_t> = signal
        .frame
        .iter()
        .map(|symbol| sys::rmt_symbol_word_t {
            val: symbol.to_word(),
        })
        .collect();
    let frame_us: u32 = signal
        .frame
        .iter()
        .map(|symbol| u32::from(symbol.first_us) + u32::from(symbol.second_us))
        .sum();
    let period_us = match signal.period_us {
        0 => DEFAULT_PERIOD_US,
        period => period,
    };
    let gap = Duration::from_micros(period_us.saturating_sub(frame_us).into()).max(MIN_GAP);
    let config = sys::rmt_tx_channel_config_t {
        gpio_num: TRANSMITTER_PIN,
        clk_src: sys::soc_periph_rmt_clk_src_t_RMT_CLK_SRC_DEFAULT,
        resolution_hz: RESOLUTION_HZ,
        mem_block_symbols: SEND_BLOCK_SYMBOLS,
        trans_queue_depth: 4,
        ..Default::default()
    };
    let carrier = sys::rmt_carrier_config_t {
        frequency_hz: match signal.carrier_hz {
            hz @ 30_000..=60_000 => hz,
            _ => DEFAULT_CARRIER_HZ,
        },
        duty_cycle: match signal.carrier_duty_percent {
            percent @ 20..=50 => f32::from(percent) / 100.0,
            _ => DEFAULT_DUTY,
        },
        ..Default::default()
    };
    let mut channel: sys::rmt_channel_handle_t = core::ptr::null_mut();
    let mut encoder: sys::rmt_encoder_handle_t = core::ptr::null_mut();

    // SAFETY: plain driver calls with valid arguments; `words` outlives the sending,
    // which is waited for. Channel and encoder are deleted before the function returns.
    let sent = unsafe {
        esp!(sys::rmt_new_tx_channel(&raw const config, &raw mut channel))?;

        esp!(sys::rmt_apply_carrier(channel, &raw const carrier))
            .and_then(|()| {
                esp!(sys::rmt_new_copy_encoder(
                    &sys::rmt_copy_encoder_config_t::default(),
                    &raw mut encoder,
                ))
            })
            .and_then(|()| esp!(sys::rmt_enable(channel)))
            .and_then(|()| {
                (0..signal.send_count.max(1)).try_for_each(|number| {
                    if number > 0 {
                        thread::sleep(gap);
                    }

                    esp!(sys::rmt_transmit(
                        channel,
                        encoder,
                        words.as_ptr().cast(),
                        size_of_val(words.as_slice()),
                        &sys::rmt_transmit_config_t::default(),
                    ))?;
                    esp!(sys::rmt_tx_wait_all_done(channel, SEND_TIMEOUT_MS))
                })
            })
    };

    // SAFETY: the handles are valid or null, which the calls refuse without harm. The
    // pin goes back to a low output, which keeps the transmitter dark.
    unsafe {
        sys::rmt_disable(channel);

        if !encoder.is_null() {
            sys::rmt_del_encoder(encoder);
        }

        sys::rmt_del_channel(channel);
    }

    connect(true);

    sent
}

/// Sets the transmitter pin up for the module, dark, or lets go of it when the module is
/// taken off.
pub fn connect(plugged: bool) {
    let direction = if plugged {
        sys::gpio_mode_t_GPIO_MODE_OUTPUT
    } else {
        sys::gpio_mode_t_GPIO_MODE_INPUT
    };

    // SAFETY: plain GPIO calls on a pin that only the plugged module's code drives.
    // Level before direction, so the transmitter starts dark.
    unsafe {
        sys::gpio_reset_pin(TRANSMITTER_PIN);
        sys::gpio_set_level(TRANSMITTER_PIN, 0);
        sys::gpio_set_direction(TRANSMITTER_PIN, direction);
    }
}
