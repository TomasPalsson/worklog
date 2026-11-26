"use client";

import Link from "next/link";
import { useState, type ReactNode } from "react";
import type { Finding } from "@/lib/audit_contract";
import { formatDuration, formatProjectPath, formatRange } from "@/lib/format";
import { type AuditDetails, blockIdsOf, marksFor, type TicketBrief } from "@/lib/auditDetails";
import type { Block } from "@/lib/types";

const KEY = /([A-Z][A-Z0-9]+-\d+)/;

/** Ticket keys never wrap mid-key (the hyphen is a break point). */
export function Keyed({ text }: { text: string }): ReactNode {
  return text.split(KEY).map((part, i) => (i % 2 ? <span key={i} className="au-key">{part}</span> : part));
}

type Change = { label: string; from: string | undefined; to: string };

/** What the block was when the audit ran: the live block while the finding is open, else the fingerprint (the live block already has the fix). Unknown fields are undefined. */
function oldFields(b: Block, f: Finding) {
  if (f.status === "open") return { ticket: b.jira_issue, seconds: b.duration_seconds as number | undefined, text: b.description ?? "none", personal: b.is_personal ? "yes" : "no" };
  const fp = f.expect.find((e) => e.block_id === b.id);
  const seconds = fp ? (new Date(fp.ended_at).getTime() - new Date(fp.started_at).getTime()) / 1000 : undefined;
  return { ticket: fp?.jira_issue, seconds, text: undefined, personal: undefined, known: Boolean(fp) };
}

/** Fields the finding's steps change on one block, in step order; a later step on the same field replaces the new value. */
function changesFor(b: Block, f: Finding, tickets: Record<string, TicketBrief>): Change[] {
  const out = new Map<string, Change>();
  const set = (label: string, from: string | undefined, to: string) => out.set(label, { label, from: out.has(label) ? out.get(label)?.from : from, to });
  const named = (key: string) => (tickets[key] ? `${key} ${tickets[key].summary}` : key);
  const old = oldFields(b, f);
  const oldTicket = "known" in old && !old.known ? undefined : old.ticket ? named(old.ticket) : "none";
  const len = old.seconds === undefined ? undefined : formatDuration(old.seconds);
  for (const s of f.steps) {
    if (!("block" in s) || s.block.ref !== "id" || s.block.id !== b.id) continue;
    switch (s.kind) {
      case "assign":
        set("Ticket", oldTicket, !s.ticket ? "none" : s.ticket.ref === "key" ? named(s.ticket.key) : "the new ticket");
        break;
      case "describe":
        set("Text", old.text, s.description);
        break;
      case "duration":
        set("Length", len, formatDuration(s.minutes * 60));
        break;
      case "split": {
        const rest = old.seconds === undefined ? "the rest" : formatDuration(old.seconds - s.first_minutes * 60);
        set("Length", len, `${formatDuration(s.first_minutes * 60)} + ${rest}`);
        break;
      }
      case "personal":
        set("Personal", old.personal, s.is_personal ? "yes" : "no");
        break;
    }
  }
  return [...out.values()];
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="au-field">
      <dt>{label}</dt>
      <dd>{children}</dd>
    </div>
  );
}

function BlockRow({ b, f, tickets }: { b: Block; f: Finding; tickets: Record<string, TicketBrief> }) {
  const t = b.jira_issue ? tickets[b.jira_issue] : undefined;
  const oldKey = f.status === "open" ? b.jira_issue : f.expect.find((e) => e.block_id === b.id)?.jira_issue;
  const marks = marksFor(b, oldKey ? tickets[oldKey] : undefined, f.day);
  const changes = changesFor(b, f, tickets);
  const folder = b.project ?? (b.project_path ? formatProjectPath(b.project_path) : "No folder");
  const range = formatRange(b.started_at, b.ended_at);
  return (
    <li className="au-block">
      <dl className="au-fields">
        <Field label="Time">
          <strong>{range}</strong>
          <span className="au-dur">{formatDuration(b.duration_seconds)}</span>
          <Link className="au-block-link" href={`/${f.day}/block/${b.id}`} aria-label={`Open ${range} in the day view`}>
            Open day
          </Link>
        </Field>
        <Field label="Folder">{folder}</Field>
        <Field label="Ticket">
          {b.jira_issue ? <Keyed text={`${b.jira_issue}${t ? ` · ${t.summary}${t.status ? ` · ${t.status}` : ""}` : ""}`} /> : "No ticket"}
        </Field>
        <Field label="Text">{b.description || "No text"}</Field>
        {b.sources.length > 0 && <Field label="From">{b.sources.map((s) => `${s.source} ×${s.n}`).join(", ")}</Field>}
        <Field label="Tempo">{b.tempo_worklog_id ? "Synced to Tempo" : "Not synced to Tempo"}</Field>
        <Field label="Type">{b.is_personal ? "Personal" : "Work"}</Field>
      </dl>
      {marks.map((m) => (
        <p key={m} className="au-mark">
          {m}
        </p>
      ))}
      {changes.map((c) => (
        <p key={c.label} className="au-change">
          {c.label}:{" "}
          {c.from === undefined ? (
            <span className="au-now">now</span>
          ) : (
            <>
              <del><Keyed text={c.from} /></del> →
            </>
          )}{" "}
          <ins><Keyed text={c.to} /></ins>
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
