"use client";

import { useEffect, useState } from "react";
import { ApplyBar, ApproveRow, type Approval, Result, useApply } from "./AuditApply";
import { saveAuditNote } from "@/app/actions-audit";
import {
  type ApplyItem,
  type Audit,
  type BlockFingerprint,
  type BlockRef,
  type CheckId,
  type Finding,
  type Step,
  type TicketRef,
  TARGET_DAY_SECONDS,
} from "@/lib/audit_contract";
import { formatRange } from "@/lib/format";
import { findingsLabel } from "./AuditList";
import { DayIcon, FlagIcon, LoggedIcon, RefreshIcon, TasksIcon } from "./icons";
import { shortDay } from "./Unbilled";

const hours = (s: number) => `${Number((s / 3600).toFixed(2))}`;

type Ctx = { steps: Step[]; expect: BlockFingerprint[] };

function blockId(b: BlockRef, steps: Step[]): number | null {
  if (b.ref === "id") return b.id;
  const origin = steps[b.step];
  return origin && "block" in origin ? blockId(origin.block, steps) : null;
}

function block(b: BlockRef, { steps, expect }: Ctx): string {
  if (b.ref === "id") return withTime(`block ${b.id}`, b.id, expect);
  const id = blockId(b, steps);
  const half = b.ref === "split_head" ? "first" : "second";
  const of = id === null ? `the split in step ${b.step + 1}` : withTime(`block ${id}`, id, expect);
  return `the ${half} part of ${of}`;
}

function withTime(label: string, id: number, expect: BlockFingerprint[]): string {
  const fp = expect.find((e) => e.block_id === id);
  return fp ? formatRange(fp.started_at, fp.ended_at) : label;
}

function ticket(t: TicketRef): string {
  return t.ref === "key" ? t.key : `the ticket from step ${t.step + 1}`;
}

const upper = (s: string) => s[0].toUpperCase() + s.slice(1);

const CHECK_LABELS: Record<CheckId, string> = {
  wrong_ticket: "Wrong ticket",
  text_mismatch: "Text doesn’t match the work",
  ignored_folder_leak: "Ignored folder leaked in",
  day_not_8h: "Day isn’t 8 h",
  big_unassigned: "Large unassigned block",
  mixed_block: "Mixed block",
  weird_text: "Odd text",
  other_customer_text: "Another customer’s text",
  short_text: "Text too short",
  internal_leak_text: "Internal detail in text",
  not_icelandic: "Not in Icelandic",
  done_ticket: "Ticket already done",
  account_folder_mismatch: "Account and folder differ",
  over_estimate: "Over-estimated",
  odd_hours: "Odd hours",
  double_counted: "Double counted",
  pin_far_from_blocks: "Pin far from the blocks",
  jira_time_elsewhere: "Jira time logged elsewhere",
  absence_rule: "Absence rule",
  billable_room: "Room for more billable time",
  personal_misclassified: "Personal misclassified",
};

const STATUS_ICON = { applied: LoggedIcon, failed: FlagIcon, stale: RefreshIcon, open: TasksIcon } as const;

export function describeStep(s: Step, steps: Step[] = [], expect: BlockFingerprint[] = []): string {
  const c = { steps, expect };
  switch (s.kind) {
    case "assign":
      return s.ticket
        ? upper(`move ${block(s.block, c)} to ${ticket(s.ticket)}`)
        : upper(`take ${block(s.block, c)} off its ticket`);
    case "split":
      return upper(`split ${block(s.block, c)} after ${s.first_minutes} min`);
    case "duration":
      return upper(`make ${block(s.block, c)} ${s.minutes} min long`);
    case "describe":
      return upper(`describe ${block(s.block, c)} as “${s.description}”`);
    case "personal":
      return upper(`mark ${block(s.block, c)} ${s.is_personal ? "personal" : "as work"}`);
    case "pin_hours":
      return s.seconds === null
        ? `Remove the pin on ${ticket(s.ticket)} for ${shortDay(s.day)}`
        : `Pin ${hours(s.seconds)} h on ${ticket(s.ticket)} for ${shortDay(s.day)}`;
    case "create_ticket":
      return `Create ticket “${s.summary}”`;
    case "scale_day":
      return `Scale ${shortDay(s.day)} to ${hours(TARGET_DAY_SECONDS)} h across ${s.candidates.join(", ")}`;
  }
}

const SAVED_MS = 2000;

type SaveState = "idle" | "saving" | "saved";

function SaveStatus({ state }: { state: SaveState }) {
  return (
    <span className={`au-save${state === "saved" ? " au-save--saved" : ""}`} aria-live="polite">
      {state === "saving" ? "Saving…" : state === "saved" ? "Saved" : ""}
    </span>
  );
}

function NoteCollapsed({ saved, state, onOpen }: { saved: string; state: SaveState; onOpen: () => void }) {
  return (
    <div className="au-note au-note--in">
      <div className="au-preview-row">
        {saved && <p className="au-preview">{saved}</p>}
        <SaveStatus state={state} />
      </div>
      <button type="button" className="au-note-btn" onClick={onOpen}>
        {saved ? "Edit note" : "Add note"}
      </button>
    </div>
  );
}

function NoteError({ error, onRetry }: { error: string; onRetry: () => void }) {
  return (
    <p className="au-error" role="alert">
      <FlagIcon size={14} />
      Couldn’t save the note: {error}
      <button type="button" className="au-note-btn" onClick={onRetry}>
        Retry
      </button>
    </p>
  );
}

function NoteBox({ finding, onSaved }: { finding: Finding; onSaved: (note: string) => void }) {
  const [value, setValue] = useState(finding.note ?? "");
  const [saved, setSaved] = useState(finding.note ?? "");
  const [open, setOpen] = useState(false);
  const [state, setState] = useState<SaveState>("idle");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (state !== "saved") return;
    const t = setTimeout(() => setState("idle"), SAVED_MS);
    return () => clearTimeout(t);
  }, [state]);

  async function save(): Promise<boolean> {
    if (value === saved) return true;
    setState("saving");
    const r = await saveAuditNote(finding.id, value);
    if (r.ok) {
      setSaved(value);
      onSaved(value);
      setError(null);
      setState("saved");
      return true;
    }
    setError(r.error);
    setState("idle");
    return false;
  }

  async function blur() {
    if (await save()) setOpen(false);
  }

  if (!open) return <NoteCollapsed saved={saved} state={state} onOpen={() => setOpen(true)} />;

  return (
    <div className="au-note au-note--in">
      <div className="au-note-head">
        <label htmlFor={`au-note-${finding.id}`}>Note</label>
        <SaveStatus state={state} />
      </div>
      <textarea
        id={`au-note-${finding.id}`}
        value={value}
        rows={2}
        autoFocus
        onChange={(e) => {
          setValue(e.target.value);
          setState("idle");
        }}
        onBlur={blur}
      />
      {error && <NoteError error={error} onRetry={save} />}
    </div>
  );
}

function FindingCard({
  f,
  note,
  onNote,
  approval,
}: {
  f: Finding;
  note: string | null;
  onNote: (note: string) => void;
  approval: Approval;
}) {
  const Icon = STATUS_ICON[f.status];
  const label = CHECK_LABELS[f.check as CheckId] ?? f.check;
  return (
    <li className="au-finding">
      <div className="au-finding-head">
        <h3>{f.title}</h3>
        <span className="au-check" title={f.check}>
          {label}
          {label !== f.check && <span className="sr-only"> ({f.check})</span>}
        </span>
        <span className={`au-chip au-chip--${f.status}`}>
          <Icon size={14} />
          {f.status[0].toUpperCase() + f.status.slice(1)}
        </span>
      </div>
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
      {f.steps.length > 0 && (
        <>
          <p className="au-label">Fix</p>
          <ol className="au-steps">
            {f.steps.map((s, i) => (
              <li key={i}>{describeStep(s, f.steps, f.expect)}</li>
            ))}
          </ol>
        </>
      )}
      {f.status === "stale" ? (
        <p className="au-error">
          <FlagIcon size={14} />
          Changed since the audit — ask in chat. The blocks were edited after this audit ran, so nothing was applied.
        </p>
      ) : (
        f.error && (
          <p className="au-error">
            <FlagIcon size={14} />
            {f.error}
          </p>
        )
      )}
      {(f.status === "applied" || f.status === "failed") && <Result f={f} />}
      <ApproveRow f={f} noted={Boolean(note)} a={approval} />
      <NoteBox finding={f} onSaved={onNote} />
    </li>
  );
}

export function AuditRun({ audit: initial }: { audit: Audit }) {
  const apply = useApply(initial);
  const { audit, noteOf, setNotes, optedOut, flip, scale, setScale, toggle } = apply;

  if (audit.findings.length === 0) {
    return (
      <p className="au-empty">
        <DayIcon size={20} />
        Nothing to flag in this period.
      </p>
    );
  }
  const forDay = (day: string) => audit.findings.filter((f) => f.day === day);
  const days = [...new Set(audit.findings.map((f) => f.day))].sort();
  return (
    <>
      {days.map((day) => (
        <section key={day} className="au-day">
          <div className="au-day-head">
            <h2>{shortDay(day)}</h2>
            <span>{findingsLabel(forDay(day).length)}</span>
          </div>
          <ul className="au-findings">
            {forDay(day).map((f) => (
              <FindingCard
                key={f.id}
                f={f}
                note={noteOf(f)}
                onNote={(n) => setNotes((m) => ({ ...m, [f.id]: n }))}
                approval={{
                  ticked: !optedOut.has(f.id),
                  onTick: () => flip(f.id),
                  scale: scale[f.id] ?? [],
                  onScale: (k) => setScale((m) => ({ ...m, [f.id]: toggle(m[f.id] ?? [], k) })),
                }}
              />
            ))}
          </ul>
        </section>
      ))}
      <ApplyBar a={apply} />
    </>
  );
}
