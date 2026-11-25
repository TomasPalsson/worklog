import Link from "next/link";
import type { AuditListItem } from "@/lib/audit_contract";
import { DayIcon, FlagIcon } from "./icons";
import { shortDay } from "./Unbilled";

export const findingsLabel = (n: number) => `${n} finding${n === 1 ? "" : "s"}`;

export const periodLabel = (a: Pick<AuditListItem, "period">) =>
  a.period.start === a.period.end ? shortDay(a.period.start) : `${shortDay(a.period.start)} – ${shortDay(a.period.end)}`;

export function AuditList({ audits }: { audits: AuditListItem[] | null }) {
  if (!audits) {
    return (
      <div className="au-empty" role="alert">
        <FlagIcon size={20} />
        <p>
          Couldn’t reach the worklog daemon. Start it with <code>worklog daemon install</code>, then retry.
        </p>
        <Link className="au-back" href="/audit" prefetch={false}>
          Retry
        </Link>
      </div>
    );
  }
  if (audits.length === 0) {
    return (
      <p className="au-empty">
        <DayIcon size={20} />
        No audits yet. Ask the assistant to check last week.
      </p>
    );
  }
  return (
    <ul className="au-list">
      {audits.map((a) => (
        <li key={a.id}>
          <Link href={`/audit/${a.id}`} prefetch={false}>
            <strong>{periodLabel(a)}</strong>
            <span>{a.period.kind.replace("_", " ")}</span>
            <span>
              {findingsLabel(a.findings)} · {a.open} open · {a.noted} noted
            </span>
          </Link>
        </li>
      ))}
    </ul>
  );
}
