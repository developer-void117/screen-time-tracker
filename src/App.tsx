import { useState, type CSSProperties } from "react";
import { api, type Status } from "./api";
import { AppIcon } from "./AppIcon";
import { OpenApp } from "./AppLink";
import { AppPage } from "./AppPage";
import { Apps } from "./Apps";
import { duration, isoDate } from "./format";
import { Icon } from "./icons";
import { SettingsPage } from "./SettingsPage";
import { Usage } from "./Usage";
import { usePolled } from "./usePolled";
import "./App.css";

const PAGES = ["Dashboard", "Today", "Apps", "Settings"] as const;
type Page = (typeof PAGES)[number];

/** What the window shows: a page, the last day on it (null is today), and an app opened on it. */
interface View {
  page: Page;
  end: string | null;
  app: number | null;
}

/** What is being recorded at this moment. */
function Now({ status }: { status: Status | null }) {
  if (!status) return null;
  if (status.error) return <p className="problem">Not saving: {status.error}</p>;
  if (!status.tracking) return <p>Tracking is paused</p>;
  if (status.viewing) {
    return <p className="muted">Looking at your screen time. This counts as idle.</p>;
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
  const [view, setView] = useState<View>({ page: "Dashboard", end: null, app: null });
  const { page, end, app } = view;
  const status = usePolled(api.status);

  function show(next: View) {
    setView(next);
    window.scrollTo(0, 0);
  }
  const usage = {
    end,
    setEnd: (day: string | null) => setView({ ...view, end: day }),
    openDay,
  };
  function openDay(date: string) {
    show({ page: "Today", end: date === isoDate(new Date()) ? null : date, app: null });
  }

  return (
    <div className="layout">
      <aside>
        <div className="brand">
          <img src="/icon.svg" alt="" width={32} height={32} />
          <span>Screen Time</span>
        </div>
        <nav style={{ "--page-index": PAGES.indexOf(page) } as CSSProperties}>
          {PAGES.map((p) => (
            <button
              key={p}
              className="tab"
              title={p}
              aria-current={p === page ? "page" : undefined}
              onClick={() => show({ page: p, end: null, app: null })}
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
        <OpenApp value={(id) => show({ ...view, app: id })}>
          <div className="page" key={`${page} ${app}`}>
            {app !== null ? (
              <AppPage appId={app} back={() => show({ ...view, app: null })} openDay={openDay} />
            ) : (
              <>
                {page === "Dashboard" && <Usage key="week" range="week" {...usage} />}
                {page === "Today" && <Usage key="day" range="day" {...usage} />}
                {page === "Apps" && <Apps />}
                {page === "Settings" && <SettingsPage onChange={() => void status.reload()} />}
              </>
            )}
          </div>
        </OpenApp>
      </main>
    </div>
  );
}
