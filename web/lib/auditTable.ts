// Before / After rows for one finding's table (spec 029 amendment 2026-11-28). Pure: no React.
import type { BlockRef, Finding } from "./audit_contract";
import { type AuditDetails, blockIdsOf, lineTextKey, marksFor } from "./auditDetails";
import { formatDuration, formatRange } from "./format";

export type Cells = { time: boolean; length: boolean; ticket: boolean; text: boolean };

export type TRow = {
  blockId: number | null;
  added: boolean;
  time: string;
  length: string;
  ticket: string | null;
  text: string | null;
  personal: boolean;
  marks: string[];
  changed: Cells;
  /** A ticket-line text row: the text is shown in full, never clamped. */
  fullText: boolean;
  /** The ticket-line text is the generated one (no stored text). */
  generated: boolean;
  /** A line text that no longer matches what the audit saw. */
  staleText: boolean;
};

const NONE: Cells = { time: false, length: false, ticket: false, text: false };

type Work = {
  origin: number;
  blockId: number;
  start: string;
  end: string;
  seconds: number;
  ticket: string | null | undefined; // undefined = not known
  text: string | null | undefined;
  personal: boolean | undefined;
  added: boolean;
  touched: Cells;
};

const secondsBetween = (a: string, b: string) => Math.round((new Date(b).getTime() - new Date(a).getTime()) / 1000);
const plus = (iso: string, seconds: number) => new Date(new Date(iso).getTime() + seconds * 1000).toISOString();
const hoursOf = (s: number) => `${Number((s / 3600).toFixed(2))} h`;

/** The blocks as the audit recorded them: the fingerprint for time and ticket, the loaded block for the rest while the finding is open. */
function origins(f: Finding, d: AuditDetails | null): Work[] {
  const open = f.status === "open";
  return blockIdsOf(f).flatMap((id, origin) => {
    const fp = f.expect.find((e) => e.block_id === id);
    const b = d?.blocks[id];
    const start = fp?.started_at ?? b?.started_at;
    const end = fp?.ended_at ?? b?.ended_at;
    if (!start || !end) return [];
    return [
      {
        origin,
        blockId: id,
        start,
        end,
        seconds: open && b ? b.duration_seconds : secondsBetween(start, end),
        ticket: fp ? fp.jira_issue : b?.jira_issue,
        text: open && b ? (b.description ?? null) : undefined,
        personal: open && b ? b.is_personal : undefined,
        added: false,
        touched: { ...NONE },
      },
    ];
  });
}

/** Rows after the steps ran, in order; a split adds a row after its block and later steps may refer to either half. */
function simulate(f: Finding, base: Work[]): Work[] {
  const rows = base.map((r) => ({ ...r, touched: { ...r.touched } }));
  const halves = new Map<number, { head: Work; tail: Work }>();
  const find = (ref: BlockRef): Work | undefined =>
    ref.ref === "id" ? rows.find((r) => r.blockId === ref.id && !r.added) : halves.get(ref.step)?.[ref.ref === "split_head" ? "head" : "tail"];
  f.steps.forEach((s, i) => {
    if (!("block" in s)) return;
    const r = find(s.block);
    if (!r) return;
    switch (s.kind) {
      case "assign": {
        const n = s.ticket?.ref === "created" ? f.steps.slice(0, s.ticket.step).filter((x) => x.kind === "create_ticket").length : 0;
        r.ticket = !s.ticket ? null : s.ticket.ref === "key" ? s.ticket.key : (f.result?.created_keys[n] ?? "New ticket");
        r.touched.ticket = true;
        break;
      }
      case "describe":
        r.text = s.description;
        r.touched.text = true;
        break;
      case "duration":
        r.seconds = s.minutes * 60;
        r.end = plus(r.start, r.seconds);
        r.touched.time = r.touched.length = true;
        break;
      case "personal":
        r.personal = s.is_personal;
        r.touched.ticket = true;
        break;
      case "split": {
        const head = s.first_minutes * 60;
        const tail: Work = { ...r, start: plus(r.start, head), seconds: r.seconds - head, added: true, touched: { time: true, length: true, ticket: false, text: false } };
        r.end = plus(r.start, head);
        r.seconds = head;
        r.touched.time = r.touched.length = true;
        rows.splice(rows.indexOf(r) + 1, 0, tail);
        halves.set(i, { head: r, tail });
        break;
      }
    }
  });
  return rows;
}

function changedCells(r: Work, o: Work | undefined): Cells {
  if (!o) return { ...NONE };
  const known = (before: unknown, now: unknown, touched: boolean) => touched && (before === undefined || before !== now);
  return {
    time: r.start !== o.start || r.end !== o.end,
    length: r.seconds !== o.seconds,
    ticket: known(o.ticket, r.ticket, r.touched.ticket) || (o.personal !== undefined && o.personal !== r.personal),
    text: known(o.text, r.text, r.touched.text),
  };
}

function display(r: Work, d: AuditDetails | null, day: string, changed: Cells): TRow {
  const b = d?.blocks[r.blockId];
  const brief = r.ticket && d ? d.tickets[r.ticket] : undefined;
  return {
    blockId: r.blockId,
    added: r.added,
    time: formatRange(r.start, r.end),
    length: formatDuration(r.seconds),
    ticket: r.ticket ?? null,
    text: r.text ?? null,
    personal: r.personal === true,
    marks: b && brief ? marksFor(b, brief, day) : [],
    changed,
    fullText: false,
    generated: false,
    staleText: false,
  };
}

const line = (ticket: string | null, length: string, text: string | null): TRow => ({
  blockId: null,
  added: false,
  time: "—",
  length,
  ticket,
  text,
  personal: false,
  marks: [],
  changed: { time: false, length: true, ticket: false, text: false },
  fullText: false,
  generated: false,
  staleText: false,
});

/** Rows for steps that touch no block: scale picks, pins, a ticket to create. */
function lineRows(f: Finding, scale: string[]): TRow[] {
  const keys = f.result?.created_keys ?? [];
  let made = 0;
  return f.steps.flatMap((s): TRow[] => {
    switch (s.kind) {
      case "scale_day": {
        const picked = scale.length > 0 ? s.candidates.filter((k) => scale.includes(k)) : f.status === "open" ? [] : s.candidates;
        return picked.map((k) => line(k, "+ extra", null));
      }
      case "pin_hours": {
        const k = s.ticket.ref === "key" ? s.ticket.key : (keys[0] ?? "New ticket");
        return [line(k, s.seconds === null ? "no pin" : hoursOf(s.seconds), null)];
      }
      case "create_ticket":
        return [line(keys[made++] ?? "New ticket", "—", s.summary)];
      default:
        return [];
    }
  });
}

/** The ticket-line text rows (Before = what the audit saw, After = what apply sets); text is shown in full. */
function textRows(f: Finding, d: AuditDetails | null, side: "before" | "after"): TRow[] {
  return f.steps.flatMap((s): TRow[] => {
    if (s.kind !== "line_text") return [];
    const created = s.ticket.ref === "created" ? s.ticket.step : -1;
    const ticket =
      s.ticket.ref === "key" ? s.ticket.key : (f.result?.created_keys[f.steps.slice(0, created).filter((x) => x.kind === "create_ticket").length] ?? "New ticket");
    const was = s.was ?? "";
    const now = s.text.trim();
    const changed = now !== was;
    const text = side === "before" ? was : now;
    const current = d?.lineTexts[lineTextKey(s.day, ticket)];
    return [
      {
        ...line(ticket, "—", text || null),
        changed: { time: false, length: false, ticket: false, text: changed },
        fullText: true,
        generated: text === "",
        staleText: side === "before" && f.status === "open" && current !== undefined && current !== s.was,
      },
    ];
  });
}

export function tableFor(f: Finding, d: AuditDetails | null, scale: string[] = []): { before: TRow[]; after: TRow[]; missing: boolean } {
  const base = origins(f, d);
  const next = simulate(f, base);
  const flags = next.map((r) => changedCells(r, base[r.origin]));
  const struck = base.map((_, i) => {
    const c = { ...NONE };
    next.forEach((r, j) => {
      if (r.origin !== i) return;
      (Object.keys(c) as (keyof Cells)[]).forEach((k) => (c[k] = c[k] || flags[j][k]));
    });
    return c;
  });
  return {
    before: [...base.map((r, i) => display(r, d, f.day, struck[i])), ...textRows(f, d, "before")],
    after: [...next.map((r, i) => display(r, d, f.day, flags[i])), ...lineRows(f, scale), ...textRows(f, d, "after")],
    missing: blockIdsOf(f).some((id) => !d?.blocks[id]),
  };
}
