# GuitarToCV for the Mac

Plays an analog synth (or the DFAM) from a guitar or bass through the RME Fireface UCX II, in
real time, on the Mac. The C++ Raspberry Pi engine (`~/github/GuitarToCV`) ported to Rust, with a
native GUI.

## Connections

| What | Where |
|---|---|
| Instrument | UCX II **Inst/Line 3** (Hi-Z), device "Fireface" (not "UCX2 Live"), 44.1 kHz |
| DFAM mode | Pitch **AN3**, Velocity **AN4**, Trigger **AN5** (5 ms pulse per pick) |
| Analog Synth mode | Pitch **AN3**, Velocity **AN4**, Gate **AN6** (sustained ADSR gate) |

Pitch is 1 V/oct with 0 V = A1 (55 Hz), never quantised. Nominal full scale is 9.76 V (+19 dBu),
uncalibrated: use CV Outputs → *Calibrate with a multimeter* (send 1.000 V, type the reading;
optionally also 0 V for the offset) and the 0/1/3 V test buttons (1 V and 3 V trim a VCO's scale).

## TotalMix setup (do this once; the app never touches TotalMix)

1. Set the UCX II to 44.1 kHz.
2. For each CV jack you use, route **Playback 3..6** to **AN3..AN6** at **0 dB**, with nothing else
   (no input, no other playback) mixed onto that output. Keep these playbacks off outputs 1/2.
3. Set AN3..AN6 to the **+19 dBu** reference level, no EQ/dynamics/low cut on them.
4. Inst 3: Hi-Z on, gain to taste (watch Monitor → Input level).

Every output starts OFF. Switch rows on in the CV Outputs tab only once the patch is ready.

## Tabs

Play (note + cents, pitch trail, metronome: Space / T / Up-Down), Tuner (Guitar 6, Bass 4, Bass 5;
the mode also sets the engine's pitch range), CV Outputs, Monitor (devices, input level, figures).
