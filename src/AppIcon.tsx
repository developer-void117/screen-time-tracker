import { useEffect, useState } from "react";
import { api, type AppUsage } from "./api";
import { colour, IDLE } from "./format";
import { bannerColours } from "./iconColours";

interface LoadedIcon {
  url: string;
  colours: ReturnType<typeof bannerColours>;
}
type IconApp = Pick<AppUsage, "app_id" | "seconds">;

/** Finished and running requests, so each icon is read once while the window is open. An app
 * without one is asked about again: where it is installed may only be known after its next use. */
const icons = new Map<number, Promise<LoadedIcon | null>>();

async function load(appId: number): Promise<LoadedIcon | null> {
  const pixels = new Uint8ClampedArray(await api.appIcon(appId));
  if (pixels.length === 0) return null;
  const size = Math.sqrt(pixels.length / 4);
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  canvas.getContext("2d")?.putImageData(new ImageData(pixels, size, size), 0, 0);
  return { url: canvas.toDataURL(), colours: bannerColours(pixels) };
}

function icon(appId: number): Promise<LoadedIcon | null> {
  let found = icons.get(appId);
  if (!found) {
    found = load(appId).catch(() => null);
    icons.set(appId, found);
    void found.then((loaded) => {
      if (loaded === null) icons.delete(appId);
    });
  }
  return found;
}

/** An app's icon and the colours that suit it; null until it is read, or if it has none. */
export function useIcon(app: IconApp | undefined): LoadedIcon | null {
  const [found, setFound] = useState<{ appId: number; icon: LoadedIcon | null } | null>(null);
  const appId = app?.app_id;
  useEffect(() => {
    if (appId === undefined) return;
    let current = true;
    void icon(appId).then((loaded) => {
      if (current) setFound({ appId, icon: loaded });
    });
    return () => {
      current = false;
    };
    // More time means the app was used, which is when its icon can become known.
  }, [appId, app?.seconds]);
  // Never the icon of the app shown before this one.
  return found !== null && found.appId === appId ? found.icon : null;
}

/** The app's own icon, or its first letter on its category's colour. */
export function AppIcon({ app }: { app: IconApp & Pick<AppUsage, "name" | "category"> }) {
  const idle = app.category === IDLE;
  const loaded = useIcon(idle ? undefined : app);
  if (idle) return <img className="avatar" src="/idle.svg" alt="" />;
  if (loaded) return <img className="avatar" src={loaded.url} alt="" />;
  return (
    <span
      className="avatar"
      aria-hidden="true"
      style={{ background: `color-mix(in srgb, ${colour(app.category)} 28%, var(--surface))` }}
    >
      {[...app.name][0]?.toUpperCase()}
    </span>
  );
}
