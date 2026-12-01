"""Skyline bottom-left rectangle packer for fixed-size atlas pages."""
from __future__ import annotations

from dataclasses import dataclass


@dataclass
class Placement:
    page: int
    x: int
    y: int


class Skyline:
    """One page: the skyline is a list of [x, y, width] segments left to right."""

    def __init__(self, width: int, height: int):
        self.width, self.height = width, height
        self.sky: list[list[int]] = [[0, 0, width]]
        self.used = 0

    def _fit(self, i: int, w: int, h: int) -> int | None:
        x = self.sky[i][0]
        if x + w > self.width:
            return None
        top, rem, j = 0, w, i
        while rem > 0:
            top = max(top, self.sky[j][1])
            if top + h > self.height:
                return None
            rem -= self.sky[j][2]
            j += 1
        return top

    def insert(self, w: int, h: int) -> tuple[int, int] | None:
        best = None
        for i in range(len(self.sky)):
            top = self._fit(i, w, h)
            if top is None:
                continue
            score = (top + h, self.sky[i][0])
            if best is None or score < best[0]:
                best = (score, i, top)
        if best is None:
            return None
        _, i, top = best
        x = self.sky[i][0]
        self._place(i, x, top + h, w)
        self.used += w * h
        return x, top

    def _place(self, i: int, x: int, y: int, w: int) -> None:
        self.sky.insert(i, [x, y, w])
        j = i + 1
        while j < len(self.sky):
            seg = self.sky[j]
            prev_end = self.sky[j - 1][0] + self.sky[j - 1][2]
            if seg[0] >= prev_end:
                break
            cut = prev_end - seg[0]
            if seg[2] <= cut:
                del self.sky[j]
                continue
            seg[0] += cut
            seg[2] -= cut
            break
        k = 0
        while k + 1 < len(self.sky):
            if self.sky[k][1] == self.sky[k + 1][1]:
                self.sky[k][2] += self.sky[k + 1][2]
                del self.sky[k + 1]
            else:
                k += 1


class PagePacker:
    """Packs groups of rectangles; each group (a sprite) continues on the most
    recent pages so one actor's frames stay on few pages."""

    def __init__(self, size: int = 2048, open_pages: int = 2):
        self.size = size
        self.pages: list[Skyline] = []
        self.open_pages = open_pages

    def place(self, w: int, h: int) -> Placement:
        if w > self.size or h > self.size:
            raise ValueError(f"{w}x{h} does not fit a {self.size} page")
        for index in range(max(0, len(self.pages) - self.open_pages), len(self.pages)):
            spot = self.pages[index].insert(w, h)
            if spot:
                return Placement(index, *spot)
        self.pages.append(Skyline(self.size, self.size))
        spot = self.pages[-1].insert(w, h)
        assert spot is not None
        return Placement(len(self.pages) - 1, *spot)

    def efficiency(self) -> float:
        if not self.pages:
            return 0.0
        return sum(p.used for p in self.pages) / (len(self.pages) * self.size * self.size)
