import { useState } from "react";
import { api } from "./api";

type State =
  | { step: "idle" | "checking" | "latest" }
  | { step: "available" | "installing"; version: string }
  | { step: "failed"; reason: string };

/** Looks for a newer version when asked to, never by itself. */
export function Updates({ version }: { version: string }) {
  const [state, setState] = useState<State>({ step: "idle" });

  async function check() {
    setState({ step: "checking" });
    try {
      const newer = await api.checkForUpdate();
      setState(newer === null ? { step: "latest" } : { step: "available", version: newer });
    } catch (e) {
      setState({ step: "failed", reason: String(e) });
    }
  }

  async function install(newer: string) {
    setState({ step: "installing", version: newer });
    try {
      // On success the installer closes and reopens the app, so nothing follows.
      await api.installUpdate();
    } catch (e) {
      setState({ step: "failed", reason: String(e) });
    }
  }

  const text = {
    idle: "Looks on GitHub for a newer version. Nothing about you or your usage is sent.",
    checking: "Checking…",
    latest: "You have the latest version.",
    available: "version" in state ? `Version ${state.version} is available.` : "",
    installing: "Downloading the update. The app will restart by itself…",
    failed:
      "reason" in state
        ? `That did not work. Check your internet connection and try again. (${state.reason})`
        : "",
  }[state.step];

  return (
    <section className="card">
      <h2>Updates</h2>
      <div className="setting">
        <span role="status">
          Version {version}
          <span className={state.step === "failed" ? "muted problem" : "muted"}>{text}</span>
        </span>
        {state.step === "available" ? (
          <button onClick={() => void install(state.version)}>Install and restart</button>
        ) : (
          <button
            disabled={state.step === "checking" || state.step === "installing"}
            onClick={() => void check()}
          >
            Check for updates
          </button>
        )}
      </div>
    </section>
  );
}
