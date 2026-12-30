#!/usr/bin/env python3
"""Generate crisp animated terminal GIFs from real `agy-toolbar` ANSI output."""

from __future__ import annotations

import json
import os
import re
import subprocess
import tempfile
import time
import unicodedata
from dataclasses import dataclass
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

REPO_ROOT = Path(__file__).resolve().parent.parent
BIN_PATH = REPO_ROOT / "target" / "release" / "agy-toolbar"
OUT_DIR = Path(__file__).resolve().parent

USER_FONTS_DIR = Path.home() / ".local" / "share" / "fonts"

FONT_REGULAR_PATHS = [
    str(USER_FONTS_DIR / "DejaVu Sans Mono for Powerline.ttf"),
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
]
FONT_BOLD_PATHS = [
    str(USER_FONTS_DIR / "DejaVu Sans Mono Bold for Powerline.ttf"),
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
]
FONT_ITALIC_PATHS = [
    str(USER_FONTS_DIR / "DejaVu Sans Mono Oblique for Powerline.ttf"),
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Oblique.ttf",
]
FONT_FALLBACK_PATHS = [
    "/usr/share/fonts/truetype/font-awesome/fontawesome-webfont.ttf",
    "/usr/share/fonts/truetype/font-awesome/fa-6.7.2-solid-900.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
]

# Card styling palettes
DARK_CARD = {
    "outer": (7, 9, 14),
    "bg": (11, 13, 20),  # #0b0d14
    "header": (18, 21, 32),  # #121520
    "border": (38, 44, 64),  # #262c40
    "title": (148, 160, 194),  # #94a0c2
    "fg": (205, 214, 244),  # #cdd6f4
    "ansi": [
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
    ],
}

LIGHT_CARD = {
    "outer": (220, 224, 232),
    "bg": (239, 241, 245),  # #eff1f5 (catppuccin-latte base)
    "header": (230, 233, 239),  # #e6e9ef (catppuccin-latte mantle)
    "border": (188, 192, 204),  # #bcc0cc
    "title": (92, 95, 119),  # #5c5f77
    "fg": (76, 79, 105),  # #4c4f69
    "ansi": [
        (76, 79, 105),  # 0 black
        (210, 15, 57),  # 1 red
        (64, 160, 43),  # 2 green
        (223, 142, 29),  # 3 yellow
        (30, 102, 245),  # 4 blue
        (136, 57, 239),  # 5 magenta
        (23, 146, 153),  # 6 cyan
        (172, 176, 190),  # 7 white
        (108, 111, 133),  # 8 bright black
        (210, 15, 57),  # 9 bright red
        (64, 160, 43),  # 10 bright green
        (223, 142, 29),  # 11 bright yellow
        (30, 102, 245),  # 12 bright blue
        (234, 118, 203),  # 13 bright magenta
        (4, 165, 229),  # 14 bright cyan
        (76, 79, 105),  # 15 bright white
    ],
}


# Build xterm 256-color table (indices 16..255).
def _xterm_256(idx: int, ansi16: list[tuple[int, int, int]]) -> tuple[int, int, int]:
    if 0 <= idx < 16:
        return ansi16[idx]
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
    return ansi16[7]


def _blend(c1: tuple[int, int, int], c2: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    return (
        max(0, min(255, int(round(c1[0] + (c2[0] - c1[0]) * t)))),
        max(0, min(255, int(round(c1[1] + (c2[1] - c1[1]) * t)))),
        max(0, min(255, int(round(c1[2] + (c2[2] - c1[2]) * t)))),
    )


@dataclass(frozen=True)
class Style:
    fg: tuple[int, int, int] | None = None
    bg: tuple[int, int, int] | None = None
    bold: bool = False
    dim: bool = False
    italic: bool = False
    underline: bool = False
    blink: bool = False
    reverse: bool = False


ANSI_TOKEN_RE = re.compile(
    r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)"  # OSC
    r"|\x1b\[([0-9;:?]*)([@-~])"  # CSI
    r"|\x1b[@-Z\\-_]"  # other 2-byte ESC
)


def parse_ansi_lines(text: str, palette: dict) -> list[list[tuple[str, Style]]]:
    ansi16 = palette["ansi"]
    style = Style()
    lines: list[list[tuple[str, Style]]] = [[]]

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

        if not params_raw:
            codes = [0]
        else:
            codes = []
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
                fg = ansi16[c - 30]
            elif c == 39:
                fg = None
            elif 40 <= c <= 47:
                bg = ansi16[c - 40]
            elif c == 49:
                bg = None
            elif 90 <= c <= 97:
                fg = ansi16[c - 90 + 8]
            elif 100 <= c <= 107:
                bg = ansi16[c - 100 + 8]
            elif c in (38, 48):
                is_fg = c == 38
                if i + 1 < len(codes):
                    mode = codes[i + 1]
                    if mode == 5 and i + 2 < len(codes):
                        col = _xterm_256(codes[i + 2], ansi16)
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

        style = Style(
            fg=fg,
            bg=bg,
            bold=bold,
            dim=dim,
            italic=italic,
            underline=underline,
            blink=blink,
            reverse=reverse,
        )

    tail = text[pos:]
    for ch in tail:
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


class TerminalRenderer:
    def __init__(self, cell_w: int = 10, cell_h: int = 23, font_size: int = 15):
        self.cell_w = cell_w
        self.cell_h = cell_h
        self.font_size = font_size
        self.font_reg = _load_font(FONT_REGULAR_PATHS, font_size)
        self.font_bold = _load_font(FONT_BOLD_PATHS, font_size)
        self.font_italic = _load_font(FONT_ITALIC_PATHS, font_size)
        self.font_title = _load_font(FONT_REGULAR_PATHS, 12)
        self.fallbacks = [
            ImageFont.truetype(p, size=font_size - 2 if "font-awesome" in p else font_size)
            for p in FONT_FALLBACK_PATHS
            if os.path.exists(p)
        ]
        all_fonts = [self.font_reg, self.font_bold, self.font_italic, *self.fallbacks]
        self._notdef = {id(f): bytes(f.getmask("\u0378")) for f in all_fonts}
        self._glyph_cache: dict[
            tuple[str, bool, bool], tuple[ImageFont.FreeTypeFont, int, int]
        ] = {}

    def _font_has_glyph(self, font: ImageFont.FreeTypeFont, ch: str) -> bool:
        mask = bytes(font.getmask(ch))
        return len(mask) > 0 and mask != self._notdef[id(font)]

    def _resolve_font(
        self, ch: str, bold: bool, italic: bool
    ) -> tuple[ImageFont.FreeTypeFont, int, int]:
        key = (ch, bold, italic)
        cached = self._glyph_cache.get(key)
        if cached is not None:
            return cached

        primary = self.font_bold if bold else (self.font_italic if italic else self.font_reg)
        if self._font_has_glyph(primary, ch):
            res = (primary, 0, 3)
            self._glyph_cache[key] = res
            return res

        for fb in self.fallbacks:
            if self._font_has_glyph(fb, ch):
                bbox = fb.getbbox(ch)
                gw = bbox[2] - bbox[0]
                gh = bbox[3] - bbox[1]
                dx = int(round((self.cell_w - gw) / 2.0 - bbox[0]))
                dy = int(round((self.cell_h - gh) / 2.0 - bbox[1]))
                res = (fb, dx, dy)
                self._glyph_cache[key] = res
                return res

        res = (primary, 0, 3)
        self._glyph_cache[key] = res
        return res

    def _draw_vector_glyph(
        self,
        draw: ImageDraw.ImageDraw,
        ch: str,
        x: int,
        y: int,
        fg: tuple[int, int, int],
        bg: tuple[int, int, int],
    ) -> bool:
        w, h = self.cell_w, self.cell_h
        cx = x + w / 2.0
        cy = y + h / 2.0
        code = ord(ch)

        # Horizontal fractional block elements (progress bars): ▏▎▍▌▋▊▉█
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
            frac = frac_blocks[ch]
            bw = max(1, int(round(w * frac)))
            top = y + int(round(h * 0.24))
            bot = y + int(round(h * 0.76))
            # Keep smooth-bar background track confined to the bar band rather than full line height.
            if bg != self._active_card_bg:
                draw.rectangle([x, y, x + w - 1, y + h - 1], fill=self._active_card_bg)
                draw.rectangle([x, top, x + w - 1, bot], fill=bg)
            draw.rectangle([x, top, x + bw - 1, bot], fill=fg)
            return True

        # Midline horizontal progress bar (`--bar line`): ━ (filled) and ─ (recessed track)
        if ch == "━":
            my = int(round(cy))
            draw.rectangle([x, my - 1, x + w - 1, my + 1], fill=fg)
            return True
        if ch == "─":
            my = int(round(cy))
            draw.line([(x, my), (x + w - 1, my)], fill=fg, width=1)
            return True

        # Lower block elements (equalizer / wave): ▁▂▃▄▅▆▇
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
            frac = lower_blocks[ch]
            bot = y + int(round(h * 0.80))
            max_h = int(round(h * 0.62))
            bh = max(2, int(round(max_h * frac)))
            pad = max(1, w // 6)
            draw.rectangle([x + pad, bot - bh, x + w - pad - 1, bot], fill=fg)
            return True

        # Smooth bar capsules: ▰ ▱
        if ch in ("▰", "▱"):
            top = y + int(round(h * 0.29))
            bot = y + int(round(h * 0.71))
            pad = 1
            if ch == "▰":
                draw.rounded_rectangle([x + pad, top, x + w - pad - 1, bot], radius=2, fill=fg)
            else:
                draw.rounded_rectangle([x + pad, top, x + w - pad - 1, bot], radius=2, fill=fg)
            return True

        # Braille patterns (0x2800..0x28FF)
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
            gy0 = y + h * 0.22
            gy_step = (h * 0.56) / 3.0
            r = max(1.15, min(w, h) * 0.105)
            for bit, col, row in dot_positions:
                if pattern & bit:
                    px = gx0 if col == 0 else gx1
                    py = gy0 + row * gy_step
                    draw.ellipse([px - r, py - r, px + r, py + r], fill=fg)
            return True

        # Orbit / pie spinner: ◐ ◓ ◑ ◒ ◔ ◕
        if ch in ("◐", "◓", "◑", "◒", "◔", "◕"):
            r = min(w, h) * 0.40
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

        # Vertical ellipsis: ⋮
        if ch == "⋮":
            r = max(1.2, min(w, h) * 0.085)
            for dy in (-h * 0.24, 0.0, h * 0.24):
                draw.ellipse([cx - r, cy + dy - r, cx + r, cy + dy + r], fill=fg)
            return True

        # Small filled / outline square: ▪ ▫ ◧
        if ch == "▪":
            r = min(w, h) * 0.24
            draw.rectangle([cx - r, cy - r, cx + r, cy + r], fill=fg)
            return True
        if ch == "▫":
            r = min(w, h) * 0.26
            draw.rectangle([cx - r, cy - r, cx + r, cy + r], outline=fg, width=1)
            return True
        if ch == "◧":
            r = min(w, h) * 0.34
            x0, y0, x1, y1 = (
                int(round(cx - r)),
                int(round(cy - r)),
                int(round(cx + r)),
                int(round(cy + r)),
            )
            mx = int(round(cx))
            draw.rectangle([x0, y0, x1, y1], outline=fg, width=1)
            draw.rectangle([x0, y0, mx, y1], fill=fg)
            return True

        # Bullseye: ◎
        if ch == "◎":
            ro = min(w, h) * 0.39
            ri = min(w, h) * 0.16
            draw.ellipse([cx - ro, cy - ro, cx + ro, cy + ro], outline=fg, width=1)
            draw.ellipse([cx - ri, cy - ri, cx + ri, cy + ri], fill=fg)
            return True

        # Dots / bullets
        if ch == "●":
            r = min(w, h) * 0.34
            draw.ellipse([cx - r, cy - r, cx + r, cy + r], fill=fg)
            return True
        if ch == "○":
            r = min(w, h) * 0.34
            draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=fg, width=2)
            return True
        if ch == "∙":
            r = max(1.4, min(w, h) * 0.16)
            draw.ellipse([cx - r, cy - r, cx + r, cy + r], fill=fg)
            return True

        # Diamond: ◆ ◈
        if ch == "◆":
            r = min(w, h) * 0.34
            draw.polygon([(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)], fill=fg)
            return True
        if ch == "◈":
            ro = min(w, h) * 0.38
            ri = min(w, h) * 0.16
            draw.polygon([(cx, cy - ro), (cx + ro, cy), (cx, cy + ro), (cx - ro, cy)], outline=fg)
            draw.polygon([(cx, cy - ri), (cx + ri, cy), (cx, cy + ri), (cx - ri, cy)], fill=fg)
            return True

        # Box / separator vertical bar: │
        if ch == "│":
            mx = int(round(cx))
            draw.line([(mx, y + 1), (mx, y + h - 2)], fill=fg, width=1)
            return True

        # Powerline / rounded capsule caps
        if ch == "\ue0b6":  # left rounded half circle
            draw.pieslice([x, y, x + 2 * w, y + h - 1], start=90, end=270, fill=fg)
            return True
        if ch == "\ue0b4":  # right rounded half circle
            draw.pieslice([x - w, y, x + w - 1, y + h - 1], start=270, end=90, fill=fg)
            return True
        if ch == "\ue0b0":
            draw.polygon([(x, y), (x + w, cy), (x, y + h - 1)], fill=fg)
            return True
        if ch == "\ue0b2":
            draw.polygon([(x + w, y), (x, cy), (x + w, y + h - 1)], fill=fg)
            return True

        # Crisp vector symbols: ↓ ↑ ✓ ⎇ ⚡
        if ch == "↓":
            mx = cx
            draw.line([(mx, y + h * 0.24), (mx, y + h * 0.76)], fill=fg, width=2)
            draw.polygon(
                [(mx, y + h * 0.80), (mx - 3.6, y + h * 0.56), (mx + 3.6, y + h * 0.56)], fill=fg
            )
            return True
        if ch == "↑":
            mx = cx
            draw.line([(mx, y + h * 0.24), (mx, y + h * 0.76)], fill=fg, width=2)
            draw.polygon(
                [(mx, y + h * 0.20), (mx - 3.6, y + h * 0.44), (mx + 3.6, y + h * 0.44)], fill=fg
            )
            return True
        if ch == "✓":
            pts = [
                (x + w * 0.16, y + h * 0.56),
                (x + w * 0.42, y + h * 0.75),
                (x + w * 0.86, y + h * 0.28),
            ]
            draw.line(pts, fill=fg, width=2, joint="curve")
            return True
        if ch in ("⎇", "\ue725", "\ue728"):
            lx = x + w * 0.28
            rx = x + w * 0.74
            draw.line([(lx, y + h * 0.26), (lx, y + h * 0.74)], fill=fg, width=2)
            draw.line([(lx, y + h * 0.58), (rx, y + h * 0.36)], fill=fg, width=2)
            for px, py in ((lx, y + h * 0.25), (lx, y + h * 0.75), (rx, y + h * 0.34)):
                draw.ellipse([px - 1.8, py - 1.8, px + 1.8, py + 1.8], fill=fg)
            return True
        if ch == "\U000f06a9":  # Nerd Font MDI robot / model icon (1-cell crisp glyph)
            bx0, by0 = int(round(x + w * 0.14)), int(round(y + h * 0.33))
            bx1, by1 = int(round(x + w * 0.86)), int(round(y + h * 0.74))
            mx = int(round(cx))
            draw.line([(mx, int(round(y + h * 0.20))), (mx, by0)], fill=fg, width=1)
            draw.rounded_rectangle([bx0, by0, bx1, by1], radius=2, outline=fg, width=1)
            ey = int(round(y + h * 0.50))
            draw.point([(bx0 + 2, ey), (bx1 - 2, ey)], fill=fg)
            return True
        if ch == "\ue62b":  # Seti Vim 'V' glyph
            draw.line(
                [
                    (x + w * 0.18, y + h * 0.28),
                    (cx, y + h * 0.74),
                    (x + w * 0.82, y + h * 0.28),
                ],
                fill=fg,
                width=2,
            )
            return True
        if ch == "⚡":
            pts = [
                (x + w * 0.62, y + h * 0.18),
                (x + w * 0.22, y + h * 0.54),
                (x + w * 0.52, y + h * 0.54),
                (x + w * 0.38, y + h * 0.84),
                (x + w * 0.80, y + h * 0.46),
                (x + w * 0.50, y + h * 0.46),
            ]
            draw.polygon(pts, fill=fg)
            return True

        return False

    def render_card(
        self,
        ansi_text: str,
        title: str,
        palette: dict = DARK_CARD,
        blink_phase: bool = False,
        min_cols: int = 80,
        fixed_cols: int | None = None,
        fixed_rows: int | None = None,
        badge: tuple[str, tuple[int, int, int]] | None = None,
    ) -> Image.Image:
        lines = parse_ansi_lines(ansi_text, palette)
        max_cols = max((len(line) for line in lines), default=1)
        cols = fixed_cols if fixed_cols is not None else max(min_cols, max_cols)
        rows = fixed_rows if fixed_rows is not None else len(lines)

        pad_x = 20
        pad_y = 14
        outer_margin = 10
        header_h = 34

        card_w = pad_x * 2 + cols * self.cell_w
        card_h = header_h + pad_y * 2 + rows * self.cell_h
        img_w = card_w + outer_margin * 2
        img_h = card_h + outer_margin * 2

        img = Image.new("RGB", (img_w, img_h), palette["outer"])
        draw = ImageDraw.Draw(img)

        cx0, cy0 = outer_margin, outer_margin
        cx1, cy1 = cx0 + card_w, cy0 + card_h

        # Terminal rounded card with subtle border
        draw.rounded_rectangle(
            [cx0, cy0, cx1, cy1],
            radius=12,
            fill=palette["bg"],
            outline=palette["border"],
            width=1,
        )
        # Header bar
        draw.rounded_rectangle(
            [cx0, cy0, cx1, cy0 + header_h],
            radius=12,
            fill=palette["header"],
            outline=palette["border"],
            width=1,
        )
        # Square off bottom of header
        draw.rectangle(
            [cx0 + 1, cy0 + header_h - 10, cx1 - 1, cy0 + header_h], fill=palette["header"]
        )
        draw.line(
            [(cx0 + 1, cy0 + header_h), (cx1 - 1, cy0 + header_h)], fill=palette["border"], width=1
        )

        # macOS window dots
        dot_y = cy0 + header_h // 2
        for idx, col in enumerate(((255, 95, 86), (255, 189, 46), (39, 201, 63))):
            dx = cx0 + 18 + idx * 18
            draw.ellipse([dx - 5, dot_y - 5, dx + 5, dot_y + 5], fill=col)

        # Title centered / left after dots
        tx = cx0 + 78
        draw.text((tx, cy0 + 9), title, font=self.font_title, fill=palette["title"])

        if badge is not None:
            btext, bcol = badge
            bbox = draw.textbbox((0, 0), btext, font=self.font_title)
            bw = bbox[2] - bbox[0]
            bx1 = cx1 - 14
            bx0 = bx1 - bw - 16
            by0 = cy0 + 7
            by1 = cy0 + header_h - 7
            draw.rounded_rectangle(
                [bx0, by0, bx1, by1],
                radius=5,
                fill=_blend(palette["header"], bcol, 0.22),
                outline=bcol,
                width=1,
            )
            draw.text((bx0 + 8, by0 + 2), btext, font=self.font_title, fill=bcol)

        # Text area
        self._active_card_bg = palette["bg"]
        x_origin = cx0 + pad_x
        y_origin = cy0 + header_h + pad_y

        for row_idx, line in enumerate(lines[:rows]):
            y = y_origin + row_idx * self.cell_h
            for col_idx, (ch, st) in enumerate(line[:cols]):
                x = x_origin + col_idx * self.cell_w
                fg = st.fg if st.fg is not None else palette["fg"]
                bg = st.bg if st.bg is not None else palette["bg"]
                if st.reverse:
                    fg, bg = bg, fg
                if st.dim:
                    fg = _blend(palette["bg"], fg, 0.52)
                if st.blink and blink_phase:
                    fg = _blend(palette["bg"], fg, 0.45)

                if bg != palette["bg"]:
                    draw.rectangle([x, y, x + self.cell_w - 1, y + self.cell_h - 1], fill=bg)

                if not ch or ch == " ":
                    continue

                if not self._draw_vector_glyph(draw, ch, x, y, fg, bg):
                    font, dx, dy = self._resolve_font(ch, st.bold, st.italic)
                    draw.text((x + dx, y + dy), ch, font=font, fill=fg)

                if st.underline:
                    uy = y + self.cell_h - 4
                    draw.line([(x, uy), (x + self.cell_w - 1, uy)], fill=fg, width=1)

        return img


def run_toolbar(
    payload: dict,
    args: list[str],
    tick: int,
    xdg_runtime_dir: str | None = None,
) -> str:
    env = os.environ.copy()
    env["COLORTERM"] = "truecolor"
    env["TERM"] = "xterm-256color"
    env["NO_COLOR"] = ""
    env["AGY_TOOLBAR_TICK"] = str(tick)
    if xdg_runtime_dir is not None:
        env["XDG_RUNTIME_DIR"] = xdg_runtime_dir
    else:
        # Isolate from user's real runtime dir unless explicitly supplied.
        env["XDG_RUNTIME_DIR"] = str(REPO_ROOT / ".tmp-none-unused")

    proc = subprocess.run(
        [str(BIN_PATH), *args],
        input=json.dumps(payload),
        text=True,
        capture_output=True,
        env=env,
        cwd=str(REPO_ROOT),
        check=True,
    )
    return proc.stdout.rstrip("\n")


def base_payload(
    *,
    model_id: str = "gemini-4-neon-medium",
    model_name: str = "Gemini Neon (Medium)",
    effort: str = "medium",
    agent_state: str = "working",
    used_pct: float = 42.5,
    in_tok: int = 124_800,
    out_tok: int = 18_420,
    cost_usd: float = 0.42,
    subagent_usd: float = 0.08,
    quota_frac: float = 0.84,
    tool_confirm: bool = False,
    subagents: list[dict] | None = None,
    session_id: str = "demo-session-gif-01",
    term_width: int = 112,
) -> dict:
    if subagents is None:
        subagents = [
            {"name": "research", "role": "Explorer", "status": "running"},
            {"name": "review", "role": "Reviewer", "status": "running"},
        ]
    return {
        "cwd": "/home/developer/agy-toolbar",
        "session_id": session_id,
        "conversation_id": session_id,
        "conversation_title": "Build animated Rust toolbar",
        "model": {
            "id": model_id,
            "display_name": model_name,
            "effort": effort,
        },
        "workspace": {
            "current_dir": "/home/developer/agy-toolbar",
            "project_dir": "/home/developer/agy-toolbar",
        },
        "version": "1.4.5",
        "context_window": {
            "total_input_tokens": in_tok,
            "total_output_tokens": out_tok,
            "context_window_size": 1_048_576,
            "used_percentage": used_pct,
            "remaining_percentage": round(100.0 - used_pct, 2),
        },
        "exceeds_200k_tokens": in_tok > 200_000,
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
        "terminal_width": term_width,
        "tool_confirmation_pending": tool_confirm,
        "cost": {
            "total_usd": cost_usd,
            "subagent_usd": subagent_usd,
            "estimated": False,
        },
    }


def save_gif(
    frames: list[Image.Image], durations_ms: list[int], out_path: Path, colors: int = 128
) -> None:
    # Unify dimensions to max width/height (centered or top-left on outer bg)
    max_w = max(f.width for f in frames)
    max_h = max(f.height for f in frames)
    norm = []
    for f in frames:
        if f.size != (max_w, max_h):
            canvas = Image.new("RGB", (max_w, max_h), f.getpixel((0, 0)))
            canvas.paste(f, (0, 0))
            norm.append(canvas)
        else:
            norm.append(f)

    # Quantize each frame cleanly with no dithering for razor-sharp text & small GIFs.
    q_frames = [
        img.quantize(colors=colors, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)
        for img in norm
    ]
    q_frames[0].save(
        out_path,
        save_all=True,
        append_images=q_frames[1:],
        duration=durations_ms,
        loop=0,
        optimize=True,
        disposal=2,
    )
    size_kb = out_path.stat().st_size / 1024
    print(f"wrote {out_path.name}: {len(q_frames)} frames, {max_w}x{max_h}px, {size_kb:.1f} KiB")


def gen_antigravity_default(renderer: TerminalRenderer) -> None:
    args = [
        "--theme",
        "antigravity",
        "--style",
        "minimal",
        "--bar",
        "line",
        "--icons",
        "unicode",
        "--anim",
        "full",
    ]
    title = "agy-toolbar --theme antigravity --style minimal --bar line --icons unicode --anim full"
    ansi_frames = []
    for i in range(16):
        pct = 18.0 + (i / 15.0) * 64.0
        in_tok = int(pct * 10_485)
        with tempfile.TemporaryDirectory() as tmpdir:
            p = base_payload(
                used_pct=pct,
                in_tok=in_tok,
                cost_usd=0.28 + i * 0.01,
                agent_state="working",
                subagents=[
                    {"name": "research", "role": "Explorer", "status": "running"},
                    {"name": "review", "role": "Reviewer", "status": "running"},
                ],
                session_id="gif-antigravity-default",
            )
            ansi = run_toolbar(p, args, tick=i, xdg_runtime_dir=tmpdir)
            ansi_frames.append(ansi)

    cols = max(max(len(ln) for ln in parse_ansi_lines(a, DARK_CARD)) for a in ansi_frames)
    rows = max(len(parse_ansi_lines(a, DARK_CARD)) for a in ansi_frames)
    frames = [
        renderer.render_card(
            a, title, DARK_CARD, blink_phase=(i % 2 == 1), fixed_cols=cols, fixed_rows=rows
        )
        for i, a in enumerate(ansi_frames)
    ]
    save_gif(frames, [300] * len(frames), OUT_DIR / "antigravity-default.gif", colors=128)


def gen_chameleon_models(renderer: TerminalRenderer) -> None:
    args = ["--theme", "chameleon", "--style", "minimal", "--bar", "smooth", "--anim", "full"]
    title = "agy-toolbar --theme chameleon --style minimal --bar smooth --anim full"
    models = [
        ("gemini-4-neon-medium", "Gemini Neon (Medium)", "medium", 26.0, "Neon"),
        ("gemini-4-carbon-high", "Gemini Carbon (High)", "high", 48.0, "Carbon"),
        ("gemini-4-helium-low", "Gemini Helium (Low)", "low", 19.0, "Helium"),
        ("gemini-4-hydrogen-medium", "Gemini Hydrogen (Medium)", "medium", 62.0, "Hydrogen"),
        ("gemini-4-argon-high", "Gemini Argon (High)", "high", 37.0, "Argon"),
        ("gemini-4-orchestrator", "Gemini Orchestrator", "high", 54.0, "Orchestrator"),
    ]
    items = []
    tick = 0
    for mid, mname, eff, pct, label in models:
        for step in range(3):
            with tempfile.TemporaryDirectory() as tmpdir:
                p = base_payload(
                    model_id=mid,
                    model_name=mname,
                    effort=eff,
                    used_pct=pct + step * 2.0,
                    in_tok=int((pct + step * 2.0) * 10_485),
                    agent_state="working",
                    session_id=f"gif-chameleon-{label}",
                )
                ansi = run_toolbar(p, args, tick=tick, xdg_runtime_dir=tmpdir)
                items.append((ansi, label, tick))
            tick += 1

    cols = max(max(len(ln) for ln in parse_ansi_lines(a, DARK_CARD)) for a, _, _ in items)
    rows = max(len(parse_ansi_lines(a, DARK_CARD)) for a, _, _ in items)
    frames = [
        renderer.render_card(
            a,
            title,
            DARK_CARD,
            blink_phase=(t % 2 == 1),
            fixed_cols=cols,
            fixed_rows=rows,
            badge=(label, (137, 180, 250)),
        )
        for a, label, t in items
    ]
    save_gif(frames, [450] * len(frames), OUT_DIR / "chameleon-models.gif", colors=160)


def gen_themes_showcase(renderer: TerminalRenderer) -> None:
    themes = [
        "catppuccin-mocha",
        "catppuccin-latte",
        "tokyo-night",
        "gruvbox",
        "dracula",
        "nord",
        "cyberpunk",
        "mono",
    ]
    items = []
    tick = 0
    for theme in themes:
        pal = LIGHT_CARD if theme == "catppuccin-latte" else DARK_CARD
        args = ["--theme", theme, "--style", "minimal", "--bar", "smooth", "--anim", "full"]
        title = f"agy-toolbar --theme {theme} --style minimal --bar smooth --anim full"
        for step in range(2):
            with tempfile.TemporaryDirectory() as tmpdir:
                p = base_payload(
                    used_pct=38.0 + step * 4.0,
                    in_tok=int((38.0 + step * 4.0) * 10_485),
                    agent_state="working",
                    session_id=f"gif-theme-{theme}",
                )
                ansi = run_toolbar(p, args, tick=tick, xdg_runtime_dir=tmpdir)
                items.append((ansi, title, pal, theme, tick))
            tick += 1

    cols = max(max(len(ln) for ln in parse_ansi_lines(a, pal)) for a, _, pal, _, _ in items)
    rows = max(len(parse_ansi_lines(a, pal)) for a, _, pal, _, _ in items)
    frames = [
        renderer.render_card(
            a,
            title,
            pal,
            blink_phase=(t % 2 == 1),
            fixed_cols=cols,
            fixed_rows=rows,
        )
        for a, title, pal, _, t in items
    ]
    save_gif(frames, [600] * len(frames), OUT_DIR / "themes-showcase.gif", colors=192)


def gen_capsules_smooth(renderer: TerminalRenderer) -> None:
    args = [
        "--theme",
        "tokyo-night",
        "--style",
        "capsules",
        "--bar",
        "smooth",
        "--icons",
        "nerd",
        "--anim",
        "full",
        "--spinner",
        "orbit",
    ]
    title = (
        "agy-toolbar --theme tokyo-night --style capsules --bar smooth --icons nerd --spinner orbit"
    )
    ansi_frames = []
    for i in range(12):
        pct = 28.0 + (i / 11.0) * 52.0
        with tempfile.TemporaryDirectory() as tmpdir:
            p = base_payload(
                used_pct=pct,
                in_tok=int(pct * 10_485),
                agent_state="working",
                session_id="gif-capsules-tokyo",
            )
            ansi_frames.append(run_toolbar(p, args, tick=i, xdg_runtime_dir=tmpdir))

    cols = max(max(len(ln) for ln in parse_ansi_lines(a, DARK_CARD)) for a in ansi_frames)
    rows = max(len(parse_ansi_lines(a, DARK_CARD)) for a in ansi_frames)
    frames = [
        renderer.render_card(
            a, title, DARK_CARD, blink_phase=(i % 2 == 1), fixed_cols=cols, fixed_rows=rows
        )
        for i, a in enumerate(ansi_frames)
    ]
    save_gif(frames, [300] * len(frames), OUT_DIR / "capsules-smooth-nerd.gif", colors=128)


def gen_ascii_minimal(renderer: TerminalRenderer) -> None:
    args = [
        "--theme",
        "ansi16",
        "--style",
        "ascii",
        "--bar",
        "blocks",
        "--icons",
        "none",
        "--anim",
        "subtle",
        "--spinner",
        "ascii",
    ]
    title = "agy-toolbar --theme ansi16 --style ascii --bar blocks --icons none --anim subtle --spinner ascii"
    ansi_frames = []
    for i in range(12):
        pct = 32.0 + (i / 11.0) * 40.0
        with tempfile.TemporaryDirectory() as tmpdir:
            p = base_payload(
                used_pct=pct,
                in_tok=int(pct * 10_485),
                agent_state="working",
                session_id="gif-ascii-minimal",
            )
            ansi_frames.append(run_toolbar(p, args, tick=i, xdg_runtime_dir=tmpdir))

    cols = max(max(len(ln) for ln in parse_ansi_lines(a, DARK_CARD)) for a in ansi_frames)
    rows = max(len(parse_ansi_lines(a, DARK_CARD)) for a in ansi_frames)
    frames = [
        renderer.render_card(
            a, title, DARK_CARD, blink_phase=(i % 2 == 1), fixed_cols=cols, fixed_rows=rows
        )
        for i, a in enumerate(ansi_frames)
    ]
    save_gif(frames, [300] * len(frames), OUT_DIR / "ascii-minimal.gif", colors=64)


def gen_urgent_and_flashes(renderer: TerminalRenderer) -> None:
    args = [
        "--theme",
        "antigravity",
        "--style",
        "minimal",
        "--bar",
        "line",
        "--icons",
        "unicode",
        "--anim",
        "full",
    ]
    title = (
        "agy-toolbar --theme antigravity --bar line --icons unicode --anim full (alerts & flashes)"
    )
    items = []

    # 1. ASK (tool_confirmation_pending: true) — 4 frames showing blink breathing
    with tempfile.TemporaryDirectory() as tmpdir:
        p_ask = base_payload(
            agent_state="working",
            tool_confirm=True,
            used_pct=52.0,
            in_tok=545_000,
            session_id="gif-urgent-ask",
        )
        for i in range(4):
            ansi = run_toolbar(p_ask, args, tick=i, xdg_runtime_dir=tmpdir)
            items.append((ansi, "ASK", (249, 226, 175), i % 2 == 1, 450))

    # 2. ERR (agent_state: "error") — 4 frames showing blink breathing
    with tempfile.TemporaryDirectory() as tmpdir:
        p_err = base_payload(
            agent_state="error",
            tool_confirm=False,
            used_pct=68.0,
            in_tok=712_000,
            session_id="gif-urgent-err",
        )
        for i in range(4):
            ansi = run_toolbar(p_err, args, tick=i + 4, xdg_runtime_dir=tmpdir)
            items.append((ansi, "ERR", (243, 139, 168), i % 2 == 1, 450))

    # 3. Live delta flashes triggered through real `state.rs` in a temp XDG_RUNTIME_DIR:
    #    - Frame 1 (initial): working, 230k tokens, $0.39, 1 running subagent
    #    - Wait ~1.5s so turn completion duration is real and > 1s
    #    - Frame 2+: idle, 88k tokens (-142k compaction!), $0.42 (+$0.03!), subagent completed!
    with tempfile.TemporaryDirectory() as tmpdir:
        p_before = base_payload(
            agent_state="working",
            used_pct=21.9,
            in_tok=230_000,
            cost_usd=0.39,
            subagents=[{"name": "research", "role": "Explorer", "status": "running"}],
            session_id="gif-delta-live",
        )
        ansi_before = run_toolbar(p_before, args, tick=8, xdg_runtime_dir=tmpdir)
        items.append((ansi_before, "WORKING", (137, 180, 250), False, 650))

        # Sleep briefly so real state.rs records a genuine turn duration (~2.1s)
        time.sleep(2.1)

        p_after = base_payload(
            agent_state="idle",
            used_pct=8.4,
            in_tok=88_000,
            cost_usd=0.42,
            subagents=[{"name": "research", "role": "Explorer", "status": "completed"}],
            session_id="gif-delta-live",
        )
        for i in range(4):
            ansi_after = run_toolbar(p_after, args, tick=9 + i, xdg_runtime_dir=tmpdir)
            items.append((ansi_after, "FLASH", (166, 227, 161), i % 2 == 1, 550))

    cols = max(max(len(ln) for ln in parse_ansi_lines(a, DARK_CARD)) for a, _, _, _, _ in items)
    rows = max(len(parse_ansi_lines(a, DARK_CARD)) for a, _, _, _, _ in items)
    frames = [
        renderer.render_card(
            a,
            title,
            DARK_CARD,
            blink_phase=bp,
            fixed_cols=cols,
            fixed_rows=rows,
            badge=(label, bcol),
        )
        for a, label, bcol, bp, _ in items
    ]
    durations = [d for _, _, _, _, d in items]
    save_gif(frames, durations, OUT_DIR / "urgent-and-flashes.gif", colors=128)


def main() -> None:
    if not BIN_PATH.exists():
        raise SystemExit(
            f"Release binary not found at {BIN_PATH}. Build with `cargo build --release` first."
        )
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    renderer = TerminalRenderer(cell_w=10, cell_h=23, font_size=15)

    gen_antigravity_default(renderer)
    gen_chameleon_models(renderer)
    gen_themes_showcase(renderer)
    gen_capsules_smooth(renderer)
    gen_ascii_minimal(renderer)
    gen_urgent_and_flashes(renderer)

    total_bytes = sum(p.stat().st_size for p in OUT_DIR.glob("*.gif"))
    print(f"Total GIF size: {total_bytes / 1024:.1f} KiB ({total_bytes / (1024 * 1024):.2f} MiB)")


if __name__ == "__main__":
    main()
