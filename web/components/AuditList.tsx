import Link from "next/link";
import type { AuditListItem } from "@/lib/audit_contract";

const periodLabel = (a: AuditListItem) =>
  a.period.start === a.period.end ? a.period.start : `${a.period.start} – ${a.period.end}`;

export function AuditList({ audits }: { audits: AuditListItem[] | null }) {
  if (!audits) {
    return (
      <p className="au-empty" role="alert">
        Couldn’t reach the worklog daemon. Start it with <code>worklog daemon install</code>, then reload.
      </p>
    );
  }
  if (audits.length === 0) {
    return <p className="au-empty">No audits yet. Ask the assistant to check last week.</p>;
  }
  return (
    <ul className="au-list">
      {audits.map((a) => (
        <li key={a.id}>
          <Link href={`/audit/${a.id}`} prefetch={false}>
            <strong>{periodLabel(a)}</strong>
            <span>{a.period.kind.replace("_", " ")}</span>
            <span>
              {a.findings} findings · {a.open} open · {a.noted} noted
            </span>
          </Link>
        </li>
      ))}
    </ul>
  );
}
