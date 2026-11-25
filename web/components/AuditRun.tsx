"use client";

import { useState } from "react";
import { saveAuditNote } from "@/app/actions-audit";
import { type Audit, type BlockFingerprint, type BlockRef, type Finding, type Step, type TicketRef, TARGET_DAY_SECONDS } from "@/lib/audit_contract";
import { formatRange } from "@/lib/format";
import { shortDay } from "./Unbilled";

const hours = (s: number) => `${Number((s / 3600).toFixed(2))}`;

type Ctx = { steps: Step[]; expect: BlockFingerprint[] };

function blockId(b: BlockRef, steps: Step[]): number | null {
  if (b.ref === "id") return b.id;
  const origin = steps[b.step];
  return origin && "block" in origin ? blockId(origin.block, steps) : null;
}

function block(b: BlockRef, { steps, expect }: Ctx): string {
  const id = blockId(b, steps);
  const fp = expect.find((e) => e.block_id === id);
  const named = id === null ? `the split in step ${b.ref === "id" ? "?" : b.step}` : `block ${id}`;
  const when = fp ? ` (${formatRange(fp.started_at, fp.ended_at)})` : "";
  if (b.ref === "id") return `${named}${when}`;
  return `the ${b.ref === "split_head" ? "first" : "second"} part of ${named}${when}`;
}

function ticket(t: TicketRef): string {
  return t.ref === "key" ? t.key : `the ticket from step ${t.step}`;
}

const upper = (s: string) => s[0].toUpperCase() + s.slice(1);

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
        ? `Remove the pin on ${ticket(s.ticket)} for ${s.day}`
        : `Pin ${hours(s.seconds)} h on ${ticket(s.ticket)} for ${s.day}`;
    case "create_ticket":
      return `Create ticket “${s.summary}”`;
    case "scale_day":
      return `Scale ${s.day} to ${hours(TARGET_DAY_SECONDS)} h across ${s.candidates.join(", ")}`;
  }
}

function NoteBox({ finding }: { finding: Finding }) {
  const [value, setValue] = useState(finding.note ?? "");
  const [saved, setSaved] = useState(finding.note ?? "");
  const [error, setError] = useState<string | null>(null);

  async function save() {
    if (value === saved) return;
    const r = await saveAuditNote(finding.id, value);
    if (r.ok) {
      setSaved(value);
      setError(null);
    } else {
      setError(r.error);
    }
  }

  return (
    <div className="au-note">
      <label htmlFor={`au-note-${finding.id}`}>Note</label>
      <textarea
        id={`au-note-${finding.id}`}
        value={value}
        rows={2}
        onChange={(e) => setValue(e.target.value)}
        onBlur={save}
      />
      {error && (
        <p className="au-error" role="alert">
          Couldn’t save the note: {error}
        </p>
      )}
    </div>
  );
}

function FindingCard({ f }: { f: Finding }) {
  return (
    <li className="au-finding">
      <div className="au-finding-head">
        <h3>{f.title}</h3>
        <span className="au-check">{f.check}</span>
        <span className={`au-chip au-chip--${f.status}`}>{f.status}</span>
      </div>
      {f.evidence.length > 0 && (
        <ul className="au-evidence">
          {f.evidence.map((e, i) => (
            <li key={i}>{e}</li>
          ))}
        </ul>
      )}
      {f.steps.length > 0 && (
        <ol className="au-steps">
          {f.steps.map((s, i) => (
            <li key={i}>{describeStep(s, f.steps, f.expect)}</li>
          ))}
        </ol>
      )}
      {f.error && <p className="au-error">{f.error}</p>}
      <NoteBox finding={f} />
    </li>
  );
}

export function AuditRun({ audit }: { audit: Audit }) {
  if (audit.findings.length === 0) return <p className="au-empty">Nothing to flag in this period.</p>;
  const days = [...new Set(audit.findings.map((f) => f.day))].sort();
  return (
    <>
      {days.map((day) => (
        <section key={day} className="au-day">
          <h2>{shortDay(day)}</h2>
          <ul className="au-findings">
            {audit.findings
              .filter((f) => f.day === day)
              .map((f) => (
                <FindingCard key={f.id} f={f} />
              ))}
          </ul>
        </section>
      ))}
    </>
  );
}
