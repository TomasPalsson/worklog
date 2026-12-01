import Link from "next/link";
import type { AuditListItem } from "@/lib/audit_contract";
import { DayIcon, FlagIcon, LoggedIcon, NextIcon } from "./icons";
import { formatClock } from "@/lib/format";
import { shortDay } from "./Unbilled";

export const findingsLabel = (n: number) => `${n} finding${n === 1 ? "" : "s"}`;

export const periodLabel = (a: Pick<AuditListItem, "period">) =>
  a.period.start === a.period.end ? shortDay(a.period.start) : `${shortDay(a.period.start)} – ${shortDay(a.period.end)}`;

function createdLabel(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const day = [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((n, i) => String(n).padStart(i ? 2 : 4, "0")).join("-");
  return `Created ${shortDay(day)} ${formatClock(iso)}`;
}

const KIND_LABELS: Record<AuditListItem["period"]["kind"], string> = {
  day: "Daily audit",
  week: "Weekly audit",
  billing_period: "Billing period audit",
};

export const kindLabel = (a: Pick<AuditListItem, "period">) => KIND_LABELS[a.period.kind] ?? a.period.kind;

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
            <LoggedIcon size={18} />
            <strong>{periodLabel(a)}</strong>
            <span>{kindLabel(a)}</span>
            <span className="au-created">{createdLabel(a.created_at)}</span>
            <span className="au-list-counts">
              {findingsLabel(a.findings)} · {a.open} open · {a.noted} noted
            </span>
            <NextIcon size={16} />
          </Link>
        </li>
      ))}
    </ul>
  );
}
