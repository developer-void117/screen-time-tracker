import { createContext, useContext } from "react";
import type { AppUsage } from "./api";

/** Opens an app's own page. */
export const OpenApp = createContext<(appId: number) => void>(() => {});

/** An app's name, which opens its page. */
export function AppLink({ app }: { app: Pick<AppUsage, "app_id" | "name"> }) {
  const open = useContext(OpenApp);
  return (
    <button className="link" title={`More about ${app.name}`} onClick={() => open(app.app_id)}>
      {app.name}
    </button>
  );
}
