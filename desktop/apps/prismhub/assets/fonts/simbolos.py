#!/usr/bin/env python3
"""Desenha ✕ ○ □ △ (botões do PlayStation) dentro das fontes do app.

Mesmos traços do controle virtual do Android (PadLayout.symbol): traço 0,237 r com pontas e cantos
redondos; ✕ de ±0,9 r, ○ de raio 1,1 r, □ de ±0,95 r, △ de ±1,15 r por -1,15..0,85 r. Sem isto cada
símbolo vinha de uma fonte diferente (o □ saía igual a um ícone que falta).

Rodar nesta pasta depois de trocar alguma fonte: python3 simbolos.py  (pede fontTools)
"""
import glob
from math import atan2, cos, pi, sin, hypot, ceil

from fontTools.ttLib import TTFont
from fontTools.pens.ttGlyphPen import TTGlyphPen


def arc(pen, c, radius, a0, a1):
    """Arco de a0 a a1 em quadráticas, a partir do ponto atual."""
    n = max(1, ceil(abs(a1 - a0) / (pi / 4) - 1e-9))
    step = (a1 - a0) / n
    for i in range(n):
        m, e = a0 + step * (i + 0.5), a0 + step * (i + 1)
        k = radius / cos(step / 2)
        pen.qCurveTo(pt(c[0] + k * cos(m), c[1] + k * sin(m)), pt(c[0] + radius * cos(e), c[1] + radius * sin(e)))


def pt(x, y):
    return (round(x), round(y))


def on(c, radius, a):
    return pt(c[0] + radius * cos(a), c[1] + radius * sin(a))


def circle(pen, c, radius, clockwise):
    pen.moveTo(on(c, radius, 0))
    arc(pen, c, radius, 0, -2 * pi if clockwise else 2 * pi)
    pen.closePath()


def polygon(pen, pts, h):
    """Contorno de um polígono convexo (pontos no sentido horário) com traço de meia largura h."""
    n = len(pts)
    normals = []
    for i in range(n):
        (x0, y0), (x1, y1) = pts[i], pts[(i + 1) % n]
        d = hypot(x1 - x0, y1 - y0)
        normals.append((-(y1 - y0) / d, (x1 - x0) / d))  # para fora, no sentido horário
    # Fora: lados afastados de h, cantos em arco.
    first = True
    for i in range(n):
        p, a, b = pts[i], normals[i - 1], normals[i]
        a0, a1 = atan2(a[1], a[0]), atan2(b[1], b[0])
        if a1 > a0:
            a1 -= 2 * pi
        (pen.moveTo if first else pen.lineTo)(on(p, h, a0))
        first = False
        arc(pen, p, h, a0, a1)
    pen.closePath()
    # Dentro: lados recuados de h, cantos vivos, no sentido contrário.
    inner = []
    for i in range(n):
        p, a, b = pts[i], normals[i - 1], normals[i]
        k = h / (1 + a[0] * b[0] + a[1] * b[1])
        inner.append(pt(p[0] - (a[0] + b[0]) * k, p[1] - (a[1] + b[1]) * k))
    pen.moveTo(inner[0])
    for q in reversed(inner[1:]):
        pen.lineTo(q)
    pen.closePath()


def cross(pen, c, arm, h):
    """Um contorno só (um + com pontas redondas, girado 45°), sem partes sobrepostas."""
    def at(a, d, side):
        return (c[0] + d * cos(a) - side * sin(a), c[1] + d * sin(a) + side * cos(a))

    angles = [pi / 4 - i * pi / 2 for i in range(4)]  # sentido horário
    for i, a in enumerate(angles):
        elbow = at(a, h, h)
        (pen.moveTo if i == 0 else pen.lineTo)(pt(*elbow))
        tip = at(a, arm, 0)
        pen.lineTo(on(tip, h, a + pi / 2))
        arc(pen, tip, h, a + pi / 2, a - pi / 2)
    pen.closePath()


def add(font):
    cap = font["OS/2"].sCapHeight
    # O ○, o maior, fica da altura das maiúsculas: 2,2 r + traço.
    r = cap / (2.2 + 0.237)
    h = 0.237 * r / 2
    side = round(0.08 * font["head"].unitsPerEm)
    mid = cap / 2
    shapes = {
        0x2715: (0.9, lambda p, x: cross(p, (x, mid), 0.9 * r * 2 ** 0.5, h)),
        0x25CB: (1.1, lambda p, x: (circle(p, (x, mid), 1.1 * r + h, True), circle(p, (x, mid), 1.1 * r - h, False))),
        0x25A1: (0.95, lambda p, x: polygon(p, [(x - 0.95 * r, mid - 0.95 * r), (x - 0.95 * r, mid + 0.95 * r),
                                                (x + 0.95 * r, mid + 0.95 * r), (x + 0.95 * r, mid - 0.95 * r)], h)),
        0x25B3: (1.15, lambda p, x: polygon(p, [(x - 1.15 * r, mid - 0.85 * r), (x, mid + 1.15 * r),
                                                (x + 1.15 * r, mid - 0.85 * r)], h)),
    }
    order = font.getGlyphOrder()
    glyf, hmtx = font["glyf"], font["hmtx"]
    for code, (half, draw) in shapes.items():
        name = f"ps.{code:04X}"
        pen = TTGlyphPen(None)
        x = side + half * r + h
        draw(pen, x)
        glyph = pen.glyph()
        if name not in order:
            order.append(name)
            font.setGlyphOrder(order)
        glyf[name] = glyph
        glyph.recalcBounds(glyf)
        hmtx[name] = (round(2 * x), glyph.xMin)
        for table in font["cmap"].tables:
            if table.isUnicode():
                table.cmap[code] = name


# A JetBrains Mono é só do relógio e é de largura fixa: fica como veio.
for path in sorted(set(glob.glob("*.ttf")) - set(glob.glob("jetbrains-*.ttf"))):
    font = TTFont(path, recalcTimestamp=False)
    add(font)
    font.save(path)
    print(path)
