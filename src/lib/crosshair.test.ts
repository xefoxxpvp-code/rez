import { describe, expect, it } from "vitest";
import { detectCodeKind, SHAPES, shapeOf, withShape } from "./crosshair";
import type { Crosshair } from "./types";

const base: Crosshair = {
  id: "x",
  name: "x",
  color: "#00FFFF",
  inner: { enabled: true, length: 4, verticalLength: null, thickness: 2, gap: 2, opacity: 1 },
  outer: { enabled: true, length: 2, verticalLength: null, thickness: 2, gap: 10, opacity: 0.35 },
  tStyle: false,
  outline: { enabled: false, thickness: 1, opacity: 1 },
  dot: { enabled: false, size: 2, opacity: 1 },
  circle: { enabled: false, radius: 12, thickness: 2, opacity: 1 },
  image: null,
  imageScale: 1,
  imageOpacity: 1,
  offsetX: 0,
  offsetY: 0,
  scale: 1,
};

describe("shapes", () => {
  it("round-trips every shape and keeps sizes and outer lines", () => {
    for (const shape of SHAPES) {
      const c = withShape(base, shape);
      expect(shapeOf(c)).toBe(shape);
      expect(c.inner.length).toBe(4);
      expect(c.outer.enabled).toBe(true);
    }
  });

  it("has no simple name for unusual mixes", () => {
    expect(shapeOf({ ...base, inner: { ...base.inner, enabled: false } })).toBeNull();
    expect(shapeOf({ ...base, circle: { ...base.circle, enabled: true } })).toBeNull();
  });
});

describe("detectCodeKind", () => {
  it("recognises each supported code", () => {
    expect(detectCodeKind("REZ1-eyJjb2xvciI6IiMwMEZGRkYifQ")).toBe("rez");
    expect(detectCodeKind("CSGO-Cn37R-YE7vo-pLCAL-aURmZ-z6zkG")).toBe("cs2");
    expect(detectCodeKind("CSvbPubOq37zTGqtsPTP5QTrp5CB4xFXiKRLfzJsm49ZRe")).toBe("cs2");
    expect(detectCodeKind("  0;P;c;5;h;0;0l;4  ")).toBe("valorant");
  });

  it("returns null for anything else", () => {
    expect(detectCodeKind("")).toBeNull();
    expect(detectCodeKind("bonjour")).toBeNull();
    expect(detectCodeKind("CS-short")).toBeNull();
  });
});
