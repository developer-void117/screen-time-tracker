import { useState } from "react";
import { api, type Status } from "./api";
import { Apps } from "./Apps";
import { duration } from "./format";
import { SettingsPage } from "./SettingsPage";
import { colour } from "./StackedBars";
import { Usage } from "./Usage";
import { usePolled } from "./usePolled";
import "./App.css";

const PAGES = ["Dashboard", "Today", "Apps", "Settings"] as const;
type Page = (typeof PAGES)[number];

function Now({ status }: { status: Status | null }) {
  if (!status) return null;
  if (status.error) return <span className="problem">Not saving: {status.error}</span>;
  if (!status.tracking) return <span>Paused</span>;
  if (!status.app || status.since === null) return <span>Now: no app in use</span>;
  return (
    <span>
      {status.category && (
        <span className="swatch" style={{ background: colour(status.category) }} />
      )}{" "}
      Now: <b>{status.app}</b> for {duration(Date.now() / 1000 - status.since)}
    </span>
  );
}

export default function App() {
  const [page, setPage] = useState<Page>("Dashboard");
  const status = usePolled(api.status);

  return (
    <>
      <header>
        <nav>
          {PAGES.map((p) => (
            <button
              key={p}
              className="tab"
              aria-current={p === page ? "page" : undefined}
              onClick={() => setPage(p)}
            >
              {p}
            </button>
          ))}
        </nav>
        <div className="now">
          <Now status={status.data} />
        </div>
      </header>
      <main>
        {page === "Dashboard" && <Usage key="week" range="week" />}
        {page === "Today" && <Usage key="day" range="day" />}
        {page === "Apps" && <Apps />}
        {page === "Settings" && <SettingsPage onChange={() => void status.reload()} />}
      </main>
    </>
  );
}
