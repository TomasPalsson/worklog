import type { ApplyBody, Audit, AuditListItem, Finding } from "./audit_contract";
import { type AuditDetails, blockIdsOf, lineTextKey, proposedKeysOf } from "./auditDetails";
import { call, loadDaySummary } from "./daemon";
import { detail } from "./daemonHub";
import { tempoLines } from "./daemonTempoLines";

export async function fetchAudits(): Promise<AuditListItem[]> {
  return call("GET", "/audit/runs");
}

export async function fetchAudit(id: number): Promise<Audit> {
  return call("GET", `/audit/runs/${id}`);
}

export async function saveAuditNote(id: number, note: string | null): Promise<Finding> {
  return call("POST", `/audit/findings/${id}/note`, { note });
}

export async function applyAudit(id: number, body: ApplyBody): Promise<Audit> {
  return call("POST", `/audit/runs/${id}/apply`, body);
}

export async function loadAuditDetails(audit: Audit): Promise<AuditDetails> {
  const blocks: AuditDetails["blocks"] = {};
  const days = [...new Set(audit.findings.filter((f) => blockIdsOf(f).length > 0).map((f) => f.day))];
  const loaded = await Promise.allSettled(days.map((d) => loadDaySummary(d)));
  for (const r of loaded) {
    if (r.status === "rejected") console.error("Audit: day fetch failed", r.reason);
    else for (const b of r.value.blocks ?? []) blocks[b.id] = b;
  }
  const lineTexts: AuditDetails["lineTexts"] = {};
  const lineDays = [...new Set(audit.findings.filter((f) => f.steps.some((s) => s.kind === "line_text")).map((f) => f.day))];
  const lines = await Promise.allSettled(lineDays.map((d) => tempoLines(d)));
  lines.forEach((r, i) => {
    if (r.status === "rejected") console.error("Audit: tempo lines fetch failed", r.reason);
    else for (const l of r.value) lineTexts[lineTextKey(lineDays[i], l.jira_issue)] = l.text;
  });
  const keys = new Set<string>();
  for (const f of audit.findings) {
    for (const id of blockIdsOf(f)) if (blocks[id]?.jira_issue) keys.add(blocks[id].jira_issue as string);
    proposedKeysOf(f).forEach((k) => keys.add(k));
    for (const e of f.expect) if (e.jira_issue) keys.add(e.jira_issue);
  }
  const tickets: AuditDetails["tickets"] = {};
  const fetched = await Promise.allSettled([...keys].map((k) => detail(k)));
  fetched.forEach((r, i) => {
    if (r.status === "fulfilled") {
      const { key, summary, status, status_category, updated } = r.value;
      tickets[[...keys][i]] = { key, summary, status, status_category, updated };
    }
    else console.error("Audit: ticket fetch failed", r.reason);
  });
  return { blocks, tickets, lineTexts };
}
