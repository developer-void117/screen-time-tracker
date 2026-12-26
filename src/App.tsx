import { useState } from "react";
import { api, type Status } from "./api";
import { AppIcon } from "./AppIcon";
import { Apps } from "./Apps";
import { duration } from "./format";
import { Icon } from "./icons";
import { SettingsPage } from "./SettingsPage";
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
  if (!status.app || status.app_id === null || status.since === null)
    return <p className="muted">No app in use</p>;
  const app = {
    app_id: status.app_id,
    name: status.app,
    category: status.category ?? "Other",
    seconds: status.today,
  };
  return (
    <>
      <p className="now-label">Now</p>
      <div className="now-app">
        <AppIcon app={app} />
        <p>{status.app}</p>
      </div>
      <p>{duration(status.today)} today</p>
      <p className="muted">This time: {duration(Date.now() / 1000 - status.since)}</p>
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
