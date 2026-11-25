import { useEffect, useState } from "react";
import { applyAudit } from "@/app/actions-audit";
import type { ApplyItem, Audit, Finding } from "@/lib/audit_contract";
import { doneLines } from "./auditWords";
import { FlagIcon, LoggedIcon, TasksIcon } from "./icons";

export type Approval = {
  ticked: boolean;
  onTick: () => void;
  scale: string[];
  onScale: (key: string) => void;
  pick: boolean;
};

export function Result({ f, scale }: { f: Finding; scale: string[] }) {
  const lines = doneLines(f, scale);
  if (lines.length === 0) return null;
  return (
    <ul className={f.status === "applied" ? "au-result" : "au-result au-result--kept"} aria-label={f.status === "applied" ? "Done" : "Done before it stopped"}>
      {lines.map((l, i) => (
        <li key={i}>
          {f.status === "applied" && <LoggedIcon size={14} />}
          {l}
        </li>
      ))}
    </ul>
  );
}

/** Ticket title from the finding's own evidence ("KEY: title"), when it carries one. */
const titleOf = (f: Finding, key: string) =>
  f.evidence.find((e) => e.startsWith(`${key}: `))?.slice(key.length + 2);

export function ApproveRow({ f, noted, a }: { f: Finding; noted: boolean; a: Approval }) {
  if (f.status !== "open") return null;
  if (f.steps.length === 0)
    return (
      <p className="au-handled">
        <TasksIcon size={14} />
        No automatic fix — info only
      </p>
    );
  if (noted)
    return (
      <p className="au-handled">
        <TasksIcon size={14} />
        Has a note — handled in chat
      </p>
    );
  return (
    <div className="au-approve">
      <label>
        <input type="checkbox" checked={a.ticked} onChange={a.onTick} aria-label={`Approve ${f.title}`} />
        Approve
      </label>
      {f.steps.map((s, i) =>
        s.kind === "scale_day" ? (
          <fieldset key={i} className="au-scale">
            <legend>Give the extra time to:</legend>
            {s.candidates.map((k) => (
              <label key={k}>
                <input
                  type="checkbox"
                  checked={a.scale.includes(k)}
                  onChange={() => a.onScale(k)}
                  aria-label={`Give extra time to ${k}`}
                />
                {k}
                {titleOf(f, k) && <span className="au-scale-title">{titleOf(f, k)}</span>}
              </label>
            ))}
            {a.ticked && a.pick && <span className="au-pick">Pick at least one ticket</span>}
          </fieldset>
        ) : null,
      )}
    </div>
  );
}

export function useApply(initial: Audit) {
  const [audit, setAudit] = useState(initial);
  const [notes, setNotes] = useState<Record<number, string>>({});
  const [optedOut, setOptedOut] = useState<Set<number>>(new Set());
  const [scale, setScale] = useState<Record<number, string[]>>({});
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [outcome, setOutcome] = useState<{ text: string; focusId: number } | null>(null);

  useEffect(() => {
    if (!outcome) return;
    const el = document.getElementById(`au-f-${outcome.focusId}`);
    el?.focus();
    el?.scrollIntoView?.({ block: "nearest" });
  }, [outcome]);

  const noteOf = (f: Finding) => (f.id in notes ? notes[f.id] : f.note);
  const applicable = audit.findings.filter((f) => f.status === "open" && f.steps.length > 0 && !noteOf(f));
  const needsPick = (f: Finding) =>
    f.steps.some((s) => s.kind === "scale_day") &&
    !f.steps.some((s) => s.kind === "scale_day" && s.candidates.some((k) => (scale[f.id] ?? []).includes(k)));
  const approved = applicable.filter((f) => !optedOut.has(f.id) && !needsPick(f));

  const toggle = <T,>(list: T[], v: T) => (list.includes(v) ? list.filter((x) => x !== v) : [...list, v]);
  const flip = (id: number) =>
    setOptedOut((o) => {
      const n = new Set(o);
      if (!n.delete(id)) n.add(id);
      return n;
    });

  async function apply() {
    if (applying || approved.length === 0) return;
    const items: ApplyItem[] = approved.map((f) => ({
      finding_id: f.id,
      scale_tickets: f.steps.flatMap((s) =>
        s.kind === "scale_day" ? s.candidates.filter((k) => (scale[f.id] ?? []).includes(k)) : [],
      ),
    }));
    setApplying(true);
    setError(null);
    const r = await applyAudit(audit.id, items);
    setApplying(false);
    if (!r.ok) return setError(r.error);
    setAudit(r.data);
    setNotes({});
    const sent = new Set(items.map((i) => i.finding_id));
    const ran = r.data.findings.filter((f) => sent.has(f.id));
    const n = (st: Finding["status"]) => ran.filter((f) => f.status === st).length;
    const open = n("open");
    const first = [...ran].sort((a, b) => a.day.localeCompare(b.day))[0];
    setOutcome({
      text: `${n("applied")} applied · ${n("failed")} failed · ${n("stale")} stale${open ? ` · ${open} still open` : ""}`,
      focusId: first?.id ?? 0,
    });
  }
  return { audit, noteOf, setNotes, optedOut, flip, scale, setScale, toggle, applying, approved, applicable, apply, error, outcome, needsPick };
}


export function ApplyBar({ a }: { a: ReturnType<typeof useApply> }) {
  const reason = a.approved.length === 0 ? "Tick at least one finding" : null;
  return (
    <div className="au-apply">
      {a.applicable.length === 0 ? (
        <span className="au-apply-reason">Nothing left to apply</span>
      ) : (
        <>
          <button
            type="button"
            className="action-btn primary au-apply-btn"
            onClick={a.apply}
            disabled={a.applying || a.approved.length === 0}
            title={reason ?? undefined}
            aria-describedby="au-apply-once"
          >
            {a.applying ? "Applying…" : `Apply ${a.approved.length} approved`}
          </button>
          <span id="au-apply-once" className="au-apply-reason">
            Can’t be undone here
          </span>
          {reason && !a.applying && <span className="au-apply-reason">{reason}</span>}
        </>
      )}
      <span className="au-outcome" aria-live="polite">
        {a.outcome?.text}
      </span>
      {a.error && (
        <p className="au-error" role="alert">
          <FlagIcon size={14} />
          Couldn’t apply: {a.error}
        </p>
      )}
    </div>
  );
}
