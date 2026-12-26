import { useState } from "react";
import { api, type Status } from "./api";
import { Apps } from "./Apps";
import { duration } from "./format";
import { Icon } from "./icons";
import { SettingsPage } from "./SettingsPage";
import { colour } from "./StackedBars";
import { Usage } from "./Usage";
import { usePolled } from "./usePolled";
import "./App.css";

const PAGES = ["Dashboard", "Today", "Apps", "Settings"] as const;
type Page = (typeof PAGES)[number];

/** What is being recorded at this moment. */
function Now({ status }: { status: Status | null }) {
  if (!status) return null;
  if (status.error) return <p className="problem">Not saving: {status.error}</p>;
  if (!status.tracking) return <p>Tracking is paused</p>;
  if (status.viewing) {
    return <p className="muted">Looking at your screen time. This is not counted.</p>;
  }
  if (!status.app || status.since === null) return <p className="muted">No app in use</p>;
  return (
    <>
      <p className="now-label">
        <span className="dot" style={{ background: colour(status.category ?? "Other") }} />
        Now
      </p>
      <p className="now-app">{status.app}</p>
      <p className="muted">for {duration(Date.now() / 1000 - status.since)}</p>
    </>
  );
}

export default function App() {
  const [page, setPage] = useState<Page>("Dashboard");
  const status = usePolled(api.status);

  return (
    <div className="layout">
      <aside>
        <div className="brand">
          <img src="/icon.svg" alt="" width={32} height={32} />
          <span>Screen Time</span>
        </div>
        <nav>
          {PAGES.map((p) => (
            <button
              key={p}
              className="tab"
              title={p}
              aria-current={p === page ? "page" : undefined}
              onClick={() => setPage(p)}
            >
              <Icon name={p} />
              <span>{p}</span>
            </button>
          ))}
        </nav>
        <div className="now">
          <Now status={status.data} />
        </div>
      </aside>
      <main>
        {page === "Dashboard" && <Usage key="week" range="week" />}
        {page === "Today" && <Usage key="day" range="day" />}
        {page === "Apps" && <Apps />}
        {page === "Settings" && <SettingsPage onChange={() => void status.reload()} />}
      </main>
    </div>
  );
}
