#!/usr/bin/env python3
"""Generate the 1920x1080 @ 30fps X/Twitter demo video for `agy-toolbar`.

Renders an authentic live `agy` CLI terminal recording where themes, styles,
progress bars, and models switch in real time while the user works—invoking
the real `target/release/agy-toolbar` binary for every toolbar state and tick.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import tempfile
import unicodedata
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
BIN_PATH = REPO_ROOT / "target" / "release" / "agy-toolbar"
OUT_VIDEO = REPO_ROOT / "samples" / "agy-toolbar-v0.1.0-x.mp4"

WIDTH = 1920
HEIGHT = 1080
FPS = 30
DURATION_S = 38.5
TOTAL_FRAMES = int(DURATION_S * FPS)  # 1155

# Piecewise linear time warp: (src_start, src_end, video_duration_s)
# Slows down each theme showcase so short themes stay readable while keeping
# all session events, typing, diffs, prompts, and /model switches synchronized.
TIME_WARP_SEGMENTS: tuple[tuple[float, float, float], ...] = (
    (0.0, 3.8, 3.8),  # antigravity (1.0x)
    (3.8, 7.1, 4.3),  # tokyo-night (1.3x)
    (7.1, 10.4, 4.3),  # catppuccin-mocha (1.3x)
    (10.4, 13.5, 4.0),  # dracula (1.3x)
    (13.5, 15.2, 3.2),  # nord (~1.9x)
    (15.2, 17.0, 3.4),  # gruvbox (~1.9x)
    (17.0, 20.6, 4.5),  # cyberpunk (1.25x)
    (20.6, 21.8, 2.6),  # chameleon-neon (~2.2x)
    (21.8, 23.1, 2.9),  # chameleon-carbon (~2.2x)
    (23.1, 24.6, 3.0),  # chameleon-orchestrator (2.0x)
    (24.6, 26.5, 2.5),  # antigravity return (~1.3x)
)


def _build_warp_table() -> tuple[tuple[float, float, float, float], ...]:
    table: list[tuple[float, float, float, float]] = []
    vid_t = 0.0
    for src_s, src_e, vid_d in TIME_WARP_SEGMENTS:
        table.append((vid_t, vid_t + vid_d, src_s, src_e))
        vid_t += vid_d
    return tuple(table)


_WARP_TABLE = _build_warp_table()
assert abs(_WARP_TABLE[-1][1] - DURATION_S) < 1e-6


def _video_to_src_time(t_video: float) -> float:
    if t_video <= 0.0:
        return 0.0
    for vid_s, vid_e, src_s, src_e in _WARP_TABLE:
        if t_video <= vid_e:
            u = (t_video - vid_s) / (vid_e - vid_s)
            return src_s + u * (src_e - src_s)
    return _WARP_TABLE[-1][3]


def _src_to_video_time(t_src: float) -> float:
    if t_src <= 0.0:
        return 0.0
    for vid_s, vid_e, src_s, src_e in _WARP_TABLE:
        if t_src <= src_e:
            u = (t_src - src_s) / (src_e - src_s)
            return vid_s + u * (vid_e - vid_s)
    return _WARP_TABLE[-1][1]


USER_FONTS_DIR = Path.home() / ".local" / "share" / "fonts"

FONT_MONO_REG = [
    str(USER_FONTS_DIR / "DejaVu Sans Mono for Powerline.ttf"),
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
]
FONT_MONO_BOLD = [
    str(USER_FONTS_DIR / "DejaVu Sans Mono Bold for Powerline.ttf"),
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
]
FONT_MONO_ITALIC = [
    str(USER_FONTS_DIR / "DejaVu Sans Mono Oblique for Powerline.ttf"),
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Oblique.ttf",
]
FONT_SANS_REG = [
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
]
FONT_SANS_BOLD = [
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
]

RGB = tuple[int, int, int]

ANSI16_DARK: list[RGB] = [
    (30, 34, 48),  # 0 black
    (243, 139, 168),  # 1 red
    (166, 227, 161),  # 2 green
    (249, 226, 175),  # 3 yellow
    (137, 180, 250),  # 4 blue
    (203, 166, 247),  # 5 magenta
    (148, 226, 213),  # 6 cyan
    (186, 194, 222),  # 7 white
    (88, 91, 112),  # 8 bright black
    (243, 139, 168),  # 9 bright red
    (166, 227, 161),  # 10 bright green
    (249, 226, 175),  # 11 bright yellow
    (137, 180, 250),  # 12 bright blue
    (245, 194, 231),  # 13 bright magenta
    (137, 220, 235),  # 14 bright cyan
    (235, 240, 255),  # 15 bright white
]


@dataclass(frozen=True)
class ThemeVisual:
    name: str
    bg: RGB
    header: RGB
    border: RGB
    accent: RGB
    fg: RGB
    dim: RGB


THEMES: dict[str, ThemeVisual] = {
    "antigravity": ThemeVisual(
        name="antigravity",
        bg=(11, 14, 23),
        header=(18, 23, 38),
        border=(36, 48, 74),
        accent=(56, 189, 248),
        fg=(218, 226, 248),
        dim=(116, 130, 164),
    ),
    "tokyo-night": ThemeVisual(
        name="tokyo-night",
        bg=(26, 27, 38),
        header=(22, 22, 30),
        border=(52, 59, 88),
        accent=(122, 162, 247),
        fg=(192, 202, 245),
        dim=(115, 122, 162),
    ),
    "catppuccin-mocha": ThemeVisual(
        name="catppuccin-mocha",
        bg=(30, 30, 46),
        header=(24, 24, 37),
        border=(69, 71, 90),
        accent=(203, 166, 247),
        fg=(205, 214, 244),
        dim=(127, 132, 156),
    ),
    "dracula": ThemeVisual(
        name="dracula",
        bg=(40, 42, 54),
        header=(33, 34, 44),
        border=(68, 71, 90),
        accent=(189, 147, 249),
        fg=(248, 248, 242),
        dim=(132, 144, 184),
    ),
    "nord": ThemeVisual(
        name="nord",
        bg=(46, 52, 64),
        header=(39, 44, 54),
        border=(76, 86, 106),
        accent=(136, 192, 208),
        fg=(229, 233, 240),
        dim=(136, 148, 170),
    ),
    "gruvbox": ThemeVisual(
        name="gruvbox",
        bg=(40, 40, 40),
        header=(29, 32, 33),
        border=(80, 73, 69),
        accent=(250, 189, 47),
        fg=(235, 219, 178),
        dim=(168, 153, 132),
    ),
    "cyberpunk": ThemeVisual(
        name="cyberpunk",
        bg=(13, 10, 26),
        header=(22, 15, 46),
        border=(62, 42, 104),
        accent=(0, 240, 255),
        fg=(228, 232, 255),
        dim=(138, 132, 186),
    ),
    "chameleon-neon": ThemeVisual(
        name="chameleon",
        bg=(11, 14, 23),
        header=(18, 23, 38),
        border=(34, 64, 86),
        accent=(0, 240, 255),
        fg=(218, 226, 248),
        dim=(116, 136, 168),
    ),
    "chameleon-carbon": ThemeVisual(
        name="chameleon",
        bg=(18, 15, 13),
        header=(28, 22, 18),
        border=(78, 56, 36),
        accent=(245, 158, 11),
        fg=(242, 232, 218),
        dim=(156, 136, 116),
    ),
    "chameleon-orchestrator": ThemeVisual(
        name="chameleon",
        bg=(16, 15, 22),
        header=(25, 23, 34),
        border=(78, 66, 38),
        accent=(251, 191, 36),
        fg=(244, 238, 220),
        dim=(154, 146, 130),
    ),
}


def _lerp_rgb(c1: RGB, c2: RGB, t: float) -> RGB:
    t = max(0.0, min(1.0, t))
    return (
        round(c1[0] + (c2[0] - c1[0]) * t),
        round(c1[1] + (c2[1] - c1[1]) * t),
        round(c1[2] + (c2[2] - c1[2]) * t),
    )


def _ease_out_cubic(t: float) -> float:
    t = max(0.0, min(1.0, t))
    return 1.0 - (1.0 - t) ** 3


def _ease_in_out(t: float) -> float:
    t = max(0.0, min(1.0, t))
    return t * t * (3.0 - 2.0 * t)


def _interp_theme(a: ThemeVisual, b: ThemeVisual, t: float) -> ThemeVisual:
    return ThemeVisual(
        name=b.name if t >= 0.5 else a.name,
        bg=_lerp_rgb(a.bg, b.bg, t),
        header=_lerp_rgb(a.header, b.header, t),
        border=_lerp_rgb(a.border, b.border, t),
        accent=_lerp_rgb(a.accent, b.accent, t),
        fg=_lerp_rgb(a.fg, b.fg, t),
        dim=_lerp_rgb(a.dim, b.dim, t),
    )


def _xterm_256(idx: int) -> RGB:
    if 0 <= idx < 16:
        return ANSI16_DARK[idx]
    if 16 <= idx <= 231:
        idx -= 16
        r = idx // 36
        g = (idx % 36) // 6
        b = idx % 6
        levels = (0, 95, 135, 175, 215, 255)
        return (levels[r], levels[g], levels[b])
    if 232 <= idx <= 255:
        v = 8 + (idx - 232) * 10
        return (v, v, v)
    return ANSI16_DARK[7]


@dataclass(frozen=True)
class AnsiStyle:
    fg: RGB | None = None
    bg: RGB | None = None
    bold: bool = False
    dim: bool = False
    italic: bool = False
    underline: bool = False
    blink: bool = False
    reverse: bool = False


ANSI_TOKEN_RE = re.compile(
    r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)"
    r"|\x1b\[([0-9;:?]*)([@-~])"
    r"|\x1b[@-Z\\-_]"
)


def parse_ansi_lines(text: str) -> list[list[tuple[str, AnsiStyle]]]:
    style = AnsiStyle()
    lines: list[list[tuple[str, AnsiStyle]]] = [[]]
    pos = 0

    for m in ANSI_TOKEN_RE.finditer(text):
        chunk = text[pos : m.start()]
        for ch in chunk:
            if ch == "\n":
                lines.append([])
            elif ch == "\r" or ord(ch) < 32 or ch in ("\ufe0e", "\ufe0f", "\u200d"):
                continue
            else:
                lines[-1].append((ch, style))
                if unicodedata.east_asian_width(ch) in ("W", "F"):
                    lines[-1].append(("", style))
        pos = m.end()

        params_raw = m.group(1)
        final = m.group(2)
        if final != "m":
            continue

        codes: list[int] = []
        if not params_raw:
            codes = [0]
        else:
            for part in params_raw.replace(":", ";").split(";"):
                if part == "":
                    codes.append(0)
                else:
                    try:
                        codes.append(int(part))
                    except ValueError:
                        codes.append(0)

        fg = style.fg
        bg = style.bg
        bold = style.bold
        dim = style.dim
        italic = style.italic
        underline = style.underline
        blink = style.blink
        reverse = style.reverse

        i = 0
        while i < len(codes):
            c = codes[i]
            if c == 0:
                fg = None
                bg = None
                bold = dim = italic = underline = blink = reverse = False
            elif c == 1:
                bold = True
            elif c == 2:
                dim = True
            elif c == 3:
                italic = True
            elif c == 4:
                underline = True
            elif c in (5, 6):
                blink = True
            elif c == 7:
                reverse = True
            elif c == 22:
                bold = False
                dim = False
            elif c == 23:
                italic = False
            elif c == 24:
                underline = False
            elif c == 25:
                blink = False
            elif c == 27:
                reverse = False
            elif 30 <= c <= 37:
                fg = ANSI16_DARK[c - 30]
            elif c == 39:
                fg = None
            elif 40 <= c <= 47:
                bg = ANSI16_DARK[c - 40]
            elif c == 49:
                bg = None
            elif 90 <= c <= 97:
                fg = ANSI16_DARK[c - 90 + 8]
            elif 100 <= c <= 107:
                bg = ANSI16_DARK[c - 100 + 8]
            elif c in (38, 48):
                is_fg = c == 38
                if i + 1 < len(codes):
                    mode = codes[i + 1]
                    if mode == 5 and i + 2 < len(codes):
                        col = _xterm_256(codes[i + 2])
                        if is_fg:
                            fg = col
                        else:
                            bg = col
                        i += 2
                    elif mode == 2 and i + 4 < len(codes):
                        col = (
                            max(0, min(255, codes[i + 2])),
                            max(0, min(255, codes[i + 3])),
                            max(0, min(255, codes[i + 4])),
                        )
                        if is_fg:
                            fg = col
                        else:
                            bg = col
                        i += 4
            i += 1

        style = AnsiStyle(
            fg=fg,
            bg=bg,
            bold=bold,
            dim=dim,
            italic=italic,
            underline=underline,
            blink=blink,
            reverse=reverse,
        )

    for ch in text[pos:]:
        if ch == "\n":
            lines.append([])
        elif ch == "\r" or ord(ch) < 32 or ch in ("\ufe0e", "\ufe0f", "\u200d"):
            continue
        else:
            lines[-1].append((ch, style))
            if unicodedata.east_asian_width(ch) in ("W", "F"):
                lines[-1].append(("", style))

    while lines and not lines[-1]:
        lines.pop()
    return lines or [[]]


def _load_font(paths: list[str], size: int) -> ImageFont.FreeTypeFont:
    for p in paths:
        if os.path.exists(p):
            return ImageFont.truetype(p, size=size)
    raise FileNotFoundError(f"No font found in {paths}")


def _fnv1a64_hex(s: str) -> str:
    h = 0xCBF29CE484222325
    for b in s.encode("utf-8"):
        h ^= b
        h = (h * 0x0100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def draw_vector_glyph(
    draw: ImageDraw.ImageDraw,
    ch: str,
    x: int,
    y: int,
    w: int,
    h: int,
    fg: RGB,
) -> bool:
    cx = x + w / 2.0
    cy = y + h / 2.0
    code = ord(ch)

    frac_blocks = {
        "▏": 1 / 8,
        "▎": 2 / 8,
        "▍": 3 / 8,
        "▌": 4 / 8,
        "▋": 5 / 8,
        "▊": 6 / 8,
        "▉": 7 / 8,
        "█": 8 / 8,
    }
    if ch in frac_blocks:
        bw = max(1, round(w * frac_blocks[ch]))
        top = y + round(h * 0.24)
        bot = y + round(h * 0.76)
        draw.rectangle([x, top, x + bw - 1, bot], fill=fg)
        return True

    lower_blocks = {
        "▁": 1 / 7,
        "▂": 2 / 7,
        "▃": 3 / 7,
        "▄": 4 / 7,
        "▅": 5 / 7,
        "▆": 6 / 7,
        "▇": 7 / 7,
    }
    if ch in lower_blocks:
        bot = y + round(h * 0.80)
        max_h = round(h * 0.62)
        bh = max(2, round(max_h * lower_blocks[ch]))
        pad = max(1, w // 6)
        draw.rectangle([x + pad, bot - bh, x + w - pad - 1, bot], fill=fg)
        return True

    if ch in ("▰", "▱"):
        top = y + h * 0.27
        bot = y + h * 0.73
        slant = w * 0.22
        pts = [
            (x + slant + 1, top),
            (x + w - 1, top),
            (x + w - slant - 1, bot),
            (x + 1, bot),
        ]
        if ch == "▰":
            draw.polygon(pts, fill=fg)
        else:
            draw.polygon(pts, outline=fg, fill=None)
        return True

    if 0x2800 <= code <= 0x28FF:
        pattern = code - 0x2800
        dot_positions = [
            (0x01, 0, 0),
            (0x02, 0, 1),
            (0x04, 0, 2),
            (0x08, 1, 0),
            (0x10, 1, 1),
            (0x20, 1, 2),
            (0x40, 0, 3),
            (0x80, 1, 3),
        ]
        gx0 = x + w * 0.28
        gx1 = x + w * 0.72
        gy0 = y + h * 0.20
        gy_step = (h * 0.58) / 3.0
        r = max(1.25, min(w, h) * 0.11)
        for bit, col, row in dot_positions:
            if pattern & bit:
                px = gx0 if col == 0 else gx1
                py = gy0 + row * gy_step
                draw.ellipse([px - r, py - r, px + r, py + r], fill=fg)
        return True

    if ch in ("◐", "◓", "◑", "◒", "◔", "◕"):
        r = min(w, h) * 0.39
        bbox = [cx - r, cy - r, cx + r, cy + r]
        angles = {
            "◐": (90, 270),
            "◓": (180, 360),
            "◑": (270, 90),
            "◒": (0, 180),
            "◔": (270, 360),
            "◕": (0, 270),
        }
        start, end = angles[ch]
        draw.ellipse(bbox, outline=fg, width=1)
        draw.pieslice(bbox, start=start, end=end, fill=fg)
        return True

    if ch == "⋮":
        r = max(1.3, min(w, h) * 0.09)
        for dy in (-h * 0.24, 0.0, h * 0.24):
            draw.ellipse([cx - r, cy + dy - r, cx + r, cy + dy + r], fill=fg)
        return True

    if ch == "▪":
        r = min(w, h) * 0.24
        draw.rectangle([cx - r, cy - r, cx + r, cy + r], fill=fg)
        return True

    if ch == "◎":
        ro = min(w, h) * 0.38
        ri = min(w, h) * 0.16
        draw.ellipse([cx - ro, cy - ro, cx + ro, cy + ro], outline=fg, width=1)
        draw.ellipse([cx - ri, cy - ri, cx + ri, cy + ri], fill=fg)
        return True

    if ch == "●":
        r = min(w, h) * 0.33
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], fill=fg)
        return True

    if ch == "○":
        r = min(w, h) * 0.33
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=fg, width=2)
        return True

    if ch == "∙":
        r = max(1.5, min(w, h) * 0.16)
        draw.ellipse([cx - r, cy - r, cx + r, cy + r], fill=fg)
        return True

    if ch == "◆":
        r = min(w, h) * 0.33
        draw.polygon([(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)], fill=fg)
        return True

    if ch == "│":
        mx = round(cx)
        draw.line([(mx, y + 1), (mx, y + h - 2)], fill=fg, width=1)
        return True

    if ch == "\ue0b6":
        draw.pieslice([x, y, x + 2 * w, y + h - 1], start=90, end=270, fill=fg)
        return True
    if ch == "\ue0b4":
        draw.pieslice([x - w, y, x + w - 1, y + h - 1], start=270, end=90, fill=fg)
        return True
    if ch == "\ue0b0":
        draw.polygon([(x, y), (x + w, cy), (x, y + h - 1)], fill=fg)
        return True
    if ch == "\ue0b2":
        draw.polygon([(x + w, y), (x, cy), (x + w, y + h - 1)], fill=fg)
        return True

    if ch == "↓":
        draw.line([(cx, y + h * 0.22), (cx, y + h * 0.74)], fill=fg, width=2)
        draw.polygon(
            [(cx, y + h * 0.80), (cx - 3.8, y + h * 0.54), (cx + 3.8, y + h * 0.54)],
            fill=fg,
        )
        return True

    if ch == "↑":
        draw.line([(cx, y + h * 0.26), (cx, y + h * 0.78)], fill=fg, width=2)
        draw.polygon(
            [(cx, y + h * 0.20), (cx - 3.8, y + h * 0.46), (cx + 3.8, y + h * 0.46)],
            fill=fg,
        )
        return True

    if ch == "✓":
        pts = [
            (x + w * 0.14, y + h * 0.55),
            (x + w * 0.40, y + h * 0.76),
            (x + w * 0.88, y + h * 0.26),
        ]
        draw.line(pts, fill=fg, width=2, joint="curve")
        return True

    if ch == "⎇":
        lx = x + w * 0.30
        rx = x + w * 0.72
        draw.line([(lx, y + h * 0.26), (lx, y + h * 0.74)], fill=fg, width=2)
        draw.line([(lx, y + h * 0.58), (rx, y + h * 0.34)], fill=fg, width=2)
        for px, py in ((lx, y + h * 0.25), (lx, y + h * 0.75), (rx, y + h * 0.32)):
            draw.ellipse([px - 2.1, py - 2.1, px + 2.1, py + 2.1], fill=fg)
        return True

    if ch == "⚡":
        pts = [
            (x + w * 0.62, y + h * 0.16),
            (x + w * 0.20, y + h * 0.54),
            (x + w * 0.52, y + h * 0.54),
            (x + w * 0.36, y + h * 0.85),
            (x + w * 0.82, y + h * 0.46),
            (x + w * 0.50, y + h * 0.46),
        ]
        draw.polygon(pts, fill=fg)
        return True

    if ch == "❯":
        pts = [
            (x + w * 0.22, y + h * 0.24),
            (x + w * 0.76, y + h * 0.50),
            (x + w * 0.22, y + h * 0.76),
        ]
        draw.line(pts, fill=fg, width=2, joint="curve")
        return True

    if ch == "↳":
        draw.line(
            [
                (x + w * 0.22, y + h * 0.22),
                (x + w * 0.22, y + h * 0.62),
                (x + w * 0.78, y + h * 0.62),
            ],
            fill=fg,
            width=2,
        )
        draw.polygon(
            [
                (x + w * 0.85, y + h * 0.62),
                (x + w * 0.62, y + h * 0.46),
                (x + w * 0.62, y + h * 0.78),
            ],
            fill=fg,
        )
        return True

    if ch == "→":
        draw.line([(x + w * 0.15, cy), (x + w * 0.78, cy)], fill=fg, width=2)
        draw.polygon(
            [(x + w * 0.88, cy), (x + w * 0.62, cy - 3.6), (x + w * 0.62, cy + 3.6)],
            fill=fg,
        )
        return True

    return False


# ---------------------------------------------------------------------------
# Terminal Scrollback & Session Timeline
# ---------------------------------------------------------------------------

# A styled text span: (text, color_key_or_rgb, bold, italic, bg_rgb_or_none)
Span = tuple[str, str | RGB, bool, bool, RGB | None]


@dataclass
class TerminalEvent:
    time_s: float
    spans: list[Span]


def _s(
    text: str,
    color: str | RGB = "fg",
    *,
    bold: bool = False,
    italic: bool = False,
    bg: RGB | None = None,
) -> Span:
    return (text, color, bold, italic, bg)


PROMPT_1 = "Add cache hit telemetry to render.rs and run cargo test"
PROMPT_2 = "/model carbon"
PROMPT_3 = "/model orchestrator"


def _typed_prefix(text: str, elapsed_s: float, duration_s: float) -> str:
    if elapsed_s <= 0.0:
        return ""
    if elapsed_s >= duration_s:
        return text
    # Natural slightly-curved typing progress with tiny micro-pauses on spaces.
    len(text)
    weights = [1.45 if ch == " " else (1.2 if ch in ".,/-" else 1.0) for ch in text]
    total_w = sum(weights)
    target = (elapsed_s / duration_s) * total_w
    acc = 0.0
    count = 0
    for w in weights:
        if acc + w * 0.55 <= target:
            acc += w
            count += 1
        else:
            break
    return text[:count]


def build_session_events() -> list[TerminalEvent]:
    """Chronological terminal scrollback lines for the live `agy` session."""
    events: list[TerminalEvent] = [
        # Already on screen at t=0.0s — authentic agy CLI launch header
        TerminalEvent(
            0.00,
            [
                _s("◆ ", "accent", bold=True),
                _s("Antigravity CLI ", "fg", bold=True),
                _s("v1.4.5", "dim"),
                _s("  ·  ", "dim"),
                _s("~/agy-toolbar ", "cyan"),
                _s("(main)", "green"),
                _s("  ·  ", "dim"),
                _s("Gemini Neon (Medium)", "accent"),
            ],
        ),
        TerminalEvent(
            0.00,
            [
                _s("  Status bar: ", "dim"),
                _s("agy-toolbar v0.1.0", "fg"),
                _s("  ·  live theme & telemetry hook active", "dim"),
            ],
        ),
        TerminalEvent(0.00, [_s("")]),
        # Beat 1: User submits prompt at t=2.55s
        TerminalEvent(
            2.55,
            [
                _s("❯ ", "accent", bold=True),
                _s(PROMPT_1, "fg", bold=True),
            ],
        ),
        TerminalEvent(2.75, [_s("")]),
        TerminalEvent(
            2.90,
            [
                _s("● ", "accent"),
                _s("Read ", "fg", bold=True),
                _s("src/render.rs", "cyan"),
                _s("  (412 lines)", "dim"),
            ],
        ),
        # Beat 2: Tool calls + subagents (tokyo-night)
        TerminalEvent(
            4.10,
            [
                _s("● ", "accent"),
                _s("Read ", "fg", bold=True),
                _s("src/state.rs", "cyan"),
                _s("  (422 lines)", "dim"),
            ],
        ),
        TerminalEvent(
            4.65,
            [
                _s("  ├─ ", "dim"),
                _s("↳ explorer  ", "magenta", bold=True),
                _s("Inspecting render.rs segment order & width budget...", "dim"),
            ],
        ),
        TerminalEvent(
            5.25,
            [
                _s("  └─ ", "dim"),
                _s("↳ reviewer  ", "blue", bold=True),
                _s("Checking cache_read_input_tokens / cache_creation ratio...", "dim"),
            ],
        ),
        TerminalEvent(
            6.15,
            [
                _s("  ", "dim"),
                _s("Found ", "fg"),
                _s("CurrentUsage.cache_read_input_tokens", "yellow"),
                _s(" in ", "fg"),
                _s("src/payload.rs", "cyan"),
                _s(" — adding cache-hit badge to line 1.", "fg"),
            ],
        ),
        TerminalEvent(6.45, [_s("")]),
        # Beat 3: Streaming diff (catppuccin-mocha)
        TerminalEvent(
            7.25,
            [
                _s("● ", "yellow"),
                _s("Edit ", "fg", bold=True),
                _s("src/render.rs", "cyan"),
                _s("  (+9 -2)", "green"),
            ],
        ),
        TerminalEvent(
            7.55,
            [
                _s(
                    "  @@ -748,6 +748,13 @@ fn format_cache_hit(c: &ContextWindow, ctx: &RenderCtx)",
                    "cyan",
                )
            ],
        ),
        TerminalEvent(
            7.80,
            [
                _s(
                    "  748   fn format_cache_hit(c: &ContextWindow, ctx: &RenderCtx) -> Option<String> {",
                    "dim",
                )
            ],
        ),
        TerminalEvent(
            8.05,
            [
                _s(
                    "  749 -     let read = c.current_usage.as_ref()?.cache_read_input_tokens?;",
                    "red",
                    bg=(62, 24, 34),
                )
            ],
        ),
        TerminalEvent(
            8.30,
            [
                _s(
                    "  750 -     let total = c.total_input_tokens.unwrap_or(0).max(1);",
                    "red",
                    bg=(62, 24, 34),
                )
            ],
        ),
        TerminalEvent(
            8.55,
            [
                _s(
                    "  749 +     let cur = c.current_usage.as_ref()?;",
                    "green",
                    bg=(22, 52, 34),
                )
            ],
        ),
        TerminalEvent(
            8.80,
            [
                _s(
                    "  750 +     let read = cur.cache_read_input_tokens.unwrap_or(0);",
                    "green",
                    bg=(22, 52, 34),
                )
            ],
        ),
        TerminalEvent(
            9.05,
            [
                _s(
                    "  751 +     let creation = cur.cache_creation_input_tokens.unwrap_or(0);",
                    "green",
                    bg=(22, 52, 34),
                )
            ],
        ),
        TerminalEvent(
            9.30,
            [
                _s(
                    "  752 +     let denom = read + creation + cur.input_tokens.unwrap_or(0);",
                    "green",
                    bg=(22, 52, 34),
                )
            ],
        ),
        TerminalEvent(
            9.55,
            [
                _s(
                    "  753 +     let pct = (read as f64 / denom.max(1) as f64) * 100.0;",
                    "green",
                    bg=(22, 52, 34),
                )
            ],
        ),
        TerminalEvent(
            9.80,
            [
                _s(
                    '  754 +     Some(format!("{}cache {pct:.0}%", ctx.icon("cache")))',
                    "green",
                    bg=(22, 52, 34),
                )
            ],
        ),
        TerminalEvent(10.05, [_s("")]),
        # Beat 4: Urgent ASK confirmation (dracula)
        TerminalEvent(
            10.60,
            [
                _s(
                    "  ┌─ Tool Confirmation ──────────────────────────────────────────────────┐",
                    "yellow",
                )
            ],
        ),
        TerminalEvent(
            10.60,
            [
                _s("  │ ", "yellow"),
                _s("? ", "yellow", bold=True),
                _s("Run shell command: ", "fg", bold=True),
                _s("cargo test --lib", "cyan", bold=True),
                _s("                                ", "fg"),
                _s("│", "yellow"),
            ],
        ),
        TerminalEvent(
            10.60,
            [
                _s("  │   ", "yellow"),
                _s("Allow execution in ~/agy-toolbar? ", "dim"),
                _s("[Y/n]", "yellow", bold=True),
                _s("                            ", "dim"),
                _s("│", "yellow"),
            ],
        ),
        TerminalEvent(
            10.60,
            [
                _s(
                    "  └──────────────────────────────────────────────────────────────────────┘",
                    "yellow",
                )
            ],
        ),
        TerminalEvent(
            12.60,
            [
                _s("  ✓ ", "green", bold=True),
                _s("Approved ", "green"),
                _s("cargo test --lib", "dim"),
            ],
        ),
        TerminalEvent(12.80, [_s("")]),
        # Beat 5: cargo test streaming (nord -> gruvbox)
        TerminalEvent(
            13.45,
            [
                _s("● ", "accent"),
                _s("Run ", "fg", bold=True),
                _s("cargo test --lib", "cyan"),
            ],
        ),
        TerminalEvent(
            13.85,
            [
                _s(
                    "     Compiling agy-toolbar v0.1.0 (/home/developer/agy-toolbar)",
                    "dim",
                )
            ],
        ),
        TerminalEvent(
            14.20,
            [
                _s(
                    "      Finished `test` profile [unoptimized + debuginfo] target(s) in 0.84s",
                    "dim",
                )
            ],
        ),
        TerminalEvent(
            14.45,
            [_s("  running 48 tests", "fg")],
        ),
        TerminalEvent(
            14.70,
            [
                _s(
                    "  test render::tests::format_cache_hit_includes_creation ... ",
                    "dim",
                ),
                _s("ok", "green", bold=True),
            ],
        ),
        TerminalEvent(
            14.95,
            [
                _s("  test render::tests::chameleon_palette_follows_model ... ", "dim"),
                _s("ok", "green", bold=True),
            ],
        ),
        TerminalEvent(
            15.30,
            [
                _s(
                    "  test state::tests::compaction_flash_triggers_on_10k_drop ... ",
                    "dim",
                ),
                _s("ok", "green", bold=True),
            ],
        ),
        TerminalEvent(
            15.65,
            [
                _s("  test state::tests::turn_timer_tracks_duration ... ", "dim"),
                _s("ok", "green", bold=True),
            ],
        ),
        TerminalEvent(
            16.05,
            [
                _s("  test result: ", "fg"),
                _s("ok", "green", bold=True),
                _s(
                    ". 48 passed; 0 failed; 0 ignored; 0 measured; finished in 0.14s",
                    "fg",
                ),
            ],
        ),
        TerminalEvent(16.40, [_s("")]),
        # Beat 6: Turn complete + compaction + real delta flashes (cyberpunk)
        TerminalEvent(
            17.20,
            [
                _s("✓ ", "green", bold=True),
                _s("Added cache hit telemetry to ", "fg"),
                _s("src/render.rs", "cyan"),
                _s(" — all ", "fg"),
                _s("48 tests passed", "green", bold=True),
                _s(" in 4.2s.", "dim"),
            ],
        ),
        TerminalEvent(
            17.55,
            [
                _s("  ⚡ ", "accent", bold=True),
                _s("Context compacted: ", "fg"),
                _s("872k", "red"),
                _s(" → ", "dim"),
                _s("148k tokens", "green", bold=True),
                _s("  (-725k · 14.1% used)", "dim"),
            ],
        ),
        TerminalEvent(
            18.00,
            [
                _s("  ✓ ", "green"),
                _s("Subagents finished: ", "dim"),
                _s("explorer", "magenta"),
                _s(", ", "dim"),
                _s("reviewer", "blue"),
                _s("  (+$0.04 turn)", "yellow"),
            ],
        ),
        TerminalEvent(18.40, [_s("")]),
        # Beat 7: Chameleon model switching
        TerminalEvent(
            21.65,
            [
                _s("❯ ", "accent", bold=True),
                _s(PROMPT_2, "fg", bold=True),
            ],
        ),
        TerminalEvent(
            21.80,
            [
                _s("  ◆ ", "yellow", bold=True),
                _s("Switched model → ", "fg"),
                _s("Gemini Carbon (High)", "yellow", bold=True),
                _s("  (chameleon palette adapted)", "dim"),
            ],
        ),
        TerminalEvent(22.10, [_s("")]),
        TerminalEvent(
            23.00,
            [
                _s("❯ ", "accent", bold=True),
                _s(PROMPT_3, "fg", bold=True),
            ],
        ),
        TerminalEvent(
            23.15,
            [
                _s("  ◆ ", "yellow", bold=True),
                _s("Switched model → ", "fg"),
                _s("Gemini Orchestrator", "yellow", bold=True),
                _s("  (chameleon palette adapted)", "dim"),
            ],
        ),
    ]
    return events


# ---------------------------------------------------------------------------
# Theme Schedule & Toolbar State
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class ThemeSwitch:
    time_s: float
    visual_key: str
    cli_args: tuple[str, ...]
    chip_label: str
    toast_badge: str
    toast_title: str
    toast_cmd: str


THEME_SWITCHES: list[ThemeSwitch] = [
    ThemeSwitch(
        time_s=0.0,
        visual_key="antigravity",
        cli_args=(
            "--theme",
            "antigravity",
            "--style",
            "minimal",
            "--bar",
            "blocks",
            "--icons",
            "none",
            "--anim",
            "full",
        ),
        chip_label="antigravity · minimal",
        toast_badge="",
        toast_title="",
        toast_cmd="",
    ),
    ThemeSwitch(
        time_s=3.8,
        visual_key="tokyo-night",
        cli_args=(
            "--theme",
            "tokyo-night",
            "--style",
            "capsules",
            "--bar",
            "smooth",
            "--icons",
            "unicode",
            "--anim",
            "full",
            "--spinner",
            "orbit",
        ),
        chip_label="tokyo-night · capsules",
        toast_badge="THEME",
        toast_title="tokyo-night · capsules · smooth",
        toast_cmd="$ agy-toolbar --set theme=tokyo-night style=capsules",
    ),
    ThemeSwitch(
        time_s=7.1,
        visual_key="catppuccin-mocha",
        cli_args=(
            "--theme",
            "catppuccin-mocha",
            "--style",
            "minimal",
            "--bar",
            "parallelogram",
            "--icons",
            "unicode",
            "--anim",
            "full",
            "--spinner",
            "braille",
        ),
        chip_label="catppuccin-mocha · parallelogram",
        toast_badge="THEME",
        toast_title="catppuccin-mocha · minimal · parallelogram",
        toast_cmd="$ agy-toolbar --set theme=catppuccin-mocha bar=parallelogram",
    ),
    ThemeSwitch(
        time_s=10.4,
        visual_key="dracula",
        cli_args=(
            "--theme",
            "dracula",
            "--style",
            "capsules",
            "--bar",
            "blocks",
            "--icons",
            "none",
            "--anim",
            "full",
        ),
        chip_label="dracula · capsules",
        toast_badge="THEME",
        toast_title="dracula · capsules · blocks",
        toast_cmd="$ agy-toolbar --set theme=dracula style=capsules",
    ),
    ThemeSwitch(
        time_s=13.5,
        visual_key="nord",
        cli_args=(
            "--theme",
            "nord",
            "--style",
            "minimal",
            "--bar",
            "smooth",
            "--icons",
            "unicode",
            "--anim",
            "full",
            "--spinner",
            "wave",
        ),
        chip_label="nord · wave",
        toast_badge="THEME",
        toast_title="nord · minimal · wave spinner",
        toast_cmd="$ agy-toolbar --set theme=nord spinner=wave",
    ),
    ThemeSwitch(
        time_s=15.2,
        visual_key="gruvbox",
        cli_args=(
            "--theme",
            "gruvbox",
            "--style",
            "capsules",
            "--bar",
            "dots",
            "--icons",
            "none",
            "--anim",
            "full",
            "--spinner",
            "pulse",
        ),
        chip_label="gruvbox · dots",
        toast_badge="THEME",
        toast_title="gruvbox · capsules · dots",
        toast_cmd="$ agy-toolbar --set theme=gruvbox bar=dots",
    ),
    ThemeSwitch(
        time_s=17.0,
        visual_key="cyberpunk",
        cli_args=(
            "--theme",
            "cyberpunk",
            "--style",
            "capsules",
            "--bar",
            "smooth",
            "--icons",
            "unicode",
            "--anim",
            "full",
        ),
        chip_label="cyberpunk · capsules",
        toast_badge="THEME",
        toast_title="cyberpunk · capsules · live flashes",
        toast_cmd="$ agy-toolbar --set theme=cyberpunk style=capsules",
    ),
    ThemeSwitch(
        time_s=20.6,
        visual_key="chameleon-neon",
        cli_args=(
            "--theme",
            "chameleon",
            "--style",
            "minimal",
            "--bar",
            "smooth",
            "--icons",
            "unicode",
            "--anim",
            "full",
        ),
        chip_label="chameleon · auto",
        toast_badge="CHAMELEON",
        toast_title="chameleon · adapts to active model",
        toast_cmd="$ agy-toolbar --set theme=chameleon",
    ),
    ThemeSwitch(
        time_s=21.8,
        visual_key="chameleon-carbon",
        cli_args=(
            "--theme",
            "chameleon",
            "--style",
            "minimal",
            "--bar",
            "smooth",
            "--icons",
            "unicode",
            "--anim",
            "full",
        ),
        chip_label="chameleon · Carbon",
        toast_badge="CHAMELEON",
        toast_title="chameleon · Gemini Carbon (High)",
        toast_cmd="/model carbon",
    ),
    ThemeSwitch(
        time_s=23.1,
        visual_key="chameleon-orchestrator",
        cli_args=(
            "--theme",
            "chameleon",
            "--style",
            "minimal",
            "--bar",
            "smooth",
            "--icons",
            "unicode",
            "--anim",
            "full",
        ),
        chip_label="chameleon · Orchestrator",
        toast_badge="CHAMELEON",
        toast_title="chameleon · Gemini Orchestrator",
        toast_cmd="/model orchestrator",
    ),
    ThemeSwitch(
        time_s=24.6,
        visual_key="antigravity",
        cli_args=(
            "--theme",
            "antigravity",
            "--style",
            "capsules",
            "--bar",
            "smooth",
            "--icons",
            "unicode",
            "--anim",
            "full",
        ),
        chip_label="antigravity · capsules",
        toast_badge="",
        toast_title="",
        toast_cmd="",
    ),
]


def _build_payload(
    *,
    fake_repo: str,
    model_id: str,
    model_name: str,
    effort: str,
    agent_state: str,
    used_pct: float,
    cost_usd: float,
    subagent_usd: float,
    cache_pct: int,
    quota_frac: float,
    subagents: list[dict],
    tool_confirm: bool = False,
    session_id: str = "x-demo-live-01",
) -> dict:
    ctx_size = 1_048_576
    total_in = round((used_pct / 100.0) * ctx_size)
    out_tok = max(4_200, int(total_in * 0.04))
    # Construct current_usage so format_cache_hit() computes exact cache_pct.
    cur_read = cache_pct * 1000
    cur_input = max(0, (100 - cache_pct) * 1000)
    return {
        "cwd": fake_repo,
        "session_id": session_id,
        "conversation_id": session_id,
        "conversation_title": "Add cache hit telemetry",
        "model": {
            "id": model_id,
            "display_name": model_name,
            "effort": effort,
        },
        "workspace": {
            "current_dir": fake_repo,
            "project_dir": fake_repo,
        },
        "version": "1.4.5",
        "context_window": {
            "total_input_tokens": total_in,
            "total_output_tokens": out_tok,
            "context_window_size": ctx_size,
            "used_percentage": round(used_pct, 1),
            "remaining_percentage": round(100.0 - used_pct, 1),
            "current_usage": {
                "input_tokens": cur_input,
                "output_tokens": 1200,
                "cache_creation_input_tokens": 0,
                "cache_read_input_tokens": cur_read,
            },
        },
        "exceeds_200k_tokens": total_in > 200_000,
        "product": "antigravity",
        "quota": {
            "gemini-weekly": {
                "remaining_fraction": quota_frac,
                "reset_in_seconds": 432_000,
            }
        },
        "agent_state": agent_state,
        "vcs": {"type": "git"},
        "cycle_mode": "plan",
        "sandbox": {"enabled": False},
        "subagents": subagents,
        "artifact_count": 2,
        "plan_tier": "Pro",
        "task_count": 1,
        "terminal_width": 138,
        "tool_confirmation_pending": tool_confirm,
        "cost": {
            "total_usd": round(cost_usd, 2),
            "subagent_usd": round(subagent_usd, 2),
            "estimated": False,
        },
    }


def _lerp_f(a: float, b: float, t: float) -> float:
    t = max(0.0, min(1.0, t))
    return a + (b - a) * t


def _state_at_time(t: float, fake_repo: str) -> tuple[dict, bool]:
    """Return (payload_dict, use_flash_state) for timestamp t in seconds."""
    running_2 = [
        {"name": "explorer", "role": "Explorer", "status": "running"},
        {"name": "reviewer", "role": "Reviewer", "status": "running"},
    ]
    done_2 = [
        {"name": "explorer", "role": "Explorer", "status": "completed"},
        {"name": "reviewer", "role": "Reviewer", "status": "completed"},
    ]

    # Beat 1 (0.0 - 3.5s)
    if t < 3.5:
        if t < 2.65:
            return (
                _build_payload(
                    fake_repo=fake_repo,
                    model_id="gemini-4-neon-medium",
                    model_name="Gemini Neon (Medium)",
                    effort="medium",
                    agent_state="idle",
                    used_pct=18.4,
                    cost_usd=0.14,
                    subagent_usd=0.0,
                    cache_pct=68,
                    quota_frac=0.88,
                    subagents=[],
                ),
                False,
            )
        p = (t - 2.65) / 0.85
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-neon-medium",
                model_name="Gemini Neon (Medium)",
                effort="medium",
                agent_state="working",
                used_pct=round(_lerp_f(19.5, 24.5, p), 1),
                cost_usd=round(_lerp_f(0.15, 0.17, p), 2),
                subagent_usd=0.02,
                cache_pct=70,
                quota_frac=0.88,
                subagents=running_2,
            ),
            False,
        )

    # Beat 2 (3.5 - 6.8s)
    if t < 6.8:
        p = (t - 3.5) / 3.3
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-neon-medium",
                model_name="Gemini Neon (Medium)",
                effort="medium",
                agent_state="working",
                used_pct=round(_lerp_f(26.0, 46.0, p), 1),
                cost_usd=round(_lerp_f(0.18, 0.24, p), 2),
                subagent_usd=0.04,
                cache_pct=74,
                quota_frac=0.86,
                subagents=running_2,
            ),
            False,
        )

    # Beat 3 (6.8 - 10.2s) — crosses 60% into yellow bar!
    if t < 10.2:
        p = (t - 6.8) / 3.4
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-neon-medium",
                model_name="Gemini Neon (Medium)",
                effort="medium",
                agent_state="tool_use",
                used_pct=round(_lerp_f(48.0, 63.8, p), 1),
                cost_usd=round(_lerp_f(0.25, 0.30, p), 2),
                subagent_usd=0.06,
                cache_pct=77,
                quota_frac=0.85,
                subagents=running_2,
            ),
            False,
        )

    # Beat 4 (10.2 - 13.4s) — ASK blinking confirmation!
    if t < 13.4:
        confirm = 10.6 <= t < 12.65
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-neon-medium",
                model_name="Gemini Neon (Medium)",
                effort="medium",
                agent_state="tool_use",
                used_pct=66.5 if t < 12.65 else 69.2,
                cost_usd=0.32,
                subagent_usd=0.06,
                cache_pct=78,
                quota_frac=0.85,
                subagents=running_2,
                tool_confirm=confirm,
            ),
            False,
        )

    # Beat 5 (13.4 - 16.8s) — crosses 80% into red bar + `!` warning!
    if t < 16.8:
        p = (t - 13.4) / 3.4
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-neon-medium",
                model_name="Gemini Neon (Medium)",
                effort="medium",
                agent_state="tool_use" if t < 15.8 else "working",
                used_pct=round(_lerp_f(72.0, 83.4, p), 1),
                cost_usd=round(_lerp_f(0.34, 0.38, p), 2),
                subagent_usd=0.08,
                cache_pct=81,
                quota_frac=0.84,
                subagents=running_2,
            ),
            False,
        )

    # Beat 6 (16.8 - 20.5s) — Compaction + Real Delta Flashes!
    if t < 20.5:
        if t < 17.2:
            return (
                _build_payload(
                    fake_repo=fake_repo,
                    model_id="gemini-4-neon-medium",
                    model_name="Gemini Neon (Medium)",
                    effort="medium",
                    agent_state="working",
                    used_pct=83.2,
                    cost_usd=0.38,
                    subagent_usd=0.08,
                    cache_pct=81,
                    quota_frac=0.84,
                    subagents=running_2,
                ),
                False,
            )
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-neon-medium",
                model_name="Gemini Neon (Medium)",
                effort="medium",
                agent_state="idle",
                used_pct=14.1,
                cost_usd=0.42,
                subagent_usd=0.08,
                cache_pct=84,
                quota_frac=0.84,
                subagents=done_2,
                session_id="x-demo-flash-01",
            ),
            True,
        )

    # Beat 7 (20.5 - 24.5s) — Chameleon Model Switching
    if t < 21.8:
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-neon-medium",
                model_name="Gemini Neon (Medium)",
                effort="medium",
                agent_state="idle",
                used_pct=14.1,
                cost_usd=0.42,
                subagent_usd=0.08,
                cache_pct=84,
                quota_frac=0.84,
                subagents=done_2,
            ),
            False,
        )
    if t < 23.1:
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-carbon-high",
                model_name="Gemini Carbon (High)",
                effort="high",
                agent_state="working",
                used_pct=18.6,
                cost_usd=0.44,
                subagent_usd=0.08,
                cache_pct=82,
                quota_frac=0.83,
                subagents=done_2,
            ),
            False,
        )
    if t < 24.5:
        return (
            _build_payload(
                fake_repo=fake_repo,
                model_id="gemini-4-orchestrator",
                model_name="Gemini Orchestrator",
                effort="high",
                agent_state="working",
                used_pct=22.4,
                cost_usd=0.47,
                subagent_usd=0.08,
                cache_pct=83,
                quota_frac=0.83,
                subagents=done_2,
            ),
            False,
        )

    # Beat 8 (24.5 - 26.5s) — Clean return to antigravity idle
    return (
        _build_payload(
            fake_repo=fake_repo,
            model_id="gemini-4-neon-medium",
            model_name="Gemini Neon (Medium)",
            effort="medium",
            agent_state="idle",
            used_pct=22.4,
            cost_usd=0.47,
            subagent_usd=0.08,
            cache_pct=84,
            quota_frac=0.83,
            subagents=done_2,
        ),
        False,
    )


class ToolbarRunner:
    """Invokes the real `agy-toolbar` binary with caching and real state.rs flash support."""

    def __init__(self, tmp_root: Path) -> None:
        self.tmp_root = tmp_root
        self.fake_repo = tmp_root / "agy-toolbar"
        git_dir = self.fake_repo / ".git"
        git_dir.mkdir(parents=True, exist_ok=True)
        (git_dir / "HEAD").write_text("ref: refs/heads/main\n", encoding="utf-8")

        self.stateless_xdg = tmp_root / "xdg-stateless"
        self.stateless_xdg.mkdir(parents=True, exist_ok=True)
        self.flash_xdg = tmp_root / "xdg-flash"
        self.flash_xdg.mkdir(parents=True, exist_ok=True)

        self._cache: dict[tuple, list[list[tuple[str, AnsiStyle]]]] = {}
        self.invocations = 0

    def _exec(self, payload: dict, cli_args: tuple[str, ...], tick: int, xdg_dir: Path) -> str:
        env = os.environ.copy()
        env["COLORTERM"] = "truecolor"
        env["TERM"] = "xterm-256color"
        env["NO_COLOR"] = ""
        env["AGY_TOOLBAR_TICK"] = str(tick)
        env["XDG_RUNTIME_DIR"] = str(xdg_dir)
        proc = subprocess.run(
            [str(BIN_PATH), *cli_args],
            input=json.dumps(payload),
            text=True,
            capture_output=True,
            env=env,
            cwd=str(self.fake_repo),
            check=True,
        )
        self.invocations += 1
        return proc.stdout.rstrip("\n")

    def render_lines(
        self,
        payload: dict,
        cli_args: tuple[str, ...],
        tick: int,
        use_flash: bool,
    ) -> list[list[tuple[str, AnsiStyle]]]:
        # Quantize used_percentage to 1 decimal for cache stability
        cache_key = (
            cli_args,
            payload["model"]["id"],
            payload["agent_state"],
            payload["context_window"]["used_percentage"],
            payload["cost"]["total_usd"],
            payload["tool_confirmation_pending"],
            payload["context_window"]["current_usage"]["cache_read_input_tokens"],
            len(payload["subagents"]),
            tick % 16,
            use_flash,
        )
        if cache_key in self._cache:
            return self._cache[cache_key]

        if not use_flash:
            # Remove any stale snapshot so stateless frames don't trigger accidental flashes
            state_dir = self.stateless_xdg / "agy-toolbar"
            if state_dir.exists():
                for f in state_dir.glob("*.json"):
                    f.unlink(missing_ok=True)
            ansi = self._exec(payload, cli_args, tick, self.stateless_xdg)
        else:
            # Zero-sleep authentic state.rs delta flash:
            # 1) Seed snapshot with working, 872k tokens, $0.38, 0 completed subagents.
            sid = payload["session_id"]
            seed_dir = self.flash_xdg / "agy-toolbar"
            if seed_dir.exists():
                for f in seed_dir.glob("*.json"):
                    f.unlink(missing_ok=True)

            seed_payload = _build_payload(
                fake_repo=str(self.fake_repo),
                model_id=payload["model"]["id"],
                model_name=payload["model"]["display_name"],
                effort=payload["model"]["effort"],
                agent_state="working",
                used_pct=83.2,  # ~872k tokens
                cost_usd=0.38,
                subagent_usd=0.08,
                cache_pct=81,
                quota_frac=0.84,
                subagents=[
                    {"name": "explorer", "role": "Explorer", "status": "running"},
                    {"name": "reviewer", "role": "Reviewer", "status": "running"},
                ],
                session_id=sid,
            )
            self._exec(seed_payload, cli_args, tick, self.flash_xdg)

            # 2) Backdate turn_started_ms by 4200ms so real state.rs emits READY (4.2s).
            snap_path = seed_dir / f"{_fnv1a64_hex(sid)}.json"
            if snap_path.exists():
                snap = json.loads(snap_path.read_text(encoding="utf-8"))
                snap["turn_started_ms"] = int(snap["updated_ms"]) - 4200
                snap_path.write_text(json.dumps(snap), encoding="utf-8")

            # 3) Run binary with post-compaction idle payload -> genuine delta flashes!
            ansi = self._exec(payload, cli_args, tick, self.flash_xdg)

        parsed = parse_ansi_lines(ansi)
        self._cache[cache_key] = parsed
        return parsed


# ---------------------------------------------------------------------------
# Compositor
# ---------------------------------------------------------------------------


class VideoCompositor:
    def __init__(self) -> None:
        self.mono_reg = _load_font(FONT_MONO_REG, 17)
        self.mono_bold = _load_font(FONT_MONO_BOLD, 17)
        self.mono_italic = _load_font(FONT_MONO_ITALIC, 17)

        self.tb_reg = _load_font(FONT_MONO_REG, 18)
        self.tb_bold = _load_font(FONT_MONO_BOLD, 18)
        self.tb_italic = _load_font(FONT_MONO_ITALIC, 18)

        self.ui_reg = _load_font(FONT_SANS_REG, 14)
        self.ui_bold = _load_font(FONT_SANS_BOLD, 14)
        self.toast_title_font = _load_font(FONT_SANS_BOLD, 17)
        self.toast_cmd_font = _load_font(FONT_MONO_REG, 14)
        self.toast_badge_font = _load_font(FONT_SANS_BOLD, 11)

        # Precompute normalized 1/4-res radial & vertical gradient masks for fast backdrop rendering
        gw, gh = WIDTH // 4, HEIGHT // 4
        ys = np.linspace(0.0, 1.0, gh, dtype=np.float32)[:, None]
        xs = np.linspace(0.0, 1.0, gw, dtype=np.float32)[None, :]
        # Subtle top-right & bottom-center ambient glow
        r1 = np.exp(-(((xs - 0.78) ** 2) / 0.14 + ((ys - 0.18) ** 2) / 0.18))
        r2 = np.exp(-(((xs - 0.28) ** 2) / 0.20 + ((ys - 0.88) ** 2) / 0.16))
        self._glow_mask = np.clip(r1 * 0.22 + r2 * 0.16, 0.0, 0.35)[..., None]
        self._vgrad = ys[..., None]

        # Precompute terminal window drop shadow (RGBA)
        shadow = Image.new("RGBA", (WIDTH, HEIGHT), (0, 0, 0, 0))
        sdraw = ImageDraw.Draw(shadow)
        sdraw.rounded_rectangle([76, 68, 1844, 1030], radius=20, fill=(0, 0, 0, 175))
        self._window_shadow = shadow.filter(ImageFilter.GaussianBlur(radius=22))

        # Constant base terminal theme so ONLY the live agy-toolbar strip changes colors.
        self._base_theme = THEMES["antigravity"]
        self._backdrop = self._make_backdrop(self._base_theme)

    def _make_backdrop(self, theme: ThemeVisual) -> Image.Image:
        base_top = np.array(
            [
                max(4, int(theme.bg[0] * 0.45)),
                max(5, int(theme.bg[1] * 0.45)),
                max(8, int(theme.bg[2] * 0.55)),
            ],
            dtype=np.float32,
        )
        base_bot = np.array([5.0, 7.0, 12.0], dtype=np.float32)
        accent = np.array(theme.accent, dtype=np.float32)

        arr = base_top * (1.0 - self._vgrad) + base_bot * self._vgrad
        arr = arr * (1.0 - self._glow_mask) + accent * self._glow_mask
        arr_u8 = np.clip(arr, 0, 255).astype(np.uint8)
        small = Image.fromarray(arr_u8, mode="RGB")
        full = small.resize((WIDTH, HEIGHT), resample=Image.Resampling.BILINEAR)
        full.paste(self._window_shadow, (0, 0), self._window_shadow)
        return full

    def _resolve_color(self, c: str | RGB, theme: ThemeVisual) -> RGB:
        if isinstance(c, tuple):
            return c
        mapping: dict[str, RGB] = {
            "fg": theme.fg,
            "dim": theme.dim,
            "accent": theme.accent,
            "red": (243, 139, 168),
            "green": (166, 227, 161),
            "yellow": (249, 226, 175),
            "blue": (137, 180, 250),
            "magenta": (203, 166, 247),
            "cyan": (137, 220, 235),
        }
        return mapping.get(c, theme.fg)

    def _active_switch_and_toast(self, t_src: float, t_video: float) -> tuple[ThemeSwitch, float]:
        """Return (current_switch, toast_alpha) using real video time for toast fade."""
        idx = 0
        for i, sw in enumerate(THEME_SWITCHES):
            if t_src >= sw.time_s:
                idx = i
            else:
                break
        cur = THEME_SWITCHES[idx]

        sw_vid_start = _src_to_video_time(cur.time_s)
        sw_vid_end = (
            _src_to_video_time(THEME_SWITCHES[idx + 1].time_s)
            if idx + 1 < len(THEME_SWITCHES)
            else DURATION_S
        )
        seg_dur = max(0.0, sw_vid_end - sw_vid_start)
        dt = t_video - sw_vid_start

        # Toast visibility in real video seconds (2.2s: 0.2s in, 1.7s hold, 0.3s out,
        # capped to the segment duration so it never bleeds into the next switch).
        toast_dur = min(2.2, max(0.0, seg_dur - 0.12))
        fade_in = 0.20
        fade_out = 0.30
        toast_alpha = 0.0
        if cur.toast_title and toast_dur > fade_in + fade_out and 0.0 <= dt < toast_dur:
            if dt < fade_in:
                toast_alpha = _ease_out_cubic(dt / fade_in)
            elif dt < toast_dur - fade_out:
                toast_alpha = 1.0
            else:
                toast_alpha = max(0.0, (toast_dur - dt) / fade_out)

        return cur, toast_alpha

    def render_frame(
        self,
        frame_idx: int,
        events: list[TerminalEvent],
        runner: ToolbarRunner,
    ) -> Image.Image:
        t_video = frame_idx / FPS
        t = _video_to_src_time(t_video)
        theme = self._base_theme
        cur_sw, toast_alpha = self._active_switch_and_toast(t, t_video)

        # 1. Constant backdrop (already includes soft window shadow)
        img = self._backdrop.copy()
        draw = ImageDraw.Draw(img, "RGBA")

        # 2. Main terminal window (1760x960 at 80,60)
        wx0, wy0, wx1, wy1 = 80, 60, 1840, 1020
        hdr_h = 40
        draw.rounded_rectangle(
            [wx0, wy0, wx1, wy1],
            radius=16,
            fill=(*theme.bg, 255),
            outline=(*theme.border, 255),
            width=2,
        )
        # Header bar
        draw.rounded_rectangle(
            [wx0 + 1, wy0 + 1, wx1 - 1, wy0 + hdr_h],
            radius=15,
            fill=(*theme.header, 255),
        )
        draw.rectangle(
            [wx0 + 1, wy0 + hdr_h - 14, wx1 - 1, wy0 + hdr_h],
            fill=(*theme.header, 255),
        )
        draw.line(
            [(wx0 + 1, wy0 + hdr_h), (wx1 - 1, wy0 + hdr_h)],
            fill=(*theme.border, 255),
            width=1,
        )

        # Traffic lights
        dot_y = wy0 + hdr_h // 2
        for i, col in enumerate(((255, 95, 86), (255, 189, 46), (39, 201, 63))):
            dx = wx0 + 24 + i * 20
            draw.ellipse([dx - 6, dot_y - 6, dx + 6, dot_y + 6], fill=col)

        # Window title
        title_str = "agy — ~/agy-toolbar (main)"
        draw.text((wx0 + 96, wy0 + 11), title_str, font=self.ui_bold, fill=theme.fg)

        # Right persistent theme chip in header
        chip_txt = f"theme: {cur_sw.chip_label}"
        cb = draw.textbbox((0, 0), chip_txt, font=self.ui_bold)
        cw = cb[2] - cb[0] + 22
        cx1 = wx1 - 16
        cx0 = cx1 - cw
        cy0 = wy0 + 8
        cy1 = wy0 + hdr_h - 8
        draw.rounded_rectangle(
            [cx0, cy0, cx1, cy1],
            radius=12,
            fill=(*_lerp_rgb(theme.header, theme.accent, 0.18), 255),
            outline=(*_lerp_rgb(theme.border, theme.accent, 0.65), 255),
            width=1,
        )
        draw.text((cx0 + 11, cy0 + 3), chip_txt, font=self.ui_bold, fill=theme.accent)

        # 3. Terminal scrollback pane (y = 114 .. 846)
        pad_x = 30
        text_x = wx0 + pad_x
        pane_top = wy0 + hdr_h + 14
        cell_w = self.mono_reg.getlength("M")
        cell_wi = round(cell_w)
        cell_h = 25
        max_visible_rows = 28

        visible_events = [ev for ev in events if ev.time_s <= t]
        # Add live thinking spinner row during active work phases
        spin_chars = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"
        spin_ch = spin_chars[(frame_idx // 3) % len(spin_chars)]
        extra_rows: list[list[Span]] = []
        if 2.65 <= t < 3.90:
            extra_rows.append([_s(f"{spin_ch} ", "accent"), _s("Thinking...", "dim", italic=True)])
        elif 5.30 <= t < 7.15:
            extra_rows.append(
                [
                    _s(f"{spin_ch} ", "accent"),
                    _s("Synthesizing patch for src/render.rs...", "dim", italic=True),
                ]
            )
        elif 13.50 <= t < 16.05:
            extra_rows.append(
                [
                    _s(f"{spin_ch} ", "accent"),
                    _s("Running cargo test --lib...", "dim", italic=True),
                ]
            )
        elif 21.85 <= t < 22.90:
            extra_rows.append(
                [
                    _s(f"{spin_ch} ", "accent"),
                    _s("Warming Gemini Carbon (High) context...", "dim", italic=True),
                ]
            )
        elif 23.20 <= t < 24.45:
            extra_rows.append(
                [
                    _s(f"{spin_ch} ", "accent"),
                    _s("Gemini Orchestrator ready...", "dim", italic=True),
                ]
            )

        all_rows = [ev.spans for ev in visible_events] + extra_rows
        if len(all_rows) > max_visible_rows:
            all_rows = all_rows[-max_visible_rows:]

        for row_idx, spans in enumerate(all_rows):
            ry = pane_top + row_idx * cell_h
            cx = float(text_x)
            # Highlight full line background if first span has a diff bg
            if spans and spans[0][4] is not None:
                diff_bg = _lerp_rgb(theme.bg, spans[0][4], 0.72)
                draw.rectangle(
                    [text_x - 8, ry + 1, wx1 - pad_x + 8, ry + cell_h - 1],
                    fill=(*diff_bg, 255),
                )
            for span_text, col_spec, bold, italic, _ in spans:
                fg = self._resolve_color(col_spec, theme)
                font = self.mono_bold if bold else (self.mono_italic if italic else self.mono_reg)
                buf_start = 0
                i = 0
                n_ch = len(span_text)
                while i < n_ch:
                    ch = span_text[i]
                    if ord(ch) >= 128:
                        if i > buf_start:
                            chunk = span_text[buf_start:i]
                            draw.text((round(cx), ry + 3), chunk, font=font, fill=fg)
                            cx += len(chunk) * cell_w
                        if not draw_vector_glyph(draw, ch, round(cx), ry, cell_wi, cell_h, fg):
                            draw.text((round(cx), ry + 3), ch, font=font, fill=fg)
                        cx += cell_w
                        buf_start = i + 1
                    i += 1
                if buf_start < n_ch:
                    chunk = span_text[buf_start:]
                    draw.text((round(cx), ry + 3), chunk, font=font, fill=fg)
                    cx += len(chunk) * cell_w

        # 4. Pinned bottom chrome: divider -> prompt -> divider -> live agy-toolbar
        div1_y = 854
        draw.line([(wx0 + 20, div1_y), (wx1 - 20, div1_y)], fill=(*theme.border, 255), width=1)

        # Interactive prompt line (y = 865..895)
        prompt_y = 867
        draw_vector_glyph(draw, "❯", text_x, prompt_y, cell_wi, cell_h, theme.accent)
        cursor_on = (frame_idx // 14) % 2 == 0
        prompt_text = ""
        is_placeholder = False

        if 0.20 <= t < 2.55:
            prompt_text = _typed_prefix(PROMPT_1, t - 0.20, 2.15)
        elif 12.15 <= t < 12.60:
            prompt_text = "y"
        elif 20.95 <= t < 21.65:
            prompt_text = _typed_prefix(PROMPT_2, t - 20.95, 0.55)
        elif 22.30 <= t < 23.00:
            prompt_text = _typed_prefix(PROMPT_3, t - 22.30, 0.58)
        elif t < 0.20 or t >= 24.55:
            prompt_text = ""
        else:
            is_placeholder = True
            prompt_text = "Ask agy anything...  (/model, /theme, Ctrl+C to cancel)"

        px = round(text_x + cell_w * 2)
        if is_placeholder:
            draw.text((px, prompt_y + 3), prompt_text, font=self.mono_italic, fill=theme.dim)
        else:
            draw.text((px, prompt_y + 3), prompt_text, font=self.mono_reg, fill=theme.fg)
            if cursor_on:
                cx_cur = round(px + len(prompt_text) * cell_w) + 1
                draw.rectangle(
                    [cx_cur, prompt_y + 4, cx_cur + cell_wi - 1, prompt_y + cell_h - 4],
                    fill=(*theme.accent, 235),
                )

        div2_y = 902
        draw.line([(wx0 + 20, div2_y), (wx1 - 20, div2_y)], fill=(*theme.border, 255), width=1)

        # 5. Live 2-line `agy-toolbar` output from real binary!
        tb_box = [wx0 + 18, 912, wx1 - 18, 1004]
        tb_bg = _lerp_rgb(theme.bg, theme.header, 0.45)
        tb_border = _lerp_rgb(theme.border, theme.accent, 0.25)
        draw.rounded_rectangle(
            tb_box,
            radius=10,
            fill=(*tb_bg, 255),
            outline=(*tb_border, 255),
            width=1,
        )

        payload, use_flash = _state_at_time(t, str(runner.fake_repo))
        tick = frame_idx // 9  # 300ms per tick at 30fps
        tb_lines = runner.render_lines(payload, cur_sw.cli_args, tick, use_flash)
        blink_phase = (frame_idx // 8) % 2 == 1

        tb_cell_w = 11
        tb_cell_h = 30
        tb_x0 = wx0 + 36
        tb_y0 = 924

        for row_idx, line in enumerate(tb_lines[:2]):
            y = tb_y0 + row_idx * (tb_cell_h + 6)
            for col_idx, (ch, st) in enumerate(line[:150]):
                x = tb_x0 + col_idx * tb_cell_w
                fg = st.fg if st.fg is not None else theme.fg
                bg = st.bg if st.bg is not None else tb_bg
                if st.reverse:
                    fg, bg = bg, fg
                if st.dim:
                    fg = _lerp_rgb(tb_bg, fg, 0.55)
                if st.blink and blink_phase:
                    fg = _lerp_rgb(tb_bg, fg, 0.35)

                if bg != tb_bg:
                    draw.rectangle([x, y, x + tb_cell_w - 1, y + tb_cell_h - 1], fill=(*bg, 255))

                if not ch or ch == " ":
                    continue

                if not draw_vector_glyph(draw, ch, x, y, tb_cell_w, tb_cell_h, fg):
                    font = (
                        self.tb_bold if st.bold else (self.tb_italic if st.italic else self.tb_reg)
                    )
                    draw.text((x, y + 4), ch, font=font, fill=fg)

                if st.underline:
                    uy = y + tb_cell_h - 4
                    draw.line([(x, uy), (x + tb_cell_w - 1, uy)], fill=fg, width=1)

        # 6. Floating Theme-Switch Toast (center-right inside terminal scrollback)
        if toast_alpha > 0.01:
            slide_dx = round((1.0 - toast_alpha) * 34)
            toast_w = 596
            toast_h = 84
            pane_cy = (wy0 + hdr_h + div1_y) // 2  # 477
            tx1 = 1806 + slide_dx
            tx0 = tx1 - toast_w
            ty0 = pane_cy - toast_h // 2  # 435
            ty1 = ty0 + toast_h  # 519
            a_bg = round(244 * toast_alpha)
            a_fg = round(255 * toast_alpha)
            toast_fill = _lerp_rgb(theme.header, (10, 12, 20), 0.35)

            # Soft outer shadow so the modal stands out cleanly over scrollback
            draw.rounded_rectangle(
                [tx0 - 2, ty0 + 4, tx1 + 2, ty1 + 10],
                radius=15,
                fill=(0, 0, 0, round(135 * toast_alpha)),
            )
            # Subtle outer accent glow ring
            draw.rounded_rectangle(
                [tx0 - 1, ty0 - 1, tx1 + 1, ty1 + 1],
                radius=15,
                outline=(*theme.accent, round(80 * toast_alpha)),
                width=2,
            )
            draw.rounded_rectangle(
                [tx0, ty0, tx1, ty1],
                radius=14,
                fill=(*toast_fill, a_bg),
                outline=(*theme.accent, round(220 * toast_alpha)),
                width=1,
            )
            # Accent left bar
            draw.rounded_rectangle(
                [tx0 + 10, ty0 + 14, tx0 + 15, ty1 - 14],
                radius=3,
                fill=(*theme.accent, a_fg),
            )
            # Badge pill
            b_txt = cur_sw.toast_badge
            bb = draw.textbbox((0, 0), b_txt, font=self.toast_badge_font)
            bw = bb[2] - bb[0] + 16
            draw.rounded_rectangle(
                [tx0 + 28, ty0 + 17, tx0 + 28 + bw, ty0 + 38],
                radius=5,
                fill=(*_lerp_rgb(toast_fill, theme.accent, 0.25), a_bg),
            )
            draw.text(
                (tx0 + 36, ty0 + 21),
                b_txt,
                font=self.toast_badge_font,
                fill=(*theme.accent, a_fg),
            )
            draw.text(
                (tx0 + 38 + bw, ty0 + 16),
                cur_sw.toast_title,
                font=self.toast_title_font,
                fill=(*theme.fg, a_fg),
            )
            draw.text(
                (tx0 + 28, ty0 + 50),
                cur_sw.toast_cmd,
                font=self.toast_cmd_font,
                fill=(*theme.dim, a_fg),
            )

        return img


def main() -> None:
    if not BIN_PATH.exists():
        raise SystemExit(
            f"Release binary not found at {BIN_PATH}. Build with `cargo build --release` first."
        )

    events = build_session_events()
    compositor = VideoCompositor()

    ffmpeg_cmd = [
        "ffmpeg",
        "-y",
        "-f",
        "rawvideo",
        "-vcodec",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-s",
        f"{WIDTH}x{HEIGHT}",
        "-r",
        str(FPS),
        "-i",
        "-",
        "-c:v",
        "libx264",
        "-preset",
        "slow",
        "-crf",
        "17",
        "-pix_fmt",
        "yuv420p",
        "-movflags",
        "+faststart",
        "-profile:v",
        "high",
        "-level",
        "4.1",
        str(OUT_VIDEO),
    ]

    with tempfile.TemporaryDirectory(prefix="agy-x-video-") as tmpdir:
        runner = ToolbarRunner(Path(tmpdir))
        proc = subprocess.Popen(ffmpeg_cmd, stdin=subprocess.PIPE, stderr=subprocess.PIPE)
        assert proc.stdin is not None

        try:
            for frame_idx in range(TOTAL_FRAMES):
                img = compositor.render_frame(frame_idx, events, runner)
                proc.stdin.write(img.tobytes())
        finally:
            proc.stdin.close()

        stderr_bytes = proc.stderr.read() if proc.stderr else b""
        ret = proc.wait()
        if ret != 0:
            raise SystemExit(
                f"ffmpeg failed (exit {ret}):\n{stderr_bytes.decode('utf-8', 'replace')}"
            )

        size_mb = OUT_VIDEO.stat().st_size / (1024 * 1024)
        print(
            f"Rendered {OUT_VIDEO} ({TOTAL_FRAMES} frames, {DURATION_S:.1f}s, "
            f"{size_mb:.2f} MiB, {runner.invocations} real agy-toolbar calls)"
        )


if __name__ == "__main__":
    main()
