import { useEffect, useRef, useState } from "react";
import { applyAudit } from "@/app/actions-audit";
import type { ApplyItem, Audit, Finding } from "@/lib/audit_contract";
import { Keyed } from "./AuditBlocks";
import { doneLines, fixSteps } from "./auditWords";
import { FlagIcon, LoggedIcon, TasksIcon } from "./icons";

export type Approval = {
  ticked: boolean;
  onTick: () => void;
  scale: string[];
  onScale: (key: string) => void;
  pick: boolean;
  skipped: boolean;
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
  if (a.skipped)
    return (
      <p className="au-handled">
        <TasksIcon size={14} />
        Skipped — not approved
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
                <Keyed text={k} />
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

const pickedOf = (f: Finding, scale: Record<number, string[]>) =>
  f.steps.flatMap((s) => (s.kind === "scale_day" ? s.candidates.filter((k) => (scale[f.id] ?? []).includes(k)) : []));

function outcomeOf(audit: Audit, sent: Set<number>) {
  const ran = audit.findings.filter((f) => sent.has(f.id));
  const n = (st: Finding["status"]) => ran.filter((f) => f.status === st).length;
  const open = n("open");
  const first = [...ran].sort((a, b) => a.day.localeCompare(b.day))[0];
  return {
    text: `${n("applied")} applied · ${n("failed")} failed · ${n("stale")} stale${open ? ` · ${open} still open` : ""}`,
    focusId: first?.id ?? 0,
    sent,
  };
}

/** Ref for the Apply button; focus goes back to it whenever the confirm closes. */
function useReturnFocus(confirming: boolean) {
  const ref = useRef<HTMLButtonElement>(null);
  const was = useRef(false);
  useEffect(() => {
    if (was.current && !confirming) ref.current?.focus();
    was.current = confirming;
  }, [confirming]);
  return ref;
}

export function useApply(initial: Audit) {
  const [audit, setAudit] = useState(initial);
  const [notes, setNotes] = useState<Record<number, string>>({});
  const [optedOut, setOptedOut] = useState<Set<number>>(new Set());
  const [scale, setScale] = useState<Record<number, string[]>>({});
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirming, setConfirming] = useState(false);
  const applyRef = useReturnFocus(confirming);
  const [outcome, setOutcome] = useState<{ text: string; focusId: number; sent: Set<number> } | null>(null);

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
  const ticked = applicable.filter((f) => !optedOut.has(f.id));
  const approved = ticked.filter((f) => !needsPick(f));
  const goToPick = () => {
    const f = ticked.find(needsPick);
    const el = f && document.getElementById(`au-f-${f.id}`);
    el?.focus();
    el?.scrollIntoView?.({ block: "center" });
  };
  const fixOf = (f: Finding) => fixSteps(f, pickedOf(f, scale));
  const skipped = (f: Finding) => outcome !== null && !outcome.sent.has(f.id);

  const toggle = <T,>(list: T[], v: T) => (list.includes(v) ? list.filter((x) => x !== v) : [...list, v]);
  const flip = (id: number) =>
    setOptedOut((o) => {
      const n = new Set(o);
      if (!n.delete(id)) n.add(id);
      return n;
    });

  async function apply() {
    if (applying || approved.length === 0) return;
    const items: ApplyItem[] = approved.map((f) => ({ finding_id: f.id, scale_tickets: pickedOf(f, scale) }));
    setApplying(true);
    setError(null);
    const r = await applyAudit(audit.id, items);
    setApplying(false);
    setConfirming(false);
    if (!r.ok) return setError(r.error);
    setAudit(r.data);
    setNotes({});
    setOutcome(outcomeOf(r.data, new Set(items.map((i) => i.finding_id))));
  }
  return { audit, noteOf, setNotes, optedOut, flip, scale, setScale, toggle, applying, approved, ticked, applyRef, goToPick, fixOf, applicable, apply, error, outcome, needsPick, skipped, confirming, setConfirming };
}


const plural = (n: number, one: string, many: string) => (n === 1 ? one : many);

function ConfirmPanel({ a }: { a: ReturnType<typeof useApply> }) {
  const go = useRef<HTMLButtonElement>(null);
  useEffect(() => go.current?.focus(), []);
  return (
    <div className="au-confirm" onKeyDown={(e) => e.key === "Escape" && !a.applying && a.setConfirming(false)}>
      <ul className="au-confirm-list" aria-label={`Apply ${a.approved.length} ${plural(a.approved.length, "fix", "fixes")}`}>
        {a.approved.map((f) => (
          <li key={f.id}>
            {a.fixOf(f).length === 1 ? (
              <Keyed text={a.fixOf(f)[0]} />
            ) : (
              <ul className="au-confirm-sub">
                {a.fixOf(f).map((t, i) => (
                  <li key={i}>
                    <Keyed text={t} />
                  </li>
                ))}
              </ul>
            )}
          </li>
        ))}
      </ul>
      <span className="au-apply-reason">This can’t be undone from the page.</span>
      <button ref={go} type="button" className="action-btn primary au-apply-btn" onClick={a.apply} disabled={a.applying}>
        {a.applying ? "Applying…" : `Apply ${a.approved.length} ${plural(a.approved.length, "fix", "fixes")}`}
      </button>
      {!a.applying && (
        <button type="button" className="au-note-btn" onClick={() => a.setConfirming(false)}>
          Cancel
        </button>
      )}
    </div>
  );
}

function ApplyAction({ a }: { a: ReturnType<typeof useApply> }) {
  const reason = a.approved.length === 0 ? "Tick at least one finding" : null;
  const stuck = a.ticked.length - a.approved.length;
  if (a.confirming || a.applying) return <ConfirmPanel a={a} />;
  return (
    <>
      <button
        ref={a.applyRef}
        type="button"
        className="action-btn primary au-apply-btn"
        onClick={() => a.setConfirming(true)}
        disabled={a.approved.length === 0}
        title={reason ?? undefined}
      >
        {stuck > 0 ? `Apply ${a.approved.length} of ${a.ticked.length}` : `Apply ${a.approved.length} approved`}
      </button>
      {stuck > 0 && (
        <button type="button" className="au-note-btn au-need-pick" onClick={a.goToPick}>
          {stuck} {plural(stuck, "needs", "need")} a ticket
        </button>
      )}
      {reason && <span className="au-apply-reason">{reason}</span>}
    </>
  );
}

export function ApplyBar({ a }: { a: ReturnType<typeof useApply> }) {
  return (
    <div className="au-apply">
      {!a.outcome && (a.applicable.length === 0 ? <span className="au-apply-reason">Nothing left to apply</span> : <ApplyAction a={a} />)}
      <span className="au-outcome" aria-live="polite">
        {a.outcome?.text}
      </span>
      {a.error && (
        <p className="au-error" role="alert">
          <FlagIcon size={14} />
          Couldn’t apply: {a.error}
          <button type="button" className="au-note-btn" onClick={a.apply}>
            Retry
          </button>
        </p>
      )}
    </div>
  );
}
