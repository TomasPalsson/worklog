import Link from "next/link";
import type { ReactNode } from "react";
import type { Finding } from "@/lib/audit_contract";
import { type AuditDetails, blockIdsOf } from "@/lib/auditDetails";
import { type Cells, type TRow, tableFor } from "@/lib/auditTable";
import { formatProjectPath } from "@/lib/format";

const KEY = /([A-Z][A-Z0-9]+-\d+)/;

/** Ticket keys never wrap mid-key (the hyphen is a break point). */
export function Keyed({ text }: { text: string }): ReactNode {
  return text.split(KEY).map((part, i) => (i % 2 ? <span key={i} className="au-key">{part}</span> : part));
}

const FULL = { whiteSpace: "normal", overflowWrap: "anywhere" } as const;

const COLUMNS = ["Time", "Length", "Ticket", "Text"] as const;
const SHORT_MARK = (m: string) => (m.includes("Done") ? "Done before" : "No shared word");

type Side = "before" | "after";

function cellClass(side: Side, changed: boolean) {
  return changed ? (side === "after" ? "au-chg" : "au-old") : "au-same";
}

function TicketCell({ r, side, tickets }: { r: TRow; side: Side; tickets: AuditDetails["tickets"] }) {
  const title = r.ticket ? tickets[r.ticket]?.summary : undefined;
  return (
    <>
      <div className="au-tk">
        {r.ticket ? <span className="au-key">{r.ticket}</span> : <span className="au-tn">No ticket</span>}
        {r.personal && <span className="au-tag">Personal</span>}
        {side === "before" &&
          r.marks.map((m) => (
            <span key={m} className="au-tag au-tag--warn" title={m}>
              {SHORT_MARK(m)}
            </span>
          ))}
      </div>
      {title && (
        <span className="au-tt au-tt--sub" title={title}>
          {title}
        </span>
      )}
    </>
  );
}

function Row({ r, side, day, tickets }: { r: TRow; side: Side; day: string; tickets: AuditDetails["tickets"] }) {
  const c = (k: keyof Cells) => ({ className: cellClass(side, r.changed[k]) });
  const flag = (k: keyof Cells) => side === "after" && r.changed[k] && <span className="sr-only">changed: </span>;
  return (
    <tr className={r.added ? "au-added" : undefined}>
      <td data-label="Time" {...c("time")}>
        {r.added && (
          <>
            <span className="au-plus" aria-hidden="true">+</span>
            <span className="sr-only">new row: </span>
          </>
        )}
        {flag("time")}
        {side === "before" && r.blockId !== null ? (
          <Link className="au-block-link" href={`/${day}/block/${r.blockId}`} aria-label={`Open ${r.time} in the day view`}>
            {r.time}
          </Link>
        ) : (
          r.time
        )}
      </td>
      <td data-label="Length" {...c("length")}>
        {flag("length")}
        {r.length}
      </td>
      <td data-label="Ticket" {...c("ticket")}>
        {flag("ticket")}
        <TicketCell r={r} side={side} tickets={tickets} />
      </td>
      <td data-label="Text" {...c("text")}>
        {flag("text")}
        {r.generated ? (
          <span className="au-tn">generated text</span>
        ) : r.text && r.fullText ? (
          <span style={FULL}>{r.text}</span>
        ) : r.text ? (
          <span className="au-tt" title={r.text}>{r.text}</span>
        ) : (
          "—"
        )}
        {r.staleText && <span className="au-tag au-tag--warn">changed since audit</span>}
      </td>
    </tr>
  );
}

function Table({ side, rows, day, tickets }: { side: Side; rows: TRow[]; day: string; tickets: AuditDetails["tickets"] }) {
  const name = side === "before" ? "Before" : "After";
  return (
    <>
      <p className="au-label" aria-hidden="true">
        {name}
      </p>
      <table className={`au-tbl au-tbl--${side}`}>
        <caption className="sr-only">{name}</caption>
        <thead>
          <tr>
            {COLUMNS.map((h) => (
              <th key={h} scope="col" className={`au-c-${h.toLowerCase()}`}>
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <Row key={i} r={r} side={side} day={day} tickets={tickets} />
          ))}
        </tbody>
      </table>
    </>
  );
}

/** One Before / After table for the finding; the same table before applying and as the record after. */
export function FindingTable({ f, details, scale }: { f: Finding; details: AuditDetails | null; scale: string[] }) {
  const { before, after, missing } = tableFor(f, details, scale);
  const tickets = details?.tickets ?? {};
  const fix = f.steps.length > 0;
  return (
    <>
      {before.length > 0 && <Table side="before" rows={before} day={f.day} tickets={tickets} />}
      {fix && after.length > 0 && <Table side="after" rows={after} day={f.day} tickets={tickets} />}
      {missing && <p className="au-block-line">Block details unavailable</p>}
    </>
  );
}

/** Evidence and what the table leaves out (folder, sources, Tempo state, marks) behind one disclosure. */
export function FindingWhy({ f, details }: { f: Finding; details: AuditDetails | null }) {
  const blocks = blockIdsOf(f).flatMap((id) => (details?.blocks[id] ? [details.blocks[id]] : []));
  const marks = tableFor(f, details).before.flatMap((r) => r.marks);
  if (f.evidence.length === 0 && blocks.length === 0) return null;
  return (
    <details className="au-why">
      <summary>Why</summary>
      {f.evidence.length > 0 && (
        <>
          <p className="au-label">Evidence</p>
          <ul className="au-evidence">
            {f.evidence.map((e, i) => (
              <li key={i}>{e}</li>
            ))}
          </ul>
        </>
      )}
      {marks.map((m) => (
        <p key={m} className="au-mark">
          {m}
        </p>
      ))}
      {blocks.length > 0 && (
        <ul className="au-facts">
          {blocks.map((b) => (
            <li key={b.id}>
              <span>{b.project ?? (b.project_path ? formatProjectPath(b.project_path) : "No folder")}</span>
              {b.sources.length > 0 && <span>{b.sources.map((s) => `${s.source} ×${s.n}`).join(", ")}</span>}
              <span>{b.tempo_worklog_id ? "Synced to Tempo" : "Not synced to Tempo"}</span>
              <span>{b.is_personal ? "Personal" : "Work"}</span>
            </li>
          ))}
        </ul>
      )}
    </details>
  );
}
