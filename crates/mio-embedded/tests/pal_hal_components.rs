use core::convert::Infallible;

use mio_embedded::{
    AgentContext, AgentState, ButtonVariant, Canvas, Clock, Color, DamageList, EmbeddedPal,
    FixedText, GestureDirection, GestureKind, IRect, InputSource, InputTracker, MergedInput,
    MonoPageSink, Pal, PalError, PalEvent, Rgb565, StripBuffer, Style, Theme, Tone, Ui,
    VoiceIntent, render_mono_pages,
};

struct VecEvents {
    queue: Vec<PalEvent>,
}

impl InputSource for VecEvents {
    type Error = Infallible;

    fn poll_event(&mut self) -> Result<Option<PalEvent>, Self::Error> {
        if self.queue.is_empty() {
            Ok(None)
        } else {
            Ok(Some(self.queue.remove(0)))
        }
    }
}

struct DummyClock(u32);
impl Clock for DummyClock {
    fn now_ms(&self) -> u32 {
        self.0
    }
}

struct VecMonoSink {
    w: usize,
    pages: Vec<u8>,
}

impl VecMonoSink {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            pages: vec![0; (h / 8) * w],
        }
    }
}

impl MonoPageSink for VecMonoSink {
    type Error = Infallible;

    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
        assert!(x0 >= 0, "PageIter must clamp negative x0 to >= 0");
        let base = (page as usize) * self.w + (x0 as usize);
        self.pages[base..base + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

#[test]
fn fixed_text_formats_without_core_fmt_and_respects_utf8_boundaries() {
    let mut txt = FixedText::<24>::new();
    txt.push_str("T=")
        .push_fixed_1dp(-425)
        .push_str("C ")
        .push_u32_padded(7, 3, b'0')
        .push_str(" 0x")
        .push_hex_u32(0x044F, 4);
    assert_eq!(txt.as_str(), "T=-42.5C 007 0x044F");

    let mut tiny = FixedText::<5>::new();
    tiny.push_str("你好!"); // '你' = 3 bytes, '好' = 3 bytes -> truncates cleanly at 3 bytes
    assert_eq!(tiny.as_str(), "你");
    assert_eq!(tiny.len(), 3);

    let mut min_i32 = FixedText::<16>::new();
    min_i32.push_i32(i32::MIN);
    assert_eq!(min_i32.as_str(), "-2147483648");
}

#[test]
fn negative_x_damage_clamps_safely_in_page_iter() {
    let mut sink = VecMonoSink::new(128, 64);
    let mut page_buf = [0u8; 128];
    let mut dmg = DamageList::<4>::new(); // unclipped DamageList
    dmg.push(IRect::new(-12, -5, 32, 16));
    let stats = render_mono_pages(&dmg, 64, Color::BLACK, &mut page_buf, &mut sink, |c| {
        c.fill_rect(IRect::new(0, 0, 20, 11), Color::WHITE);
    })
    .unwrap();
    // Clamped to x: 0..20 (20 cols) across pages 0 and 1 (2 pages) = 40 bytes
    assert_eq!(stats.flushes, 2);
    assert_eq!(stats.bytes, 40);
}

#[test]
fn pal_input_tracker_and_cpui_components_interact_cleanly() {
    let screen = IRect::new(0, 0, 280, 220);
    let events = VecEvents {
        queue: vec![
            PalEvent::FocusNext,
            PalEvent::FocusNext,
            PalEvent::FocusNext, // focus -> switch (tabs has 2 items: 0, 1; button: 2; switch: 3)
            PalEvent::Confirm,
            PalEvent::Adjust(5),
        ],
    };
    let mut pal = EmbeddedPal::new(screen, VecMonoSink::new(280, 224), events, DummyClock(1_234));
    assert_eq!(pal.now_ms(), 1_234);

    let mut tracker = InputTracker::new();
    tracker.sync_focusable_count(8);
    let frame = tracker.poll_frame(&mut pal).unwrap();
    assert_eq!(frame.focus_index, 3);
    assert!(frame.ui.confirm);
    assert_eq!(frame.adjust_delta, 5);

    let mut buf = [Rgb565::BLACK; 280 * 220];
    let mut canvas = StripBuffer::new(screen, &mut buf).unwrap();

    let mut tab = 0usize;
    let mut sw_on = false;
    let mut chk_on = true;
    let mut radio_val = 0u8;
    let mut seg = 0usize;
    let mut slider_val = 50i32;
    let mut num_val = 10i32;
    let mut tog_on = false;

    {
        let mut ui = Ui::new(&mut canvas, screen, Theme::DARK, frame.ui)
            .with_focus(frame.focus_index)
            .with_adjust(frame.adjust_delta);
        ui.container(Style::column().p(6).gap(4), |ui| {
            ui.tabs(&["MAIN", "CFG"], &mut tab, 260, 16); // focus 0, 1
            ui.heading("CPUI Components");
            ui.badge("READY", Tone::Success);
            ui.kbd("OK");
            ui.button_variant("SAVE", ButtonVariant::Primary, Style::new().w(50).h(14)); // focus 2
            let sw_resp = ui.switch("Enable", &mut sw_on); // focus 3 -> focused & confirmed!
            assert!(sw_resp.clicked());
            assert!(sw_resp.changed());
            ui.checkbox("Verify", &mut chk_on); // focus 4
            ui.radio("A", &mut radio_val, 0); // focus 5
            ui.radio("B", &mut radio_val, 1); // focus 6
            ui.segmented(&["LO", "HI"], &mut seg, 120, 14); // focus 7, 8
            ui.slider(120, &mut slider_val, 0..=100);
            ui.number_input(&mut num_val, 0..=100, 5);
            ui.toggle("ARM", &mut tog_on, Style::new().w(44).h(14));
            ui.progress(120, 8, 75);
            ui.spinner(3);
            ui.steps(&["S1", "S2"], 1, 120);
            ui.alert(Tone::Info, "Status", "All Nominal");
            ui.table(&["K", "V"], &[["RAM", "0"]], 120, 10);
            ui.canvas_area(40, 10, |c, r, th| c.fill_rect(r, th.accent));
        });
    }
    assert!(sw_on, "focused switch must toggle on PalEvent::Confirm");

    // Verify PalError formatting
    let err: PalError<&str, &str> = PalError::Display("spi timeout");
    assert_eq!(format!("{err}"), "display error: spi timeout");
}

#[cfg(feature = "embedded")]
mod embedded_hal_tests {
    use super::*;
    use mio_embedded::hal::{
        BitBangI2c, BitBangI2cError, GpioKeypad, NoPin, OledConfig, Ssd1306I2c, Ssd1306Spi,
        St7789, St7789Config,
    };
    use mio_embedded::render_strips;
    use embedded_hal::delay::DelayNs;
    use embedded_hal::digital::{ErrorType as PinErr, InputPin, OutputPin};
    use embedded_hal::i2c::{ErrorType as I2cErr, I2c, Operation as I2cOp};
    use embedded_hal::spi::{ErrorType as SpiErr, Operation as SpiOp, SpiDevice};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct NoopDelay;
    impl DelayNs for NoopDelay {
        fn delay_ns(&mut self, _: u32) {}
    }

    #[derive(Clone, Default)]
    struct SharedPinState {
        dc_high: Rc<RefCell<bool>>,
    }

    struct MockDcPin(SharedPinState);
    impl PinErr for MockDcPin {
        type Error = Infallible;
    }
    impl OutputPin for MockDcPin {
        fn set_low(&mut self) -> Result<(), Self::Error> {
            *self.0.dc_high.borrow_mut() = false;
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Self::Error> {
            *self.0.dc_high.borrow_mut() = true;
            Ok(())
        }
    }

    struct RecordingSpi {
        pin: SharedPinState,
        cmds: Vec<u8>,
        data_bytes: Vec<u8>,
    }

    impl SpiErr for RecordingSpi {
        type Error = Infallible;
    }

    impl SpiDevice<u8> for RecordingSpi {
        fn transaction(&mut self, ops: &mut [SpiOp<'_, u8>]) -> Result<(), Self::Error> {
            let is_data = *self.pin.dc_high.borrow();
            for op in ops {
                if let SpiOp::Write(buf) = op {
                    if is_data {
                        self.data_bytes.extend_from_slice(buf);
                    } else {
                        self.cmds.extend_from_slice(buf);
                    }
                }
            }
            Ok(())
        }
    }

    #[test]
    fn st7789_spi_driver_sets_caset_raset_with_offset_and_streams_be_rgb565() {
        let state = SharedPinState::default();
        let spi = RecordingSpi {
            pin: state.clone(),
            cmds: Vec::new(),
            data_bytes: Vec::new(),
        };
        let mut st = St7789::without_rst(spi, MockDcPin(state), St7789Config::catcat_284x240());
        st.init(&mut NoopDelay).unwrap();

        let (mut spi, dc, _) = st.into_parts();
        assert!(spi.cmds.contains(&0x11)); // SLPOUT
        assert!(spi.cmds.contains(&0x29)); // DISPON
        spi.cmds.clear();
        spi.data_bytes.clear();

        let mut st = St7789::without_rst(spi, dc, St7789Config::catcat_284x240());
        let mut strip = [Rgb565::BLACK; 64];
        let mut dmg = DamageList::<2>::new();
        // 1px * 4h dirty strip at x=10, y=20 (with x_offset=18 -> XS=28, XE=28, YS=20, YE=23)
        let rect = IRect::new(10, 20, 1, 4);
        dmg.push(rect);
        let stats = render_strips(&dmg, Color::WHITE, &mut strip, &mut st, |_c| {}).unwrap();
        assert_eq!(stats.bytes, 8);

        let (spi, _, _) = st.into_parts();
        assert_eq!(spi.cmds, vec![0x2A, 0x2B, 0x2C]);
        // CASET (4B) + RASET (4B) + 4 white pixels (8B = 0xFF * 8)
        assert_eq!(
            spi.data_bytes,
            vec![
                0, 28, 0, 28, // CASET: XS=28, XE=28
                0, 20, 0, 23, // RASET: YS=20, YE=23
                0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
            ]
        );
    }

    struct RecordingI2c {
        packets: Vec<(u8, Vec<u8>)>,
    }

    impl I2cErr for RecordingI2c {
        type Error = Infallible;
    }

    impl I2c for RecordingI2c {
        fn transaction(&mut self, addr: u8, ops: &mut [I2cOp<'_>]) -> Result<(), Self::Error> {
            for op in ops {
                if let I2cOp::Write(b) = op {
                    self.packets.push((addr, b.to_vec()));
                }
            }
            Ok(())
        }
    }

    #[test]
    fn ssd1306_and_sh1106_i2c_spi_drivers_apply_charge_pump_and_column_offset() {
        let mut sh = Ssd1306I2c::new(
            RecordingI2c {
                packets: Vec::new(),
            },
            OledConfig::sh1106_128x64(),
        );
        sh.init().unwrap();
        sh.flush_page(3, 10, &[0xAA, 0x55]).unwrap();

        let bus = sh.into_inner();
        // Init packet must contain SH1106/CH1116 DC-DC pump command 0xAD, 0x8B
        assert!(bus.packets[0].1.windows(2).any(|w| w == [0xAD, 0x8B]));
        // Address packet for page 3, x0 = 10 + col_offset(2) = 12 (0x0C -> lo=0x0C, hi=0x10)
        assert_eq!(bus.packets[1], (0x3C, vec![0x00, 0xB3, 0x0C, 0x10]));
        assert_eq!(bus.packets[2], (0x3C, vec![0x40, 0xAA, 0x55]));

        // Also test 4-wire SPI SSD1306 variant (`0x8D, 0x14` charge pump, `col_offset = 0`)
        let pstate = SharedPinState::default();
        let mut spi_oled = Ssd1306Spi::without_rst(
            RecordingSpi {
                pin: pstate.clone(),
                cmds: Vec::new(),
                data_bytes: Vec::new(),
            },
            MockDcPin(pstate),
            OledConfig::ssd1306_128x64(),
        );
        spi_oled.init(&mut NoopDelay).unwrap();
        spi_oled.flush_page(1, 5, &[0xF0]).unwrap();
        let (spi_rec, _, _) = spi_oled.into_parts();
        assert!(spi_rec.cmds.windows(2).any(|w| w == [0x8D, 0x14]));
        assert_eq!(&spi_rec.cmds[spi_rec.cmds.len() - 3..], &[0xB1, 0x05, 0x10]);
        assert_eq!(spi_rec.data_bytes, vec![0xF0]);
    }

    struct ToggleInputPin(bool);
    impl PinErr for ToggleInputPin {
        type Error = Infallible;
    }
    impl InputPin for ToggleInputPin {
        fn is_high(&mut self) -> Result<bool, Self::Error> {
            Ok(self.0)
        }
        fn is_low(&mut self) -> Result<bool, Self::Error> {
            Ok(!self.0)
        }
    }

    #[test]
    fn gpio_keypad_emits_rising_edge_events_without_duplicate_holds() {
        let mut kp = GpioKeypad::new_active_low(
            ToggleInputPin(false), // NEXT pressed (active-low = false)
            NoPin,
            ToggleInputPin(false), // CONFIRM pressed simultaneously
        );
        assert_eq!(kp.poll_event().unwrap(), Some(PalEvent::FocusNext));
        assert_eq!(kp.poll_event().unwrap(), Some(PalEvent::Confirm));
        // Still held low on next poll -> no duplicate repeat!
        assert_eq!(kp.poll_event().unwrap(), None);
    }

    struct OpenDrainPin {
        drive_high: bool,
        force_low_on_ack: bool,
        clocks: Rc<RefCell<u32>>,
        is_scl: bool,
    }

    impl PinErr for OpenDrainPin {
        type Error = Infallible;
    }

    impl OutputPin for OpenDrainPin {
        fn set_low(&mut self) -> Result<(), Self::Error> {
            self.drive_high = false;
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Self::Error> {
            self.drive_high = true;
            if self.is_scl {
                *self.clocks.borrow_mut() += 1;
            }
            Ok(())
        }
    }

    impl InputPin for OpenDrainPin {
        fn is_high(&mut self) -> Result<bool, Self::Error> {
            if !self.is_scl && self.drive_high && self.force_low_on_ack {
                Ok(false) // Slave pulls SDA low (ACK)
            } else {
                Ok(self.drive_high)
            }
        }
        fn is_low(&mut self) -> Result<bool, Self::Error> {
            Ok(!self.is_high()?)
        }
    }

    #[test]
    fn bitbang_i2c_handles_ack_and_nack_correctly() {
        let clocks = Rc::new(RefCell::new(0));
        let scl = OpenDrainPin {
            drive_high: true,
            force_low_on_ack: false,
            clocks: clocks.clone(),
            is_scl: true,
        };
        let sda_ack = OpenDrainPin {
            drive_high: true,
            force_low_on_ack: true,
            clocks: clocks.clone(),
            is_scl: false,
        };
        let mut i2c_ok = BitBangI2c::fast_mode_400khz(scl, sda_ack, NoopDelay);
        assert_eq!(i2c_ok.write(0x3C, &[0x00, 0xAF]), Ok(()));

        // Now test NACK when no slave pulls SDA low
        let clocks2 = Rc::new(RefCell::new(0));
        let scl2 = OpenDrainPin {
            drive_high: true,
            force_low_on_ack: false,
            clocks: clocks2.clone(),
            is_scl: true,
        };
        let sda_nack = OpenDrainPin {
            drive_high: true,
            force_low_on_ack: false,
            clocks: clocks2,
            is_scl: false,
        };
        let mut i2c_nack = BitBangI2c::fast_mode_400khz(scl2, sda_nack, NoopDelay);
        assert_eq!(i2c_nack.write(0x3C, &[]), Err(BitBangI2cError::NackAddress));
    }
}

#[cfg(all(feature = "linux-fb", target_os = "linux"))]
#[test]
fn evdev_mapper_translates_touch_and_keys() {
    use mio_embedded::linux_fb::{EvdevMapper, RawInputEvent};
    let mut mapper = EvdevMapper::new();
    assert_eq!(
        mapper.map_event(RawInputEvent {
            event_type: EvdevMapper::EV_ABS,
            code: EvdevMapper::ABS_X,
            value: 120,
        }),
        None
    );
    assert_eq!(
        mapper.map_event(RawInputEvent {
            event_type: EvdevMapper::EV_ABS,
            code: EvdevMapper::ABS_Y,
            value: 45,
        }),
        None
    );
    assert_eq!(
        mapper.map_event(RawInputEvent {
            event_type: EvdevMapper::EV_SYN,
            code: 0,
            value: 0,
        }),
        Some(PalEvent::PointerMove { x: 120, y: 45 })
    );
    assert_eq!(
        mapper.map_event(RawInputEvent {
            event_type: EvdevMapper::EV_KEY,
            code: EvdevMapper::BTN_TOUCH,
            value: 1,
        }),
        Some(PalEvent::PointerDown { x: 120, y: 45 })
    );
    assert_eq!(
        mapper.map_event(RawInputEvent {
            event_type: EvdevMapper::EV_KEY,
            code: EvdevMapper::KEY_DOWN,
            value: 1,
        }),
        Some(PalEvent::FocusNext)
    );
}

#[test]
fn multimodal_voice_gesture_and_agent_context_dispatch() {
    let screen = IRect::new(0, 0, 128, 64);
    let mut tracker = InputTracker::new();
    tracker.sync_focusable_count(4);
    assert_eq!(tracker.agent_state(), AgentState::Idle);

    // Frame 1: voice wake + confidence clamping (>100 -> 100) + agent Listening + FocusTarget wrapping (7 % 4 == 3)
    let events_f1 = VecEvents {
        queue: vec![
            PalEvent::AgentContext(AgentContext::StateChanged(AgentState::Listening)),
            PalEvent::VoiceIntent {
                intent: VoiceIntent::Wake,
                confidence: 142,
            },
            PalEvent::AgentContext(AgentContext::FocusTarget(7)),
            PalEvent::Gesture(GestureKind::Swipe(GestureDirection::Left)),
        ],
    };
    let mut pal1 = EmbeddedPal::new(screen, VecMonoSink::new(128, 64), events_f1, DummyClock(10));
    let f1 = tracker.poll_frame(&mut pal1).unwrap();
    assert!(f1.interacted);
    assert_eq!(f1.voice_intent, Some(VoiceIntent::Wake));
    assert_eq!(f1.voice_confidence, 100);
    assert_eq!(f1.gesture, Some(GestureKind::Swipe(GestureDirection::Left)));
    assert_eq!(f1.agent_context, Some(AgentContext::FocusTarget(7)));
    assert_eq!(f1.agent_state, AgentState::Listening);
    assert_eq!(f1.focus_index, 3);
    assert!(!f1.ui.confirm);

    // Frame 2: agent_state persists across frames; voice navigation wraps 3 -> 0; voice adjust + confirm
    let events_f2 = VecEvents {
        queue: vec![
            PalEvent::VoiceIntent {
                intent: VoiceIntent::NavigateNext,
                confidence: 92,
            },
            PalEvent::VoiceIntent {
                intent: VoiceIntent::Adjust(-3),
                confidence: 88,
            },
            PalEvent::Adjust(5),
            PalEvent::VoiceIntent {
                intent: VoiceIntent::Confirm,
                confidence: 96,
            },
            PalEvent::AgentContext(AgentContext::SuggestAction(42)),
        ],
    };
    let mut pal2 = EmbeddedPal::new(screen, VecMonoSink::new(128, 64), events_f2, DummyClock(26));
    let f2 = tracker.poll_frame(&mut pal2).unwrap();
    assert_eq!(f2.agent_state, AgentState::Listening);
    assert_eq!(f2.focus_index, 0);
    assert_eq!(f2.adjust_delta, 2);
    assert!(f2.ui.confirm);
    assert_eq!(f2.voice_intent, Some(VoiceIntent::Confirm));
    assert_eq!(f2.voice_confidence, 96);
    assert_eq!(f2.agent_context, Some(AgentContext::SuggestAction(42)));

    // Frame 3: NavigatePrev wraps 0 -> 3; Gesture::Tilt and AgentContext::ContextTag
    let events_f3 = VecEvents {
        queue: vec![
            PalEvent::VoiceIntent {
                intent: VoiceIntent::NavigatePrev,
                confidence: 80,
            },
            PalEvent::Gesture(GestureKind::Tilt(GestureDirection::Up)),
            PalEvent::AgentContext(AgentContext::ContextTag(9)),
            PalEvent::AgentContext(AgentContext::StateChanged(AgentState::Idle)),
        ],
    };
    let mut pal3 = EmbeddedPal::new(screen, VecMonoSink::new(128, 64), events_f3, DummyClock(42));
    let f3 = tracker.poll_frame(&mut pal3).unwrap();
    assert_eq!(f3.focus_index, 3);
    assert_eq!(f3.gesture, Some(GestureKind::Tilt(GestureDirection::Up)));
    assert_eq!(f3.agent_state, AgentState::Idle);
    assert_eq!(tracker.agent_state(), AgentState::Idle);
}

#[test]
fn merged_input_and_deterministic_mixed_replay() {
    let screen = IRect::new(0, 0, 280, 220);

    // Physical input stream: pointer move/click + focus + adjust
    let physical = VecEvents {
        queue: vec![
            PalEvent::PointerMove { x: 10, y: 12 },
            PalEvent::FocusNext,
            PalEvent::Adjust(3),
        ],
    };
    // Semantic/NPU input stream: agent state + voice adjust + voice confirm + gesture
    let semantic = VecEvents {
        queue: vec![
            PalEvent::AgentContext(AgentContext::StateChanged(AgentState::Thinking)),
            PalEvent::VoiceIntent {
                intent: VoiceIntent::Adjust(2),
                confidence: 95,
            },
            PalEvent::VoiceIntent {
                intent: VoiceIntent::Confirm,
                confidence: 99,
            },
            PalEvent::Gesture(GestureKind::DoubleTap),
        ],
    };

    let merged = MergedInput::new(physical, semantic);
    assert_eq!(merged.parts().0.queue.len(), 3);
    assert_eq!(merged.parts().1.queue.len(), 4);

    // Primary is polled completely before secondary
    let mut pal = EmbeddedPal::new(screen, VecMonoSink::new(280, 224), merged, DummyClock(500));
    let mut tracker = InputTracker::new();
    tracker.sync_focusable_count(4);

    let frame = tracker.poll_frame(&mut pal).unwrap();
    assert_eq!(frame.ui.pointer, Some((10, 12)));
    assert_eq!(frame.focus_index, 1);
    assert_eq!(frame.adjust_delta, 5);
    assert!(frame.ui.confirm);
    assert_eq!(frame.gesture, Some(GestureKind::DoubleTap));
    assert_eq!(frame.agent_state, AgentState::Thinking);
    assert_eq!(frame.voice_intent, Some(VoiceIntent::Confirm));
    assert_eq!(frame.voice_confidence, 99);

    // Drain confirms both sources are now empty
    assert_eq!(pal.poll_event().unwrap(), None);

    // Verify parts_mut / into_parts
    let (_, input, _) = pal.into_parts();
    let (p_rem, s_rem) = input.into_parts();
    assert!(p_rem.queue.is_empty());
    assert!(s_rem.queue.is_empty());
    // Re-create to verify parts_mut compiles & mutates cleanly
    let mut m2 = MergedInput::new(
        VecEvents {
            queue: vec![PalEvent::Confirm],
        },
        VecEvents { queue: vec![] },
    );
    m2.parts_mut().1.queue.push(PalEvent::Quit);
    assert_eq!(m2.poll_event().unwrap(), Some(PalEvent::Confirm));
    assert_eq!(m2.poll_event().unwrap(), Some(PalEvent::Quit));
    assert_eq!(m2.poll_event().unwrap(), None);
}

#[cfg(feature = "os")]
#[test]
fn os_pal_virtual_clock_drives_deterministic_multimodal_replay() {
    use mio_embedded::os::OsPal;

    fn run_sequence() -> Vec<(u32, usize, i32, bool, AgentState, Option<GestureKind>)> {
        let mut pal = OsPal::new_virtual(128, 64, 1_000);
        let mut tracker = InputTracker::new();
        tracker.sync_focusable_count(3);

        let script: &[&[PalEvent]] = &[
            &[
                PalEvent::PointerDown { x: 20, y: 10 },
                PalEvent::PointerUp { x: 20, y: 10 },
                PalEvent::AgentContext(AgentContext::StateChanged(AgentState::Listening)),
            ],
            &[
                PalEvent::FocusNext,
                PalEvent::VoiceIntent {
                    intent: VoiceIntent::Adjust(4),
                    confidence: 90,
                },
                PalEvent::Gesture(GestureKind::Tap),
            ],
            &[
                PalEvent::AgentContext(AgentContext::FocusTarget(5)),
                PalEvent::VoiceIntent {
                    intent: VoiceIntent::Confirm,
                    confidence: 100,
                },
                PalEvent::AgentContext(AgentContext::StateChanged(AgentState::Speaking)),
            ],
        ];

        let mut trace = Vec::new();
        for frame_events in script {
            for &ev in *frame_events {
                pal.push_event(ev);
            }
            let f = tracker.poll_frame(&mut pal).unwrap();
            trace.push((
                pal.now_ms(),
                f.focus_index,
                f.adjust_delta,
                f.ui.confirm || f.ui.pointer_clicked,
                f.agent_state,
                f.gesture,
            ));
            pal.advance_ms(16);
        }

        // Verify set_virtual_ms and wrap-around advance_ms
        pal.set_virtual_ms(u32::MAX - 5);
        pal.advance_ms(10);
        assert_eq!(pal.now_ms(), 4);

        trace
    }

    let run_a = run_sequence();
    let run_b = run_sequence();
    assert_eq!(run_a, run_b);
    assert_eq!(
        run_a,
        vec![
            (1_000, 0, 0, true, AgentState::Listening, None),
            (1_016, 1, 4, false, AgentState::Listening, Some(GestureKind::Tap)),
            (1_032, 2, 0, true, AgentState::Speaking, None),
        ]
    );
}
