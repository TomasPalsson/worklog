import { useState } from "react";
import { applyAudit } from "@/app/actions-audit";
import type { ApplyItem, Audit, Finding } from "@/lib/audit_contract";
import { FlagIcon, LoggedIcon, TasksIcon } from "./icons";

export type Approval = {
  ticked: boolean;
  onTick: () => void;
  scale: string[];
  onScale: (key: string) => void;
};

export function Result({ f }: { f: Finding }) {
  const done = f.result?.done ?? [];
  const keys = f.result?.created_keys ?? [];
  const ids = f.result?.new_block_ids ?? [];
  const extra = [
    keys.length > 0 && `Created ${keys.join(", ")}`,
    ids.length > 0 && `New block${ids.length === 1 ? "" : "s"} ${ids.join(", ")}`,
  ].filter(Boolean);
  if (done.length === 0 && extra.length === 0) return null;
  const lines = [...done, ...(extra as string[])];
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
              </label>
            ))}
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

  const noteOf = (f: Finding) => (f.id in notes ? notes[f.id] : f.note);
  const applicable = audit.findings.filter((f) => f.status === "open" && f.steps.length > 0 && !noteOf(f));
  const approved = applicable.filter((f) => !optedOut.has(f.id));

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
  }
  return { audit, noteOf, setNotes, optedOut, flip, scale, setScale, toggle, applying, approved, applicable, apply, error };
}


export function ApplyBar({ a }: { a: ReturnType<typeof useApply> }) {
  const reason = a.approved.length === 0 ? "Tick at least one finding" : null;
  return (
    <div className="au-apply" aria-live="polite">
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
        {a.error && (
          <p className="au-error" role="alert">
            <FlagIcon size={14} />
            Couldn’t apply: {a.error}
          </p>
        )}
      </div>
  );
}
