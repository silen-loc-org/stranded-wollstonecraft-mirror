#!/usr/bin/env python3
"""Synthesize the POC sound set into assets/audio/*.wav (stdlib only).

These are placeholders with the right timing and feel, so the audio code
paths (looping ambience, one-shots, volume, panning) are exercised. Replace
them with recorded or licensed sounds by keeping the same filenames.

Usage: python3 tools/gen_audio.py
"""
import math
import pathlib
import random
import struct
import wave

SR = 44100
OUT = pathlib.Path(__file__).resolve().parent.parent / "assets" / "audio"
rng = random.Random(1147)


def write(name, samples):
    OUT.mkdir(parents=True, exist_ok=True)
    peak = max(1e-6, max(abs(s) for s in samples))
    gain = 0.89 / peak
    with wave.open(str(OUT / name), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(b"".join(struct.pack("<h", int(s * gain * 32767)) for s in samples))
    print(f"  {name:<18} {len(samples) / SR:5.2f}s")


def noise(n):
    return [rng.uniform(-1, 1) for _ in range(n)]


def lowpass(x, cutoff):
    a = 1 - math.exp(-2 * math.pi * cutoff / SR)
    y, out = 0.0, []
    for s in x:
        y += a * (s - y)
        out.append(y)
    return out


def highpass(x, cutoff):
    lp = lowpass(x, cutoff)
    return [a - b for a, b in zip(x, lp)]


def env(n, attack, decay):
    a, d = int(attack * SR), int(decay * SR)
    return [
        (i / a if i < a else math.exp(-(i - a) / max(1, d)))
        for i in range(n)
    ]


def seamless(x, fade):
    """Crossfade the tail into the head so the clip loops without a click."""
    f = int(fade * SR)
    body = x[: len(x) - f]
    for i in range(f):
        t = i / f
        body[i] = body[i] * t + x[len(x) - f + i] * (1 - t)
    return body


def rain_loop():
    n = SR * 8
    hiss = highpass(lowpass(noise(n), 6000), 400)
    drops = [0.0] * n
    for _ in range(2600):
        p = rng.randrange(n - 800)
        amp = rng.uniform(0.2, 1.0)
        f = rng.uniform(2500, 6000)
        for i in range(600):
            drops[p + i] += amp * math.sin(2 * math.pi * f * i / SR) * math.exp(-i / 90)
    mix = [0.6 * h + 0.25 * d for h, d in zip(hiss, drops)]
    return seamless(mix, 0.5)


def city_loop():
    n = SR * 10
    rumble = lowpass(noise(n), 120)
    mix = []
    for i, r in enumerate(rumble):
        t = i / SR
        swell = 0.6 + 0.4 * math.sin(2 * math.pi * t / 10)
        hum = 0.15 * math.sin(2 * math.pi * 60 * t) + 0.08 * math.sin(2 * math.pi * 120 * t)
        mix.append(swell * r * 3 + hum * 0.3)
    return seamless(mix, 0.8)


def whistle():
    # Two-note wolf whistle: rising sweep, gap, rise-and-fall sweep.
    out, phase = [], 0.0
    def sweep(dur, f0, f1, shape):
        nonlocal phase
        n = int(dur * SR)
        for i in range(n):
            t = i / n
            f = f0 + (f1 - f0) * shape(t)
            phase += 2 * math.pi * f / SR
            a = math.sin(math.pi * t) ** 0.6
            out.append(a * (math.sin(phase) + 0.05 * rng.uniform(-1, 1)))
    sweep(0.28, 1100, 2600, lambda t: t ** 0.7)
    out.extend([0.0] * int(0.12 * SR))
    sweep(0.55, 1200, 2700, lambda t: math.sin(math.pi * t * 0.85))
    return out


def punch_hit():
    n = int(0.35 * SR)
    thump = [math.sin(2 * math.pi * (90 - 40 * i / n) * i / SR) for i in range(n)]
    slap = highpass(noise(n), 1500)
    e1, e2 = env(n, 0.002, 0.06), env(n, 0.001, 0.012)
    return [0.9 * a * x + 0.6 * b * y for a, x, b, y in zip(e1, thump, e2, slap)]


def swing():
    n = int(0.25 * SR)
    x = lowpass(highpass(noise(n), 500), 2500)
    return [s * math.sin(math.pi * i / n) ** 2 for i, s in enumerate(x)]


def block():
    n = int(0.2 * SR)
    knock = [math.sin(2 * math.pi * 210 * i / SR) + 0.5 * math.sin(2 * math.pi * 470 * i / SR) for i in range(n)]
    e = env(n, 0.001, 0.025)
    clack = highpass(noise(n), 2500)
    e2 = env(n, 0.0005, 0.006)
    return [a * k + 0.7 * b * c for a, k, b, c in zip(e, knock, e2, clack)]


def body_fall():
    n = int(0.7 * SR)
    x = lowpass(noise(n), 250)
    e = env(n, 0.004, 0.09)
    second = [0.0] * n
    o = int(0.18 * SR)
    for i in range(n - o):
        second[i + o] = 0.5 * x[i] * e[i]
    return [a * s * 4 + b * 4 for a, s, b in zip(e, x, second)]


def crowd(cheer):
    n = SR * (3 if cheer else 6)
    voices = [0.0] * n
    for _ in range(40 if cheer else 25):
        f0 = rng.uniform(110, 260)
        start = rng.randrange(0, n // 3) if cheer else rng.randrange(0, n)
        dur = int(rng.uniform(0.4, 1.6) * SR)
        vib = rng.uniform(3, 7)
        ph = 0.0
        for i in range(min(dur, n - start)):
            t = i / dur
            f = f0 * (1 + (0.35 * t if cheer else 0.05 * math.sin(2 * math.pi * vib * i / SR)))
            ph += 2 * math.pi * f / SR
            formant = math.sin(ph) + 0.5 * math.sin(2 * ph) + 0.3 * math.sin(3 * ph)
            voices[start + i] += formant * math.sin(math.pi * t) * 0.2
    breath = lowpass(noise(n), 1800)
    mix = [v + 0.3 * b for v, b in zip(voices, breath)]
    if cheer:
        e = env(n, 0.15, 1.2)
        claps = [0.0] * n
        for _ in range(90):
            p = rng.randrange(int(0.2 * SR), n - 2000)
            for i in range(1500):
                claps[p + i] += rng.uniform(-1, 1) * math.exp(-i / 120) * 0.5
        return [a * m + c * a for a, m, c in zip(e, mix, claps)]
    return seamless(lowpass(mix, 1200), 0.6)


def footstep():
    n = int(0.18 * SR)
    x = lowpass(noise(n), 900)
    splash = highpass(noise(n), 3000)
    e, e2 = env(n, 0.002, 0.03), env(n, 0.01, 0.05)
    return [a * s * 2 + 0.25 * b * p for a, s, b, p in zip(e, x, e2, splash)]


def door():
    n = int(1.0 * SR)
    creak = []
    ph = 0.0
    for i in range(int(0.5 * SR)):
        f = 300 + 120 * math.sin(i / SR * 9)
        ph += 2 * math.pi * f / SR
        creak.append(0.3 * math.sin(ph) * (1 if math.sin(ph * 0.05) > 0 else 0.5))
    thud = punch_hit()
    out = creak + [0.0] * (n - len(creak))
    o = int(0.55 * SR)
    for i, s in enumerate(thud):
        if o + i < n:
            out[o + i] += s
    return out


if __name__ == "__main__":
    write("rain_loop.wav", rain_loop())
    write("city_loop.wav", city_loop())
    write("crowd_loop.wav", crowd(False))
    write("crowd_cheer.wav", crowd(True))
    write("whistle.wav", whistle())
    write("hit.wav", punch_hit())
    write("swing.wav", swing())
    write("block.wav", block())
    write("body_fall.wav", body_fall())
    write("footstep.wav", footstep())
    write("door.wav", door())
    print(f"audio ready in {OUT}")
