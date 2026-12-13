// "‹ Modules", "‹ Back": the way back from a page that isn't one of the top bar's (an effect's page, Status &
// Backup, Install Firmware), above its title.

import { CaretLeftIcon } from "@phosphor-icons/react";

export default function BackLink({ label, title, disabled, onClick }: { label: string; title?: string; disabled?: boolean; onClick: () => void }) {
  return (
    <nav className="back-link" aria-label="Back">
      <button title={title} disabled={disabled} onClick={onClick}>
        <CaretLeftIcon size={13} weight="bold" /> {label}
      </button>
    </nav>
  );
}
