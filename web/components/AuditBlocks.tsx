import Link from "next/link";
import { useState, type ReactNode } from "react";
import type { Finding } from "@/lib/audit_contract";
import { formatDuration, formatProjectPath, formatRange } from "@/lib/format";
import type { Block, TicketDetail } from "@/lib/types";

export type TicketBrief = Pick<TicketDetail, "key" | "summary" | "status" | "status_category" | "updated">;
export type AuditDetails = { blocks: Record<number, Block>; tickets: Record<string, TicketBrief> };

export const blockIdsOf = (f: Finding): number[] => [
  ...new Set([
    ...f.expect.map((e) => e.block_id),
    ...f.steps.flatMap((s) => ("block" in s && s.block.ref === "id" ? [s.block.id] : [])),
  ]),
];

export const proposedKeysOf = (f: Finding): string[] =>
  f.steps.flatMap((s) => (s.kind === "assign" && s.ticket?.ref === "key" ? [s.ticket.key] : []));

const KEY = /([A-Z][A-Z0-9]+-\d+)/;

/** Ticket keys never wrap mid-key (the hyphen is a break point). */
export function Keyed({ text }: { text: string }): ReactNode {
  return text.split(KEY).map((part, i) => (i % 2 ? <span key={i} className="au-key">{part}</span> : part));
}

type Change = { label: string; from: string; to: string };

/** Fields the finding's steps change on one block, in step order; a later step on the same field replaces the new value. */
function changesFor(b: Block, f: Finding, tickets: Record<string, TicketBrief>): Change[] {
  const out = new Map<string, Change>();
  const set = (label: string, from: string, to: string) => out.set(label, { label, from: out.get(label)?.from ?? from, to });
  const named = (key: string) => (tickets[key] ? `${key} ${tickets[key].summary}` : key);
  for (const s of f.steps) {
    if (!("block" in s) || s.block.ref !== "id" || s.block.id !== b.id) continue;
    const len = formatDuration(b.duration_seconds);
    switch (s.kind) {
      case "assign":
        set("Ticket", b.jira_issue ? named(b.jira_issue) : "none", !s.ticket ? "none" : s.ticket.ref === "key" ? named(s.ticket.key) : "the new ticket");
        break;
      case "describe":
        set("Text", b.description ?? "none", s.description);
        break;
      case "duration":
        set("Length", len, formatDuration(s.minutes * 60));
        break;
      case "split":
        set("Length", len, `${formatDuration(s.first_minutes * 60)} + ${formatDuration(b.duration_seconds - s.first_minutes * 60)}`);
        break;
      case "personal":
        set("Personal", b.is_personal ? "yes" : "no", s.is_personal ? "yes" : "no");
        break;
    }
  }
  return [...out.values()];
}

const words = (s: string) => new Set(s.toLowerCase().match(/[\p{L}\p{N}]{3,}/gu) ?? []);
const day = (iso: string) => iso.slice(0, 10);

/** Marks for the block's current ticket: done before the block's day, or a title with no word in common with the block. */
export function marksFor(b: Block, t: TicketBrief | undefined, blockDay: string): string[] {
  if (!t) return [];
  const marks: string[] = [];
  if (t.status_category === "done" && t.updated && day(t.updated) < blockDay) marks.push("Ticket was Done before this day");
  const own = words(`${b.description ?? ""} ${b.project ?? b.project_path ?? ""}`);
  if (![...words(t.summary)].some((w) => own.has(w))) marks.push("Ticket title shares no word with the block text or folder");
  return marks;
}

function BlockRow({ b, f, tickets }: { b: Block; f: Finding; tickets: Record<string, TicketBrief> }) {
  const t = b.jira_issue ? tickets[b.jira_issue] : undefined;
  const marks = marksFor(b, t, f.day);
  const changes = changesFor(b, f, tickets);
  const folder = b.project ?? (b.project_path ? formatProjectPath(b.project_path) : "No folder");
  return (
    <li className="au-block">
      <p className="au-block-head">
        <strong>{formatRange(b.started_at, b.ended_at)}</strong>
        <span>{formatDuration(b.duration_seconds)}</span>
        <span>{folder}</span>
        <span>{b.tempo_worklog_id ? "Synced to Tempo" : "Not synced to Tempo"}</span>
        <span>{b.is_personal ? "Personal" : "Work"}</span>
        <Link className="au-block-link" href={`/${f.day}/block/${b.id}`} aria-label={`Open ${formatRange(b.started_at, b.ended_at)} in the day view`}>
          Open day
        </Link>
      </p>
      <p className="au-block-line">
        {b.jira_issue ? <Keyed text={`${b.jira_issue}${t ? ` · ${t.summary}${t.status ? ` · ${t.status}` : ""}` : ""}`} /> : "No ticket"}
      </p>
      {marks.map((m) => (
        <p key={m} className="au-mark">
          {m}
        </p>
      ))}
      <p className="au-block-line">{b.description || "No text"}</p>
      {b.sources.length > 0 && <p className="au-block-line au-block-src">{b.sources.map((s) => `${s.source} ×${s.n}`).join(", ")}</p>}
      {changes.map((c) => (
        <p key={c.label} className="au-change">
          {c.label}: <del><Keyed text={c.from} /></del> → <ins><Keyed text={c.to} /></ins>
        </p>
      ))}
    </li>
  );
}

function BlockList({ f, details }: { f: Finding; details: AuditDetails | null }) {
  const blocks = blockIdsOf(f).map((id) => details?.blocks[id]);
  if (!details || blocks.some((b) => !b)) return <p className="au-block-line">Block details unavailable</p>;
  return (
    <ul className="au-blocks">
      {(blocks as Block[]).map((b) => (
        <BlockRow key={b.id} b={b} f={f} tickets={details.tickets} />
      ))}
    </ul>
  );
}

/** An applied finding keeps its blocks as the record, folded behind a disclosure. */
export function FindingBlocks({ f, details }: { f: Finding; details: AuditDetails | null }) {
  const [shown, setShown] = useState(false);
  if (blockIdsOf(f).length === 0) return null;
  if (f.status !== "applied")
    return (
      <>
        <p className="au-label">Blocks</p>
        <BlockList f={f} details={details} />
      </>
    );
  return (
    <>
      <button type="button" className="au-note-btn" aria-expanded={shown} aria-controls={`au-blocks-${f.id}`} onClick={() => setShown(!shown)}>
        {shown ? "Hide what changed" : "Show what changed"}
      </button>
      <div id={`au-blocks-${f.id}`} hidden={!shown}>
        {shown && <BlockList f={f} details={details} />}
      </div>
    </>
  );
}
