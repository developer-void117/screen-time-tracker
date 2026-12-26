type Rgb = [number, number, number];

const HUES = 24;
/** White text on a banner needs 4.5:1; the rest is room for the faded icon behind it. */
const CONTRAST = 7;

/** Hue in degrees, with saturation and lightness from 0 to 1. */
function toHsl([r, g, b]: Rgb): Rgb {
  const max = Math.max(r, g, b) / 255;
  const min = Math.min(r, g, b) / 255;
  const range = max - min;
  const l = (max + min) / 2;
  if (range === 0) return [0, 0, l];
  const s = range / (1 - Math.abs(2 * l - 1));
  const [x, y, z] = [r / 255, g / 255, b / 255];
  const sixth =
    max === x ? ((y - z) / range + 6) % 6 : max === y ? (z - x) / range + 2 : (x - y) / range + 4;
  return [sixth * 60, s, l];
}

function toRgb(h: number, s: number, l: number): Rgb {
  const part = (n: number) => {
    const k = (n + h / 30) % 12;
    const value = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(255 * value);
  };
  return [part(0), part(8), part(4)];
}

/** Contrast of white text on a colour, as WCAG defines it. */
export function whiteContrast(colour: Rgb): number {
  const [r, g, b] = colour.map((v) => {
    const c = v / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 1.05 / (0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05);
}

/** This hue, as light as white text on it allows. */
function behindWhite(hue: number, saturation: number): Rgb {
  let lightness = 0.55;
  while (whiteContrast(toRgb(hue, saturation, lightness)) < CONTRAST) lightness -= 0.01;
  return toRgb(hue, saturation, lightness);
}

/**
 * Two banner colours that suit an icon, from its RGBA pixels: its main hue and the one next to
 * it. Null for an icon in black, white and grey.
 */
export function bannerColours(pixels: Uint8ClampedArray): [Rgb, Rgb] | null {
  const weights = new Array<number>(HUES).fill(0);
  let visible = 0;
  for (let i = 0; i < pixels.length; i += 4) {
    const alpha = pixels[i + 3] / 255;
    const [h, s, l] = toHsl([pixels[i], pixels[i + 1], pixels[i + 2]]);
    // Nearly black or white pixels have a hue, but nobody sees it.
    const vivid = s * (1 - Math.abs(2 * l - 1));
    visible += alpha;
    if (vivid > 0.15) weights[Math.floor((h / 360) * HUES) % HUES] += alpha * vivid;
  }
  const best = weights.indexOf(Math.max(...weights));
  if (visible === 0 || weights[best] / visible < 0.03) return null;
  let hue = ((best + 0.5) * 360) / HUES;
  // Yellow turns to mud when it is dark enough for white text, so it becomes orange, and warm
  // colours lead to red instead of yellow.
  if (hue > 22 && hue < 80) hue = 22;
  const next = hue < 80 ? hue - 40 + 360 : hue + 35;
  return [behindWhite(hue, 0.65), behindWhite(next % 360, 0.6)];
}
