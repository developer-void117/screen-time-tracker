import { describe, expect, it } from "vitest";
import { bannerColours, whiteContrast } from "./iconColours";

/** An icon with these pixels, each red, green, blue and alpha. */
const icon = (...pixels: number[][]) => new Uint8ClampedArray(pixels.flat());

describe("bannerColours", () => {
  it("follows the main colour of the icon", () => {
    const blue = bannerColours(icon([20, 90, 230, 255], [20, 90, 230, 255], [255, 255, 255, 255]));
    const [r, g, b] = blue![0];
    expect(b).toBeGreaterThan(g);
    expect(g).toBeGreaterThan(r);
    const red = bannerColours(icon([230, 30, 30, 255], [20, 90, 230, 60]));
    expect(red![0][0]).toBeGreaterThan(red![0][2]);
  });
  it("has nothing to follow in a grey, black or see-through icon", () => {
    expect(
      bannerColours(icon([128, 128, 128, 255], [0, 0, 0, 255], [255, 255, 255, 255])),
    ).toBeNull();
    expect(bannerColours(icon([230, 30, 30, 0]))).toBeNull();
    expect(bannerColours(icon())).toBeNull();
  });
  it("keeps white text readable on every hue, also over the faded icon", () => {
    for (let h = 0; h < 360; h += 5) {
      const wave = (n: number) => 127 + 127 * Math.cos(((h - n) * Math.PI) / 180);
      const found = bannerColours(icon([wave(0), wave(120), wave(240), 255]));
      for (const colour of found!) {
        // At worst the icon is white there.
        const under = colour.map((v) => v * 0.84 + 255 * 0.16) as [number, number, number];
        expect(whiteContrast(under)).toBeGreaterThan(4.5);
      }
    }
  });
});
