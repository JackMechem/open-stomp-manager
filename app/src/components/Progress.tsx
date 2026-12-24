/** A progress bar, for the eye and for screen readers. Without a `total` it only shows that something is going on. */
export default function Progress({ label, done, total, className = "progress" }: { label: string; done?: number; total?: number; className?: string }) {
  const known = done != null && total != null;
  const percent = known ? (total > 0 ? Math.round(Math.min(100, (done / total) * 100)) : 0) : undefined;
  return (
    <div className={`${className} ${known ? "" : "progress-busy"}`} role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
      <span style={known ? { width: `${total > 0 ? Math.min(100, (done / total) * 100) : 0}%` } : undefined} />
    </div>
  );
}
