# Fox hunt, a YouTube Short (1080 x 1920), recorded from the simulator (the firmware's own screens). Format: see
# preview.story; `format: short` makes it vertical. The hidden transmitter is the simulator's `event fox` (H): its
# level sweeps a first pass peaking near -68 dBm 4 s after it comes on, and a stronger one near -57 at 13 s, every
# 20 s. Claims: CLAIMS.md (FOX-1 to FOX-3).

kind: intro
title: Find a hidden transmitter
left: with your RT-950 Pro.
seconds: 3.5
format: short
key_gap: 450
music: music/concentration.wav
---
title: MENU 0 4 7
left: Fox hunt: the signal level, big.
right: ▲▼ set the history, 5 to 60 s.
setup: home; wait 500ms
script:
  menu 0 4 7
  wait 600ms
  press UP
  wait 400ms
  event fox
  wait 300ms
  press 1
  wait 5000ms
hold: 1
---
title: Turn the antenna
left: Green while the squelch is open. || The peak holds the strongest.
setup: wait 10ms
script:
  wait 9300ms
hold: 1
---
title: Keep hunting
left: 2 clears the peak; 1 starts over. || The screen stays lit all hunt.
setup: wait 10ms
script:
  wait 1000ms
  press 2
  wait 7800ms
hold: 1.5
---
kind: outro
title: Ferrite
left: Free firmware for the Radtel RT-950 Pro. || ferritefw.dev
seconds: 4
