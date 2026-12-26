import { useEffect, useState } from "react";
import { api, type AppUsage } from "./api";
import { colour } from "./format";

/** Finished and running requests, so each icon is read once while the window is open. An app
 * without one is asked about again: where it is installed may only be known after its next use. */
const icons = new Map<number, Promise<string | null>>();

async function load(appId: number): Promise<string | null> {
  const pixels = new Uint8ClampedArray(await api.appIcon(appId));
  if (pixels.length === 0) return null;
  const size = Math.sqrt(pixels.length / 4);
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = size;
  canvas.getContext("2d")?.putImageData(new ImageData(pixels, size, size), 0, 0);
  return canvas.toDataURL();
}

function icon(appId: number): Promise<string | null> {
  let found = icons.get(appId);
  if (!found) {
    found = load(appId).catch(() => null);
    icons.set(appId, found);
    void found.then((url) => {
      if (url === null) icons.delete(appId);
    });
  }
  return found;
}

/** The app's own icon, or its first letter on its category's colour. */
export function AppIcon({
  app,
}: {
  app: Pick<AppUsage, "app_id" | "name" | "category" | "seconds">;
}) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    void icon(app.app_id).then((found) => {
      if (current) setUrl(found);
    });
    return () => {
      current = false;
    };
    // More time means the app was used, which is when its icon can become known.
  }, [app.app_id, app.seconds]);

  if (url) return <img className="avatar" src={url} alt="" />;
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
