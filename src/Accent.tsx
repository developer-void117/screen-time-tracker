import type { CSSProperties, ReactNode } from "react";
import { useIcon } from "./AppIcon";
import type { AppUsage } from "./api";

/** The coloured card at the top of a page. It takes its colours from an app's icon. */
export function Accent(props: { app?: AppUsage; className?: string; children: ReactNode }) {
  const { app, className = "", children } = props;
  const icon = useIcon(app);
  const style = icon?.colours && {
    "--hero-from": `rgb(${icon.colours[0].join(" ")})`,
    "--hero-to": `rgb(${icon.colours[1].join(" ")})`,
  };
  return (
    <section className={`card accent ${className}`} style={style as CSSProperties}>
      {icon?.colours && <img className="ghost" src={icon.url} alt="" />}
      {children}
    </section>
  );
}
