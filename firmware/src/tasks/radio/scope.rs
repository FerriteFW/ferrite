//! The band scope and the home strip.

use super::*;

impl Radio {
    /// SCOPE-4, SCOPE-13: the scope on (the centre's chip sweeps, the other sleeps, the relay stays) or off (the
    /// engines retune on the next tick).
    pub(super) async fn scope(&mut self, centre: Freq10, step: u16, on: bool) {
        // VDP: end any active tone probe before Scope changes ownership.
        if let Some(sc) = self.scope.as_ref() {
            if let Some(slot) = sc.home {
                let i = slot as usize % SLOTS;
                if self.hints[i].probing() {
                    self.hints[i].retuned();
                    let cfg = self.slots[i];
                    radio_chip::subtone(
                        &mut self.chip(sc.chip),
                        cfg.rx_tone,
                        cfg.rx_tail,
                    );
                }
            }
        }
        // VDP: restore the independent Scope detector before leaving
        // or restarting Scope. Do not touch the Home Strip decoder.
        let restore_scope = self.scope.as_ref().and_then(|sc| {
            (sc.home.is_none() && sc.tone_hint.probing())
                .then_some(sc.chip)
        });
        if let Some(chip) = restore_scope {
            radio_chip::subtone(&mut self.chip(chip), 0, false);
        }

        self.tuned = [None; 2];
        self.bcast_audio(now_ms() as u32, false); // the speaker off, or the broadcast's alone (MODE-5)
        if !on {
            for n in 0..2u8 {
                if self.has(n) {
                    self.chip(n).af_out(AfOut::Mute);
                }
            }
            self.scope = None;
            self.live.mode = ModeLive::Off;
            log(b"scope ", 0);
            return;
        }
        let chip = Sel::rx(centre).chip();
        let (n, tenths, strip) = self.scope_cfg;
        let home = strip.then_some(self.active);
        let n = n.clamp(1, ferrite_core::msg::SCOPE_BARS as u8);
        let keep = self.scope.as_ref().filter(|sc| sc.centre == centre && sc.step == step as Freq10 && sc.n == n);
        let last = keep.map_or([0; ferrite_core::msg::SCOPE_BARS], |sc| sc.last);
        self.scope = Some(ScopeRun {
            chip,
            centre,
            step: step as Freq10,
            n,
            dwell_us: tenths.max(1) as u32 * 100,
            i: 0,
            last,
            sweeps: 0,
            started: now_ms() as u32,
            listen: 0,
            mode: 0,
            tone_hint: {
                let mut hint = Hint::new();
                hint.set_ident(true);
                hint
            },
            home,
            look: 0,
            since: 0,
            closed: 0,
        });
        self.live.mode = ModeLive::Scope { centre, bars: last, packed: ferrite_core::scopepack::pack(0, false, n).expect("valid scope bars"), sweeps: 0, listen: 0, tone: 0, };
        if self.has(1 - chip) {
            self.tune_chip(1 - chip, None).await;
        }
        // The chip's full receive setup once on the centre (filter, demod, squelch), muted; the path asked for with
        // Cause::Auto, so the relay never moves (SCOPE-5). The strip's is its slot's own (tone, squelch level).
        self.tune_chip(chip, Some((home.unwrap_or(SCOPE_SLOT), centre))).await;
        self.chip(chip).af_out(AfOut::Mute);
        self.select_rx(centre, Cause::Auto).await;
        self.scope_point();
        log(b"scope points ", n as u32);
    }

    /// SCOPE-11: listen on `freq` with the scope's mode (the path set first); 0 goes back to sweeping.
    pub(super) async fn scope_listen(&mut self, freq: Freq10, mode: u8) {
        // Restore the detector before borrowing Scope mutably.
        let restore = self.scope.as_ref().and_then(|sc| {
            (sc.listen != freq || sc.mode != mode)
                .then_some((sc.chip, sc.home.is_none() && sc.tone_hint.probing()))
        });

        if let Some((chip, true)) = restore {
            radio_chip::subtone(&mut self.chip(chip), 0, false);
        }

        let Some(sc) = self.scope.as_mut() else { return };
        // VDP: reset the independent tone detector on a new listen.
        if sc.listen != freq || sc.mode != mode {
            sc.tone_hint = {
                let mut hint = Hint::new();
                hint.set_ident(true);
                hint
            };
            if let ModeLive::Scope { tone, .. } = &mut self.live.mode {
                *tone = 0;
            }
        }
        (sc.listen, sc.mode) = (freq, mode);
        let chip = sc.chip;
        let back = sc.centre;
        self.tuned[chip as usize] = None;
        self.tune_chip(chip, Some((SCOPE_SLOT, if freq != 0 { freq } else { back }))).await;
        self.chip(chip).af_out(AfOut::Mute);
        self.open_delay(chip, false); // SQL-17: listening is ordinary receive
        if freq != 0 {
            self.select_rx(freq, Cause::Auto).await;
        } else {
            speaker(false);
            self.scope_point();
        }
    }

    /// The frequency of point `i`, or None when it needs the other chip or relay state (SCOPE-5) or no chip
    /// receives it.
    fn scope_freq(sc: &ScopeRun, i: u8) -> Option<Freq10> {
        let low = sc.centre as i64 - sc.step as i64 * sc.n as i64 / 2;
        let f = low + sc.step as i64 * i as i64;
        let f = Freq10::try_from(f).ok()?;
        let (here, centre) = (Sel::rx(f), Sel::rx(sc.centre));
        (here.chip() == centre.chip() && here.relay() == centre.relay() && freq::receivable(f)).then_some(f)
    }

    /// Tune the scope's chip to its current point: stock's per-point sequence, frequency then the REG_30 retune.
    pub(super) fn scope_point(&mut self) {
        let Some(sc) = self.scope.as_ref() else { return };
        if let Some(f) = Self::scope_freq(sc, sc.i) {
            let chip = sc.chip;
            let w = self.sqcal.rx_word(f); // CAL-12
            let mut bk = self.chip(chip);
            bk.set_freq(w * 10);
            bk.rx_on();
        }
    }

    /// The scope's tick: while listening, the squelch decides the audio; while sweeping, the point tuned at the
    /// last wait is read (after the dwell) and the next is tuned. Each sweep's time goes to the bring-up log.
    /// In slow flash (memory.x): once a point, at least 2 ms apart; the chip's writes it calls stay fast.
    #[inline(never)]
    pub(super) fn scope_tick(&mut self, now: u32) {
        let Some(mut sc) = self.scope.take() else { return };
        let chip = sc.chip;
        // SQL-9.4: a latched or held monitor on the strip's slot holds it there, open, as on home without the strip
        // (it was ignored: monitor worked only once a menu stopped the strip). Not while the slot is muted or off.
        // SQL-13.2: level 0 likewise (always open: the strip stays on the slot, as on home without it).
        let silenced = |s: u8| (self.user_mute | self.user_off) & 1 << s != 0;
        let monitored = sc.home.is_some_and(|s| self.monitor & 1 << s != 0 && !silenced(s));
        let held = sc.home.is_some_and(|s| ferrite_core::softsq::strip_held(self.monitor & 1 << s != 0, self.slots[s as usize % SLOTS].sq, silenced(s)));
        if sc.listen != 0 {
            let mut bk = self.chip(chip);
            let (st, rssi) = (bk.status(), bk.rssi_dbm());
            let open = st.squelch_open || held;
            let mut heard = open;
            if let Some(s) = sc.home {
                // MODE-5: the strip held on its slot's frequency: that slot's tone and quick mute (HOME-15) decide
                // the audio, its card shows it; HOLD_CLOSED closed polls and the sweep goes on where it was.
                let i = s as usize % SLOTS;
                // SQL-13.2: level 0 holds the strip here (in `held`), open, its tone still deciding the audio
                // Detector status bits cannot validate the RX tone while probing.
                heard = monitored || (!self.hints[i].probing()
                    && self.slots[i].toned(open, &st)
                    && self.user_mute & 1 << s == 0);
                sc.closed = if open { 0 } else { sc.closed + 1 };
                if sc.closed >= HOLD_CLOSED {
                    sc.listen = 0;
                    if self.hints[i].probing() {
                        self.hints[i].retuned();
                        let slot = self.slots[i];
                        radio_chip::subtone(
                            &mut self.chip(chip),
                            slot.rx_tone,
                            slot.rx_tail,
                        );
                    }
                }
                // VDP: identify CTCSS/DCS while the strip is held on
                // the active slot, without treating probe bits as a match.
                let probing = self.hints[i].probing();
                let matched = self.slots[i].toned(open, &st);

                if probing {
                    let (c, d) = self.chip(chip).subtone_scan();
                    let word = radio_chip::heard_tone(
                        c, d,
                        &ferrite_app::slot::CTCSS,
                        &ferrite_app::slot::DCS,
                    );
                    if let Some(word) = word {
                        if self.hints[i].found(now, word) == HintAct::Restore {
                            let slot = self.slots[i];
                            radio_chip::subtone(
                                &mut self.chip(chip),
                                slot.rx_tone,
                                slot.rx_tail,
                            );
                        }
                    }
                }

                let eligible = sc.listen != 0
                    && !self.scans[i].running()
                    && !monitored;

                let slot = self.slots[i];
                match self.hints[i].tick(
                    now,
                    slot.freq,
                    slot.rx_tone,
                    st.squelch_open,
                    matched && !probing,
                    eligible,
                ) {
                    HintAct::Start => {
                        radio_chip::tone_probe(&mut self.chip(chip));
                    }
                    HintAct::Restore => {
                        radio_chip::subtone(
                            &mut self.chip(chip),
                            slot.rx_tone,
                            slot.rx_tail,
                        );
                    }
                    HintAct::None => {}
                }

                let l = &mut self.live.slots[i];
                l.heard_tone = self.hints[i].heard;
                // SQL-12.4: home's meter shows the level while open or monitored, else empty; the squelch screen
                // reads `rssi_raw`, the level as read (SQL-12.1). Level 0 is in `open`.
                let shown = if open || monitored { rssi } else { rssi.min(-121) };
                (l.squelch_open, l.rssi, l.rssi_raw) = (open, shown, rssi);
                l.carrier = st.squelch_open; // SQL-13.1: the chip's own decision
            }
            // VDP: independent CTCSS/DCS identification in Scope listen.
            // The Home Strip keeps its existing per-slot decoder.
            if sc.home.is_none() && sc.mode != 2 && sc.listen != 0 {
                let probing = sc.tone_hint.probing();

                if probing {
                    let (c, d) = self.chip(chip).subtone_scan();
                    if let Some(word) = radio_chip::heard_tone(
                        c, d,
                        &ferrite_app::slot::CTCSS,
                        &ferrite_app::slot::DCS,
                    ) {
                        if sc.tone_hint.found(now, word) == HintAct::Restore {
                            radio_chip::subtone(&mut self.chip(chip), 0, false);
                        }
                    }
                }

                match sc.tone_hint.tick(
                    now,
                    sc.listen,
                    0,
                    st.squelch_open,
                    false,
                    true,
                ) {
                    HintAct::Start => {
                        radio_chip::tone_probe(&mut self.chip(chip));
                    }
                    HintAct::Restore => {
                        radio_chip::subtone(&mut self.chip(chip), 0, false);
                    }
                    HintAct::None => {}
                }
            }

            self.chip(chip).af_out(if heard { AfOut::Normal } else { AfOut::Mute });
            self.bcast_audio(now, heard); // BCR-24: a call heard mutes the broadcast, which returns 2 s after
            if let ModeLive::Scope { listen, packed, tone, .. } = &mut self.live.mode {
                *listen = sc.listen;
                *tone = sc.home.map_or(sc.tone_hint.heard, |s| self.hints[s as usize % SLOTS].heard);
                *packed = ferrite_core::scopepack::pack(0, open, sc.n).expect("valid scope bars");
            }
            let back = sc.listen == 0;
            self.scope = Some(sc);
            if back {
                self.scope_point();
            }
            return;
        }
        self.bcast_audio(now, false); // the broadcast's 2 s return after a hold (BCR-24)
        if self.sweep_hold.held(now) {
            self.scope = Some(sc);
            return; // SCOPE-14: the UI first
        }
        if sc.look > 0 {
            // MODE-5: the strip on its slot's own frequency: a carrier there holds the sweep.
            sc.look -= 1;
            let back = if held || self.chip(chip).status().squelch_open {
                (sc.listen, sc.closed, sc.look) = (self.slots[sc.home.unwrap_or(0) as usize % SLOTS].rx_freq(), 0, 0);
                self.open_delay(chip, false); // SQL-17: held on the call, ordinary receive
                false
            } else {
                sc.look == 0
            };
            self.scope = Some(sc);
            if back {
                self.scope_point();
            }
            return;
        }
        let i = sc.i as usize;
        let level = if Self::scope_freq(&sc, sc.i).is_some() {
            let dbm = self.chip(chip).rssi_dbm();
            (dbm + 160).clamp(1, 255) as u8
        } else {
            0
        };
        let bar = if level != 0 && sc.last[i] != 0 { ((level as u16 + sc.last[i] as u16) / 2) as u8 } else { level };
        sc.last[i] = level;
        if let ModeLive::Scope { bars, listen, packed, .. } = &mut self.live.mode {
            bars[i] = bar;
            *listen = 0;
            *packed = ferrite_core::scopepack::pack(0, false, sc.n).expect("valid scope bars");
        }
        sc.i += 1;
        if sc.i >= sc.n {
            sc.i = 0;
            sc.sweeps = sc.sweeps.wrapping_add(1);
            if let ModeLive::Scope { sweeps, .. } = &mut self.live.mode {
                *sweeps = sc.sweeps;
            }
            log(b"scope sweep ms ", now.wrapping_sub(sc.started));
            sc.started = now;
        }
        if let Some(s) = sc.home {
            sc.since += 1;
            if sc.since >= LOOK_EVERY || held {
                // MODE-5: back to the slot's own frequency for a look, then on from the next point.
                (sc.since, sc.look) = (0, LOOK_WAITS);
                let f = self.slots[s as usize % SLOTS].rx_freq();
                self.scope = Some(sc);
                self.open_delay(chip, true); // SQL-17: the look hears a carrier at once
                let w = self.sqcal.rx_word(f); // CAL-12
                let mut bk = self.chip(chip);
                bk.set_freq(w * 10);
                bk.rx_on();
                return;
            }
        }
        self.scope = Some(sc);
        self.scope_point();
    }
}
