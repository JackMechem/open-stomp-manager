// A bar at the top of the page while an update is on its way or waiting to be downloaded by hand.

import { ArrowSquareOutIcon, DownloadSimpleIcon, WarningIcon, XIcon } from "@phosphor-icons/react";
import { useAnnounce } from "../announce";
import { send, useStore } from "../store";
import Progress from "./Progress";
import "./UpdateBanner.css";

export default function UpdateBanner() {
  const u = useStore((s) => s.sections.update);
  // without the git hash
  const app = useStore((s) => s.sections.catalog?.appVersion?.split(" ")[0]);
  let text = "";
  let action: string | null = null;
  let progress: number | null = null;
  switch (u?.kind) {
    case "available":
      text = `Open Stomp Manager ${u.version} is out (you have ${app ?? "an older version"}).`;
      action = "Get it";
      break;
    case "downloading":
      text = `Downloading Open Stomp Manager ${u.version}…`;
      progress = u.percent;
      break;
    case "ready":
      text = `Open Stomp Manager ${u.version} installs and restarts when the pedal work in progress is done.`;
      break;
    case "installing":
      text = `Installing Open Stomp Manager ${u.version}…`;
      break;
    case "failed":
      text = u.message;
      action = "Releases";
      break;
  }
  const failed = u?.kind === "failed";
  useAnnounce(text, failed);
  if (!u || !text) return null;
  const dismissable = u.kind === "available" || failed;

  return (
    <div className={`update-banner ${failed ? "update-failed" : ""}`}>
      {failed ? <WarningIcon size={16} weight="fill" /> : <DownloadSimpleIcon size={16} weight="bold" />}
      <span className="update-text">{text}</span>
      {progress != null && (
        <Progress className="update-bar" label="Download" done={progress} total={100} />
      )}
      {action && (
        <button className="button button-small button-primary" onClick={() => send({ type: "openRelease" })}>
          <ArrowSquareOutIcon size={14} /> {action}
        </button>
      )}
      {dismissable && (
        <button className="update-close" title="Hide" onClick={() => send({ type: "dismissUpdate" })}>
          <XIcon size={14} />
        </button>
      )}
    </div>
  );
}
